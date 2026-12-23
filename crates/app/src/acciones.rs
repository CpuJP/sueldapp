//! Acciones de la interfaz: navegación, formularios, borrar con deshacer, importar/exportar.

use crate::comprobantes;
use crate::comun::{fila, modelo, s, textos};
use crate::estado::{
    guardar_ajustes, hoy, hoy_iso, AccionConfirmada, Ajustes, Deshacer, Estado, Formulario, Para,
};
use crate::notificaciones::{self, Tipo};
use crate::vistas::{
    self, CargoEntrada, DeudaEntrada, GastoEntrada, IngresoEntrada, RecurrenteEntrada,
    TarjetaEntrada,
};
use crate::{p_tablero, pantallas, App, CargoFila, Confirmar, Form, Tema, Ventana};
use slint::{ComponentHandle, Model, Weak};
use std::cell::RefCell;
use std::rc::Rc;
use sueldapp_almacen::{repo, Connection};
use sueldapp_dominio::comprobantes::{Ambito, Comprobante, Regla};
use sueldapp_dominio::formato::formatear;
use sueldapp_dominio::{
    Cargo, Decimal, Estado as EstadoGasto, Gasto, Item, TipoCargo, NOMBRES_MES,
};

pub type Est = Rc<RefCell<Estado>>;

/// Monto para un campo editable: "950.000,00" (sin el signo $).
fn monto_campo(d: Decimal) -> String {
    formatear(d).replace("$ ", "")
}

fn opcional(v: &str) -> Option<String> {
    Some(v.trim().to_string()).filter(|x| !x.is_empty())
}

// ---------- Avisos y recarga ----------

/// Mantiene el estado "hecho" de los meses al día y pregunta si uno acaba de quedar pagado.
fn sincronizar_meses(ui: &Ventana, est: &Est) {
    let r = {
        let e = est.borrow();
        vistas::sincronizar_meses(&e.c)
    };
    let s = match r {
        Ok(s) => s,
        Err(m) => return notificaciones::error(ui, est, &m),
    };
    for nombre in &s.reabiertos {
        notificaciones::notificar(
            ui,
            est,
            Tipo::Advertencia,
            &format!("{nombre} ya no está hecho: tiene pagos pendientes."),
            None,
        );
    }
    let previos = est
        .borrow_mut()
        .meses_completos
        .replace(s.completos.clone());
    let Some(previos) = previos else { return };
    let nuevos: Vec<_> = s
        .por_confirmar
        .iter()
        .filter(|m| m.id.is_some_and(|id| !previos.contains(&id)))
        .collect();
    // Varios a la vez vienen de importar o restaurar: se confirman desde Resumen, sin encadenar diálogos.
    let [mes] = nuevos[..] else { return };
    let libre = {
        let e = est.borrow();
        e.form.is_none() && e.confirmar.is_none()
    };
    if libre {
        preguntar_mes_hecho(ui, est, mes);
    }
}

fn accion_mes_hecho(id: i64, nombre: String) -> AccionConfirmada {
    Box::new(move |e: &mut Estado| {
        vistas::marcar_mes(&e.c, id, true)?;
        Ok((
            format!("{nombre} marcado como hecho."),
            Box::new(move |c: &_| vistas::marcar_mes(c, id, false).map(|_| ())) as Deshacer,
        ))
    })
}

fn preguntar_mes_hecho(ui: &Ventana, est: &Est, mes: &sueldapp_dominio::Mes) {
    let nombre = format!("{} {}", NOMBRES_MES[mes.mes as usize - 1], mes.anio);
    {
        let mut e = est.borrow_mut();
        e.confirmar = Some(accion_mes_hecho(mes.id.unwrap_or(0), nombre.clone()));
        e.confirmar_exito = true;
    }
    let c = ui.global::<Confirmar>();
    c.set_titulo(s(format!("Ya pagaste todo de {nombre}")));
    c.set_texto(s("¿Quieres marcar este mes como hecho?"));
    c.set_boton(s("Marcar como hecho"));
    c.set_visible(true);
}

/// Botón de Resumen: la persona confirma el mes que está viendo.
pub fn marcar_mes_hecho(ui: &Ventana, est: &Est) {
    let p = est.borrow().resumen;
    marcar_periodo_hecho(ui, est, p);
}

/// Módulo Meses: abre un mes en Resumen.
pub fn abrir_periodo(ui: &Ventana, est: &Est, p: sueldapp_dominio::Periodo) {
    {
        let mut e = est.borrow_mut();
        e.resumen = p;
        e.modo_resumen = 0;
    }
    navegar(ui, est, 1);
}

pub fn marcar_periodo_hecho(ui: &Ventana, est: &Est, (a, m): sueldapp_dominio::Periodo) {
    let r = (|| -> Result<(String, Deshacer), String> {
        let mut e = est.borrow_mut();
        let id = repo::mes_por_periodo(&e.c, a, m)
            .map_err(|x| x.to_string())?
            .and_then(|x| x.id)
            .ok_or("Este mes aún no tiene datos.")?;
        let nombre = format!("{} {a}", NOMBRES_MES[m as usize - 1]);
        accion_mes_hecho(id, nombre)(&mut e)
    })();
    match r {
        Ok((m, d)) => {
            notificaciones::notificar(ui, est, Tipo::Exito, &m, Some(d));
            recargar(ui, est);
        }
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

/// Opciones de anticipación de las alertas, en días.
const DIAS_ALERTA: [i64; 7] = [1, 3, 5, 7, 10, 15, 30];

pub fn indice_dias_alerta(dias: i64) -> i32 {
    DIAS_ALERTA.iter().position(|d| *d == dias).unwrap_or(3) as i32
}

/// Aplica un cambio a la configuración del Tablero, la guarda y la muestra.
pub fn cambiar_modulo(
    ui: &Ventana,
    est: &Est,
    tipo: i32,
    cambio: impl FnOnce(&mut crate::tablero_config::ConfigTablero, usize),
) {
    {
        let mut e = est.borrow_mut();
        cambio(&mut e.tablero, tipo.max(0) as usize);
        crate::tablero_config::guardar(&e.tablero);
    }
    recargar(ui, est);
}

pub fn abrir_editor_modulo(ui: &Ventana, est: &Est, tipo: i32) {
    let g = ui.global::<crate::TableroD>();
    if let Some(m) = est.borrow().tablero.modulo(tipo.max(0) as usize) {
        g.set_editor(p_tablero::vista_modulo(
            m,
            ui.global::<crate::Disp>().get_modo(),
        ));
        g.set_editor_abierto(true);
    }
}

pub fn pedir_restablecer_tablero(ui: &Ventana, est: &Est) {
    {
        let mut e = est.borrow_mut();
        e.confirmar_exito = true;
        e.confirmar_sin_deshacer = true;
        e.confirmar = Some(Box::new(|e: &mut Estado| {
            e.tablero = Default::default();
            crate::tablero_config::guardar(&e.tablero);
            Ok((
                "Tablero restablecido.".into(),
                Box::new(|_: &_| Ok(())) as Deshacer,
            ))
        }));
    }
    let c = ui.global::<Confirmar>();
    c.set_titulo(s("¿Restablecer el tablero?"));
    c.set_texto(s(
        "Vuelven los módulos, el orden y los tamaños iniciales. Se pierden tus cambios.",
    ));
    c.set_boton(s("Restablecer"));
    c.set_visible(true);
}

/// Actualiza la lista de pagos cercanos y avisa si hay alguno nuevo desde el último aviso.
pub fn actualizar_alertas(ui: &Ventana, est: &Est) {
    let app = ui.global::<App>();
    let dias = DIAS_ALERTA[(app.get_alerta_dias().max(0) as usize).min(DIAS_ALERTA.len() - 1)];
    let r = if app.get_alerta_activas() {
        let e = est.borrow();
        vistas::alertas_pago(&e.c, &hoy_iso(), dias, app.get_alerta_vencidos())
    } else {
        Ok(Vec::new())
    };
    let alertas = match r {
        Ok(a) => a,
        Err(m) => return notificaciones::error(ui, est, &m),
    };
    let filas: Vec<_> = alertas
        .iter()
        .map(|a| {
            let mut f = fila(&a.gasto);
            let mut et = vec![s(vistas::texto_alerta(a.dias))];
            et.extend(f.etiquetas.iter());
            f.etiquetas = modelo(et);
            f
        })
        .collect();
    let texto = vistas::texto_alertas(&alertas);
    app.set_alertas(modelo(filas));
    app.set_alertas_texto(s(&texto));
    let nuevas: Vec<(i64, bool)> = alertas
        .iter()
        .filter_map(|a| Some((a.gasto.gasto.id?, a.dias < 0)))
        .filter(|k| !est.borrow().alertas_avisadas.contains(k))
        .collect();
    if !nuevas.is_empty() {
        est.borrow_mut().alertas_avisadas.extend(nuevas);
        if app.get_alerta_emergente() {
            notificaciones::notificar(
                ui,
                est,
                Tipo::Advertencia,
                &format!("Tienes {texto}."),
                None,
            );
        }
    }
}

/// Crea los pagos del mes de las suscripciones y facturas, y avisa. `true` si creó alguno.
pub fn crear_pagos_recurrentes(ui: &Ventana, est: &Est) -> bool {
    let r = vistas::crear_pagos_recurrentes(&est.borrow().c, hoy());
    match r {
        Ok(v) if v.is_empty() => false,
        Ok(v) => {
            let msg = match v.len() {
                1 => "Se creó 1 pago de tus suscripciones y facturas.".to_string(),
                n => format!("Se crearon {n} pagos de tus suscripciones y facturas."),
            };
            notificaciones::notificar(ui, est, Tipo::Exito, &msg, Some(borrar_creados(v)));
            true
        }
        Err(m) => {
            notificaciones::error(ui, est, &m);
            false
        }
    }
}

fn borrar_creados(ids: Vec<i64>) -> Deshacer {
    Box::new(move |c: &_| {
        ids.iter()
            .try_for_each(|id| repo::borrar_gasto(c, *id).map(|_| ()))
            .map_err(|x| x.to_string())
    })
}

/// Cada hora, por si cambió el día o el mes con la app abierta.
pub fn pasar_el_tiempo(ui: &Ventana, est: &Est) {
    if crear_pagos_recurrentes(ui, est) {
        recargar(ui, est);
    } else {
        actualizar_alertas(ui, est);
    }
}

pub fn recargar(ui: &Ventana, est: &Est) {
    crear_pagos_recurrentes(ui, est);
    sincronizar_meses(ui, est);
    actualizar_alertas(ui, est);
    let vista = ui.global::<App>().get_vista();
    let r = {
        let mut e = est.borrow_mut();
        pantallas::general(ui, &e).and_then(|_| match vista {
            0 => p_tablero::cargar(ui, &mut e),
            1 => pantallas::resumen(ui, &mut e),
            8 => pantallas::meses(ui, &mut e),
            2 => pantallas::movimientos(ui, &mut e),
            3 => pantallas::deudas(ui, &mut e),
            4 => pantallas::tarjetas(ui, &mut e),
            9 => pantallas::recurrentes(ui, &mut e),
            5 => pantallas::catalogos(ui, &mut e),
            6 => pantallas::datos(ui, &mut e),
            7 => comprobantes::ajustes(ui, &mut e),
            _ => Ok(()),
        })
    };
    if let Err(m) = r {
        notificaciones::error(ui, est, &m);
    }
}

pub fn navegar(ui: &Ventana, est: &Est, vista: i32) {
    ui.global::<App>().set_vista(vista.clamp(0, 9));
    recargar(ui, est);
}

pub fn ajustes_cambiados(ui: &Ventana, est: &Est) {
    let t = ui.global::<Tema>();
    let app = ui.global::<App>();
    guardar_ajustes(&Ajustes {
        tema: t.get_modo(),
        solido: t.get_solido(),
        sin_movimiento: t.get_sin_movimiento(),
        tam: est.borrow().tam_indice,
        alertas_activas: app.get_alerta_activas(),
        alertas_dias: DIAS_ALERTA
            [(app.get_alerta_dias().max(0) as usize).min(DIAS_ALERTA.len() - 1)],
        alertas_vencidos: app.get_alerta_vencidos(),
        alertas_emergente: app.get_alerta_emergente(),
        alertas_boton: app.get_alerta_boton(),
        menu_compacto: ui.global::<crate::Disp>().get_menu_compacto(),
    });
    actualizar_alertas(ui, est);
}

pub fn cambiar_tam(ui: &Ventana, est: &Est, i: i32) {
    {
        let mut e = est.borrow_mut();
        e.tam_indice = i.clamp(0, 2);
        e.cursores.clear();
        e.inicios.clear();
    }
    ajustes_cambiados(ui, est);
    recargar(ui, est);
}

// ---------- Formularios ----------

fn abrir_form(ui: &Ventana, tipo: i32, titulo: &str, puede_borrar: bool) {
    let f = ui.global::<Form>();
    f.set_error(s(""));
    f.set_titulo(s(titulo));
    f.set_puede_borrar(puede_borrar);
    f.set_tipo(tipo);
}

pub fn cerrar_form(ui: &Ventana, est: &Est) {
    ui.global::<Form>().set_tipo(0);
    est.borrow_mut().form = None;
}

/// Abre el formulario de gasto: existente (`id`) o nuevo con valores base.
pub fn abrir_gasto(
    ui: &Ventana,
    est: &Est,
    id: Option<i64>,
    deuda: Option<i64>,
    tarjeta: Option<i64>,
) {
    let r = (|| -> Result<(), String> {
        let mut e = est.borrow_mut();
        let cat = vistas::catalogos(&e.c)?;
        let g = match id {
            Some(id) => Some(match e.visibles.get(&id) {
                Some(g) => g.clone(),
                None => repo::gasto(&e.c, id).map_err(|x| x.to_string())?,
            }),
            None => None,
        };
        let periodo = match &g {
            Some(g) => {
                let m = repo::mes(&e.c, g.mes_id).map_err(|x| x.to_string())?;
                (m.anio, m.mes)
            }
            None => e.resumen,
        };
        let estados: Vec<i64> = cat.estados.iter().filter_map(|x| x.id).collect();
        let mut categorias = vec![None];
        categorias.extend(cat.categorias.iter().map(|x| x.id));
        let mut deudas = vec![None];
        deudas.extend(cat.deudas.iter().map(|x| x.id));
        let mut tarjetas = vec![None];
        tarjetas.extend(cat.tarjetas.iter().map(|x| x.id));
        let f = ui.global::<Form>();
        let con = |primero: &str, v: Vec<String>| {
            let mut x = vec![primero.to_string()];
            x.extend(v);
            textos(x)
        };
        f.set_o1(textos(cat.estados.iter().map(|x| x.nombre.clone())));
        f.set_o2(textos(NOMBRES_MES));
        f.set_o3(con(
            "Sin categoría",
            cat.categorias.iter().map(|x| x.nombre.clone()).collect(),
        ));
        f.set_o4(con(
            "Ninguna",
            cat.deudas.iter().map(|x| x.nombre.clone()).collect(),
        ));
        f.set_o5(con(
            "Ninguna",
            cat.tarjetas.iter().map(|x| x.nombre.clone()).collect(),
        ));
        let pendiente = cat
            .estados
            .iter()
            .position(|x| x.nombre == "Pendiente")
            .unwrap_or(0);
        let pos = |v: &Vec<Option<i64>>, x: Option<i64>| {
            v.iter().position(|y| *y == x).unwrap_or(0) as i32
        };
        f.set_t1(s(g
            .as_ref()
            .map(|g| g.concepto.clone())
            .unwrap_or_default()));
        f.set_t2(s(g
            .as_ref()
            .map(|g| monto_campo(g.monto))
            .unwrap_or_default()));
        f.set_t3(s(periodo.0.to_string()));
        f.set_t4(s(g.as_ref().map(|g| g.nota.clone()).unwrap_or_default()));
        f.set_t5(s(g
            .as_ref()
            .and_then(|g| g.fecha_pago.as_deref())
            .map(sueldapp_dominio::formato::formatear_fecha)
            .unwrap_or_default()));
        f.set_s1(
            g.as_ref()
                .and_then(|g| estados.iter().position(|x| *x == g.estado_id))
                .unwrap_or(pendiente) as i32,
        );
        f.set_s2(periodo.1 as i32 - 1);
        f.set_s3(pos(&categorias, g.as_ref().and_then(|g| g.categoria_id)));
        f.set_s4(pos(
            &deudas,
            g.as_ref().map(|g| g.deuda_id).unwrap_or(deuda),
        ));
        f.set_s5(pos(
            &tarjetas,
            g.as_ref().map(|g| g.tarjeta_id).unwrap_or(tarjeta),
        ));
        f.set_b1(g.as_ref().is_some_and(|g| g.fuera_de_bloque));
        e.form = Some(Formulario::Gasto {
            id,
            estados,
            categorias,
            deudas,
            tarjetas,
        });
        Ok(())
    })();
    // Se leen de la base: la lista visible puede ser de antes de adjuntar.
    let r = r.and_then(|()| match id {
        Some(id) => repo::gasto(&est.borrow().c, id)
            .map(|g| g.comprobantes)
            .map_err(|x| x.to_string()),
        None => Ok(Vec::new()),
    });
    match r.map(|v| comprobantes::preparar(ui, est, v)) {
        Ok(()) => abrir_form(
            ui,
            1,
            if id.is_some() {
                "Editar gasto"
            } else {
                "Nuevo gasto"
            },
            id.is_some(),
        ),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

pub fn abrir_ingreso(ui: &Ventana, est: &Est, id: Option<i64>) {
    let r = (|| -> Result<(), String> {
        let mut e = est.borrow_mut();
        let cat = vistas::catalogos(&e.c)?;
        let i = id.and_then(|id| e.ingresos_visibles.get(&id).cloned());
        let fuentes: Vec<i64> = cat.fuentes.iter().filter_map(|x| x.id).collect();
        let f = ui.global::<Form>();
        f.set_o1(textos(cat.fuentes.iter().map(|x| x.nombre.clone())));
        f.set_o2(textos(NOMBRES_MES));
        f.set_s1(
            i.as_ref()
                .and_then(|i| fuentes.iter().position(|x| *x == i.fuente_id))
                .unwrap_or(0) as i32,
        );
        f.set_t2(s(i
            .as_ref()
            .map(|i| monto_campo(i.monto))
            .unwrap_or_default()));
        f.set_s2(e.resumen.1 as i32 - 1);
        f.set_t3(s(e.resumen.0.to_string()));
        f.set_t4(s(i.as_ref().map(|i| i.nota.clone()).unwrap_or_default()));
        e.form = Some(Formulario::Ingreso { id, fuentes });
        Ok(())
    })();
    match r {
        Ok(()) => abrir_form(
            ui,
            2,
            if id.is_some() {
                "Editar ingreso"
            } else {
                "Nuevo ingreso"
            },
            id.is_some(),
        ),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

// ---------- Cargos del banco en el formulario ----------

/// Llena la sección de cargos; queda abierta si hay alguno.
fn poner_cargos(f: &Form, cargos: &[Cargo]) {
    let cada = |c: u32| Cargo::CADA.iter().position(|x| *x == c).unwrap_or(0) as i32;
    let filas = |tipo| {
        modelo(
            cargos
                .iter()
                .filter(|x| x.tipo == tipo)
                .map(|x| CargoFila {
                    nombre: s(&x.nombre),
                    monto: s(monto_campo(x.monto)),
                    cada: cada(x.cada),
                })
                .collect(),
        )
    };
    let manejo = cargos.iter().find(|x| x.tipo == TipoCargo::Manejo);
    f.set_manejo(s(manejo.map(|x| monto_campo(x.monto)).unwrap_or_default()));
    f.set_manejo_cada(manejo.map_or(0, |x| cada(x.cada)));
    f.set_comisiones(filas(TipoCargo::Comision));
    f.set_seguros(filas(TipoCargo::Seguro));
    f.set_cargos_abiertos(!cargos.is_empty());
    sumar_cargos(f);
}

fn cargos_del_form(f: &Form) -> Vec<CargoEntrada> {
    let entrada = |tipo, x: CargoFila| CargoEntrada {
        tipo,
        nombre: x.nombre.to_string(),
        monto: x.monto.to_string(),
        cada: Cargo::CADA.get(x.cada as usize).copied().unwrap_or(1),
    };
    let manejo = CargoFila {
        nombre: s("Cuota de manejo"),
        monto: f.get_manejo(),
        cada: f.get_manejo_cada(),
    };
    std::iter::once(entrada(TipoCargo::Manejo, manejo))
        .chain(
            f.get_comisiones()
                .iter()
                .map(|x| entrada(TipoCargo::Comision, x)),
        )
        .chain(
            f.get_seguros()
                .iter()
                .map(|x| entrada(TipoCargo::Seguro, x)),
        )
        .collect()
}

fn sumar_cargos(f: &Form) {
    let (texto, mes) = vistas::vista_previa_cargos(cargos_del_form(f));
    f.set_cargos_texto(s(texto));
    f.set_cargos_mes(s(mes.to_string()));
}

pub fn cargos_cambiados(ui: &Ventana) {
    sumar_cargos(&ui.global::<Form>());
}

fn cambiar_filas(ui: &Ventana, seguro: bool, cambio: impl FnOnce(&mut Vec<CargoFila>)) {
    let f = ui.global::<Form>();
    let m = if seguro {
        f.get_seguros()
    } else {
        f.get_comisiones()
    };
    let mut filas: Vec<CargoFila> = m.iter().collect();
    cambio(&mut filas);
    if seguro {
        f.set_seguros(modelo(filas));
    } else {
        f.set_comisiones(modelo(filas));
    }
    sumar_cargos(&f);
}

pub fn anadir_cargo(ui: &Ventana, seguro: bool) {
    cambiar_filas(ui, seguro, |v| {
        // Una comisión suele cobrarse por uso; un seguro, cada mes.
        let cada = if seguro { 0 } else { 3 };
        v.push(CargoFila {
            cada,
            ..Default::default()
        })
    });
}

pub fn quitar_cargo(ui: &Ventana, seguro: bool, i: i32) {
    cambiar_filas(ui, seguro, |v| {
        if (i as usize) < v.len() {
            v.remove(i as usize);
        }
    });
}

pub fn abrir_deuda(ui: &Ventana, est: &Est, id: Option<i64>) {
    let r = (|| -> Result<(), String> {
        let mut e = est.borrow_mut();
        let d = id
            .map(|id| repo::deuda(&e.c, id))
            .transpose()
            .map_err(|x| x.to_string())?;
        let f = ui.global::<Form>();
        f.set_t1(s(d.as_ref().map(|d| d.nombre.clone()).unwrap_or_default()));
        f.set_t2(s(d
            .as_ref()
            .and_then(|d| d.total)
            .map(monto_campo)
            .unwrap_or_default()));
        f.set_t3(s(d
            .as_ref()
            .map(|d| monto_campo(d.ajuste))
            .unwrap_or("0".into())));
        f.set_t4(s(d.as_ref().map(|d| d.notas.clone()).unwrap_or_default()));
        f.set_t5(s(d
            .as_ref()
            .and_then(|d| d.cuotas)
            .map(|n| n.to_string())
            .unwrap_or_default()));
        f.set_b1(d.as_ref().is_some_and(|d| d.saldada));
        // Primera cuota: la guardada o, si no, el mes de la primera cuota ya registrada.
        let registrada = id.and_then(|id| {
            vistas::listar_deudas(&e.c)
                .ok()?
                .into_iter()
                .find(|x| x.deuda.id == Some(id))?
                .cuotas
                .iter()
                .map(|g| repo::mes(&e.c, g.gasto.mes_id).map(|m| (m.anio, m.mes)))
                .filter_map(Result::ok)
                .min()
        });
        let primera = d.as_ref().and_then(|d| d.primera).or(registrada);
        let mut meses = vec!["Sin definir".to_string()];
        meses.extend(NOMBRES_MES.iter().map(|x| x.to_string()));
        f.set_o2(textos(meses));
        f.set_s2(primera.map_or(0, |p| p.1 as i32));
        f.set_t6(s(primera.unwrap_or(e.resumen).0.to_string()));
        f.set_t7(s(d
            .as_ref()
            .and_then(|d| d.interes)
            .map(|i| i.normalize().to_string().replace('.', ","))
            .unwrap_or_default()));
        f.set_o3(textos(["Mensual", "Efectivo anual"]));
        f.set_s3(i32::from(d.as_ref().is_some_and(|d| d.interes_anual)));
        f.set_b2(true);
        poner_cargos(&f, d.as_ref().map_or(&[], |d| &d.cargos));
        e.form = Some(Formulario::Deuda { id });
        Ok(())
    })();
    match r {
        Ok(()) => abrir_form(
            ui,
            3,
            if id.is_some() {
                "Editar deuda"
            } else {
                "Nueva deuda"
            },
            id.is_some(),
        ),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

pub fn abrir_tarjeta(ui: &Ventana, est: &Est, id: Option<i64>) {
    let r = (|| -> Result<(), String> {
        let mut e = est.borrow_mut();
        let t = id
            .map(|id| repo::tarjeta(&e.c, id))
            .transpose()
            .map_err(|x| x.to_string())?;
        let f = ui.global::<Form>();
        f.set_t1(s(t.as_ref().map(|t| t.nombre.clone()).unwrap_or_default()));
        f.set_t2(s(t
            .as_ref()
            .and_then(|t| t.cupo)
            .map(monto_campo)
            .unwrap_or_default()));
        f.set_t3(s(t
            .as_ref()
            .and_then(|t| t.saldo)
            .map(monto_campo)
            .unwrap_or_default()));
        f.set_t4(s(t
            .as_ref()
            .and_then(|t| t.dia_corte)
            .map(|d| d.to_string())
            .unwrap_or_default()));
        f.set_t5(s(t
            .as_ref()
            .and_then(|t| t.dia_pago)
            .map(|d| d.to_string())
            .unwrap_or_default()));
        poner_cargos(&f, t.as_ref().map_or(&[], |t| &t.cargos));
        e.form = Some(Formulario::Tarjeta { id });
        Ok(())
    })();
    match r {
        Ok(()) => abrir_form(
            ui,
            4,
            if id.is_some() {
                "Editar tarjeta"
            } else {
                "Nueva tarjeta"
            },
            id.is_some(),
        ),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

pub fn abrir_recurrente(ui: &Ventana, est: &Est, id: Option<i64>) {
    let r = (|| -> Result<(), String> {
        let mut e = est.borrow_mut();
        let r = id
            .map(|id| repo::recurrente(&e.c, id))
            .transpose()
            .map_err(|x| x.to_string())?;
        let cat = vistas::catalogos(&e.c)?;
        let mut categorias = vec![None];
        categorias.extend(cat.categorias.iter().map(|x| x.id));
        let mut nombres = vec!["Sin categoría".to_string()];
        nombres.extend(cat.categorias.iter().map(|x| x.nombre.clone()));
        // Nueva: propone la categoría Servicios, si existe.
        let categoria = match &r {
            Some(r) => r.categoria_id,
            None => cat
                .categorias
                .iter()
                .find(|x| x.nombre == "Servicios")
                .and_then(|x| x.id),
        };
        let desde = r.as_ref().map_or(hoy(), |r| r.desde);
        let f = ui.global::<Form>();
        f.set_t1(s(r.as_ref().map(|r| r.nombre.clone()).unwrap_or_default()));
        f.set_o1(textos(["Suscripción", "Factura o contrato"]));
        f.set_s1(i32::from(r.as_ref().is_some_and(|r| r.factura)));
        f.set_t2(s(r
            .as_ref()
            .map(|r| monto_campo(r.monto))
            .unwrap_or_default()));
        f.set_t3(s(r
            .as_ref()
            .and_then(|r| r.dia_pago)
            .map(|d| d.to_string())
            .unwrap_or_default()));
        f.set_t4(s(r.as_ref().map(|r| r.notas.clone()).unwrap_or_default()));
        f.set_o2(textos(NOMBRES_MES));
        f.set_s2(desde.1 as i32 - 1);
        f.set_t6(s(desde.0.to_string()));
        f.set_o3(textos(nombres));
        f.set_s3(categorias.iter().position(|x| *x == categoria).unwrap_or(0) as i32);
        f.set_b1(r.as_ref().is_none_or(|r| r.activa));
        e.form = Some(Formulario::Recurrente { id, categorias });
        Ok(())
    })();
    match r {
        Ok(()) => abrir_form(
            ui,
            7,
            if id.is_some() {
                "Editar suscripción o factura"
            } else {
                "Nueva suscripción o factura"
            },
            id.is_some(),
        ),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

/// Aviso al guardar una suscripción: qué pasó con sus pagos.
fn texto_cambio(nombre: &str, x: &vistas::CambioRecurrente) -> String {
    let mut t = format!("Se guardó «{}».", nombre.trim());
    for (n, uno, varios) in [
        (x.creados.len(), "Se creó 1 pago.", "Se crearon # pagos."),
        (
            x.enlazados.len(),
            "Se enlazó 1 pago que ya tenías.",
            "Se enlazaron # pagos que ya tenías.",
        ),
        (
            x.quitados.len(),
            "Se quitó 1 pago de los meses siguientes.",
            "Se quitaron # pagos de los meses siguientes.",
        ),
    ] {
        if n > 0 {
            t.push(' ');
            t.push_str(&if n == 1 {
                uno.to_string()
            } else {
                varios.replace('#', &n.to_string())
            });
        }
    }
    t
}

pub fn abrir_mes(ui: &Ventana, est: &Est) {
    let r = (|| -> Result<String, String> {
        let mut e = est.borrow_mut();
        let (a, m) = e.resumen;
        let mes = repo::mes_por_periodo(&e.c, a, m)
            .map_err(|x| x.to_string())?
            .ok_or("Este mes aún no tiene datos.")?;
        let nombre = format!("{} {a}", NOMBRES_MES[m as usize - 1]);
        ui.global::<Form>().set_b1(mes.cerrado);
        e.form = Some(Formulario::Mes {
            mes,
            nombre: nombre.clone(),
        });
        Ok(nombre)
    })();
    match r {
        Ok(n) => abrir_form(ui, 5, &format!("Editar {n}"), true),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

pub fn abrir_item(ui: &Ventana, est: &Est, tipo: i32, id: i64) {
    let r = (|| -> Result<String, String> {
        let mut e = est.borrow_mut();
        let cat = vistas::catalogos(&e.c)?;
        let (nombre, cuenta, orden, otros): (String, bool, i64, Vec<(Option<i64>, String)>) =
            if tipo == 0 {
                let x = cat
                    .estados
                    .iter()
                    .find(|x| x.id == Some(id))
                    .ok_or("No se encontró.")?;
                let otros = cat
                    .estados
                    .iter()
                    .filter(|y| y.id != Some(id))
                    .map(|y| (y.id, y.nombre.clone()))
                    .collect();
                (x.nombre.clone(), x.cuenta_pagado, x.orden, otros)
            } else {
                let lista = if tipo == 1 {
                    &cat.categorias
                } else {
                    &cat.fuentes
                };
                let x = lista
                    .iter()
                    .find(|x| x.id == Some(id))
                    .ok_or("No se encontró.")?;
                let otros = lista
                    .iter()
                    .filter(|y| y.id != Some(id))
                    .map(|y| (y.id, y.nombre.clone()))
                    .collect();
                (x.nombre.clone(), false, 0, otros)
            };
        let mut reasignar: Vec<Option<i64>> = vec![None];
        reasignar.extend(otros.iter().map(|o| o.0));
        let mut nombres = vec![if tipo == 1 {
            "Sin categoría".to_string()
        } else {
            "Elige…".to_string()
        }];
        nombres.extend(otros.iter().map(|o| o.1.clone()));
        let f = ui.global::<Form>();
        f.set_t1(s(&nombre));
        f.set_b1(cuenta);
        f.set_es_estado(tipo == 0);
        f.set_o1(textos(nombres));
        f.set_s1(0);
        e.form = Some(Formulario::Item {
            tipo,
            id,
            orden,
            reasignar,
        });
        Ok(nombre)
    })();
    match r {
        Ok(n) => abrir_form(ui, 6, &format!("Editar {n}"), true),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

/// Guarda el formulario abierto. Devuelve el texto del aviso o el error para el formulario.
pub fn guardar(ui: &Ventana, est: &Est) {
    let f = ui.global::<Form>();
    // Si guardar también creó o cambió pagos, el aviso permite deshacerlo.
    let mut deshacer: Option<Deshacer> = None;
    let mut pedir = None;
    let r = (|| -> Result<String, String> {
        let e = est.borrow();
        match e.form.as_ref().ok_or("No hay formulario abierto.")? {
            Formulario::Gasto {
                id,
                estados,
                categorias,
                deudas,
                tarjetas,
            } => {
                if ui.global::<crate::Comp>().get_cargando() {
                    return Err("Espera a que termine de cargar el archivo.".into());
                }
                let anio: i32 = f
                    .get_t3()
                    .trim()
                    .parse()
                    .map_err(|_| "El año debe ser un número de 4 cifras.")?;
                let entrada = GastoEntrada {
                    id: *id,
                    anio,
                    mes: f.get_s2() as u32 + 1,
                    concepto: f.get_t1().to_string(),
                    monto: f.get_t2().to_string(),
                    estado_id: *estados.get(f.get_s1() as usize).ok_or("Elige un estado.")?,
                    categoria_id: categorias.get(f.get_s3() as usize).copied().flatten(),
                    deuda_id: deudas.get(f.get_s4() as usize).copied().flatten(),
                    tarjeta_id: tarjetas.get(f.get_s5() as usize).copied().flatten(),
                    nota: f.get_t4().to_string(),
                    fuera_de_bloque: f.get_b1(),
                    fecha_pago: f.get_t5().to_string(),
                    comprobantes: e.comprobantes.clone(),
                    falta_comprobante: e.comp_falta.unwrap_or(false),
                };
                if e.comp_falta.is_none() {
                    let regla = vistas::regla_al_guardar(&e.c, &entrada)?;
                    if regla != Regla::NoPedir {
                        pedir = Some(regla);
                        return Ok(String::new());
                    }
                }
                vistas::guardar_gasto(&e.c, entrada)?;
                Ok("Gasto guardado.".into())
            }
            Formulario::Ingreso { id, fuentes } => {
                let anio: i32 = f
                    .get_t3()
                    .trim()
                    .parse()
                    .map_err(|_| "El año debe ser un número de 4 cifras.")?;
                vistas::guardar_ingreso(
                    &e.c,
                    IngresoEntrada {
                        id: *id,
                        anio,
                        mes: f.get_s2() as u32 + 1,
                        fuente_id: *fuentes
                            .get(f.get_s1() as usize)
                            .ok_or("Elige una fuente.")?,
                        monto: f.get_t2().to_string(),
                        nota: f.get_t4().to_string(),
                    },
                )?;
                Ok("Ingreso guardado.".into())
            }
            Formulario::Deuda { id } => {
                let (_, cambio) = vistas::guardar_deuda(
                    &e.c,
                    DeudaEntrada {
                        id: *id,
                        nombre: f.get_t1().to_string(),
                        total: opcional(&f.get_t2()),
                        ajuste: opcional(&f.get_t3()),
                        saldada: f.get_b1(),
                        notas: f.get_t4().to_string(),
                        cuotas: f.get_t5().to_string(),
                        primera_mes: f.get_s2().clamp(0, 12) as u32,
                        primera_anio: f.get_t6().to_string(),
                        interes: f.get_t7().to_string(),
                        interes_anual: f.get_s3() == 1,
                        crear_cuotas: f.get_b2(),
                        cargos: cargos_del_form(&f),
                    },
                    hoy(),
                )?;
                let (creadas, actualizadas) = (cambio.creadas.len(), cambio.actualizadas.len());
                let mut msg = match creadas {
                    0 => "Deuda guardada.".to_string(),
                    1 => "Deuda guardada. Se creó 1 cuota.".into(),
                    n => format!("Deuda guardada. Se crearon {n} cuotas."),
                };
                match actualizadas {
                    0 => {}
                    1 => msg += " Se actualizó 1 cuota pendiente con los cargos.",
                    n => msg += &format!(" Se actualizaron {n} cuotas pendientes con los cargos."),
                }
                if creadas + actualizadas > 0 {
                    deshacer = Some(Box::new(move |c: &_| vistas::deshacer_deuda(c, cambio)));
                }
                Ok(msg)
            }
            Formulario::Tarjeta { id } => {
                let dia = |t: &str| -> Result<Option<u8>, String> {
                    match opcional(t) {
                        None => Ok(None),
                        Some(x) => x
                            .parse()
                            .map(Some)
                            .map_err(|_| "El día debe ser un número entre 1 y 31.".into()),
                    }
                };
                vistas::guardar_tarjeta(
                    &e.c,
                    TarjetaEntrada {
                        id: *id,
                        nombre: f.get_t1().to_string(),
                        cupo: opcional(&f.get_t2()),
                        saldo: opcional(&f.get_t3()),
                        dia_corte: dia(&f.get_t4())?,
                        dia_pago: dia(&f.get_t5())?,
                        cargos: cargos_del_form(&f),
                    },
                    &crate::estado::hoy_iso(),
                )?;
                Ok("Tarjeta guardada.".into())
            }
            Formulario::Recurrente { id, categorias } => {
                let cambio = vistas::guardar_recurrente(
                    &e.c,
                    RecurrenteEntrada {
                        id: *id,
                        nombre: f.get_t1().to_string(),
                        factura: f.get_s1() == 1,
                        monto: f.get_t2().to_string(),
                        dia_pago: f.get_t3().to_string(),
                        categoria_id: categorias.get(f.get_s3() as usize).copied().flatten(),
                        desde_mes: f.get_s2() as u32 + 1,
                        desde_anio: f.get_t6().to_string(),
                        activa: f.get_b1(),
                        notas: f.get_t4().to_string(),
                    },
                    hoy(),
                )?;
                let msg = texto_cambio(&f.get_t1(), &cambio);
                deshacer = Some(Box::new(move |c: &_| {
                    vistas::deshacer_recurrente(c, cambio)
                }));
                Ok(msg)
            }
            Formulario::Mes { mes, .. } => {
                let mut m = mes.clone();
                m.cerrado = f.get_b1();
                vistas::guardar_mes(&e.c, m)?;
                Ok("Mes guardado.".into())
            }
            Formulario::Item {
                tipo, id, orden, ..
            } => {
                if *tipo == 0 {
                    vistas::guardar_estado(
                        &e.c,
                        EstadoGasto {
                            id: Some(*id),
                            nombre: f.get_t1().to_string(),
                            cuenta_pagado: f.get_b1(),
                            orden: *orden,
                        },
                    )?;
                } else {
                    vistas::guardar_item(
                        &e.c,
                        pantallas::catalogo_de(*tipo),
                        Item {
                            id: Some(*id),
                            nombre: f.get_t1().to_string(),
                        },
                    )?;
                }
                Ok(format!("«{}» guardado.", f.get_t1()))
            }
        }
    })();
    if let Some(regla) = pedir {
        return comprobantes::pedir(ui, est, Para::Formulario, &f.get_t1(), regla);
    }
    // Si vuelve a guardar tras un error, se pregunta otra vez.
    est.borrow_mut().comp_falta = None;
    match r {
        Ok(msg) => {
            cerrar_form(ui, est);
            notificaciones::notificar(ui, est, Tipo::Exito, &msg, deshacer);
            recargar(ui, est);
        }
        Err(m) => f.set_error(s(m)),
    }
}

/// Pide confirmación y prepara el borrado del registro del formulario.
pub fn borrar(ui: &Ventana, est: &Est) {
    let f = ui.global::<Form>();
    let (titulo, texto, accion): (String, String, AccionConfirmada) = {
        let e = est.borrow();
        match e.form.as_ref() {
            Some(Formulario::Gasto { id: Some(id), .. }) => {
                let id = *id;
                (
                    "¿Borrar este gasto?".into(),
                    format!("{} · {}", f.get_t1(), f.get_t2()),
                    Box::new(move |e: &mut Estado| {
                        let g = vistas::borrar_gasto(&e.c, id)?;
                        Ok((
                            "Gasto borrado.".into(),
                            Box::new(move |c: &_| vistas::restaurar_gasto(c, g).map(|_| ()))
                                as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Ingreso { id: Some(id), .. }) => {
                let id = *id;
                (
                    "¿Borrar este ingreso?".into(),
                    format!("Monto: {}", f.get_t2()),
                    Box::new(move |e: &mut Estado| {
                        let i = vistas::borrar_ingreso(&e.c, id)?;
                        Ok((
                            "Ingreso borrado.".into(),
                            Box::new(move |c: &_| vistas::restaurar_ingreso(c, i).map(|_| ()))
                                as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Deuda { id: Some(id) }) => {
                let id = *id;
                (
                    "¿Borrar esta deuda?".into(),
                    format!(
                        "{}. Sus cuotas se conservan como gastos sin deuda.",
                        f.get_t1()
                    ),
                    Box::new(move |e: &mut Estado| {
                        let reglas = repo::listar_reglas(&e.c).map_err(|x| x.to_string())?;
                        let b = vistas::borrar_deuda(&e.c, id)?;
                        let reglas = reglas_perdidas(&e.c, reglas)?;
                        Ok((
                            "Deuda borrada.".into(),
                            Box::new(move |c: &_| {
                                vistas::restaurar_deuda(c, b)?;
                                reponer_reglas(c, &reglas)
                            }) as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Tarjeta { id: Some(id) }) => {
                let id = *id;
                (
                    "¿Borrar esta tarjeta?".into(),
                    format!("{}. Sus pagos se conservan como gastos.", f.get_t1()),
                    Box::new(move |e: &mut Estado| {
                        let reglas = repo::listar_reglas(&e.c).map_err(|x| x.to_string())?;
                        let b = vistas::borrar_tarjeta(&e.c, id)?;
                        let reglas = reglas_perdidas(&e.c, reglas)?;
                        Ok((
                            "Tarjeta borrada.".into(),
                            Box::new(move |c: &_| {
                                vistas::restaurar_tarjeta(c, b)?;
                                reponer_reglas(c, &reglas)
                            }) as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Recurrente { id: Some(id), .. }) => {
                let id = *id;
                (
                    format!("¿Borrar «{}»?", f.get_t1()),
                    "Se quitan sus pagos pendientes de los meses siguientes. Los demás se conservan \
                     como gastos. Si puede volver, mejor ponla en pausa."
                        .into(),
                    Box::new(move |e: &mut Estado| {
                        let reglas = repo::listar_reglas(&e.c).map_err(|x| x.to_string())?;
                        let b = vistas::borrar_recurrente(&e.c, id, hoy())?;
                        let reglas = reglas_perdidas(&e.c, reglas)?;
                        Ok((
                            "Suscripción o factura borrada.".into(),
                            Box::new(move |c: &_| {
                                vistas::deshacer_recurrente(c, b)?;
                                reponer_reglas(c, &reglas)
                            }) as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Mes { mes, nombre }) => {
                let (id, nombre) = (mes.id.unwrap_or(0), nombre.clone());
                (
                    format!("¿Borrar {nombre}?"),
                    "Se borran también todos sus gastos e ingresos.".into(),
                    Box::new(move |e: &mut Estado| {
                        let m = vistas::borrar_mes(&e.c, id)?;
                        Ok((
                            format!("{nombre} borrado."),
                            Box::new(move |c: &_| vistas::restaurar_mes(c, m)) as Deshacer,
                        ))
                    }),
                )
            }
            Some(Formulario::Item {
                tipo,
                id,
                reasignar,
                ..
            }) => {
                let (tipo, id) = (*tipo, *id);
                let destino = reasignar.get(f.get_s1() as usize).copied().flatten();
                (
                    format!("¿Borrar «{}»?", f.get_t1()),
                    "Esta acción no se puede deshacer.".into(),
                    Box::new(move |e: &mut Estado| {
                        if tipo == 0 {
                            vistas::borrar_estado(&e.c, id, destino)?;
                        } else {
                            vistas::borrar_item(&e.c, pantallas::catalogo_de(tipo), id, destino)?;
                        }
                        Ok((
                            "Elemento borrado.".into(),
                            Box::new(|_: &_| Ok(())) as Deshacer,
                        ))
                    }),
                )
            }
            _ => return,
        }
    };
    let deshacible = !matches!(est.borrow().form, Some(Formulario::Item { .. }));
    est.borrow_mut().confirmar_exito = false;
    est.borrow_mut().confirmar_sin_deshacer = false;
    est.borrow_mut().confirmar = Some(Box::new(move |e: &mut Estado| {
        accion(e).map(|(m, d)| {
            (
                m,
                if deshacible {
                    d
                } else {
                    Box::new(|_: &_| Ok(())) as Deshacer
                },
            )
        })
    }));
    let c = ui.global::<Confirmar>();
    c.set_titulo(s(titulo));
    c.set_texto(s(texto));
    c.set_boton(s("Borrar"));
    c.set_visible(true);
}

pub fn confirmar_si(ui: &Ventana, est: &Est) {
    ui.global::<Confirmar>().set_visible(false);
    let accion = est.borrow_mut().confirmar.take();
    let Some(accion) = accion else { return };
    let deshacible = !matches!(est.borrow().form, Some(Formulario::Item { .. }))
        && !est.borrow().confirmar_sin_deshacer;
    est.borrow_mut().confirmar_sin_deshacer = false;
    let exito = est.borrow().confirmar_exito;
    let r = accion(&mut est.borrow_mut());
    cerrar_form(ui, est);
    match r {
        Ok((msg, d)) => {
            notificaciones::notificar(
                ui,
                est,
                if exito {
                    Tipo::Exito
                } else {
                    Tipo::Advertencia
                },
                &msg,
                if deshacible { Some(d) } else { None },
            );
            recargar(ui, est);
        }
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

/// Marca un gasto como pagado; si su regla lo pide, primero ofrece adjuntar el comprobante.
pub fn marcar_pagado(ui: &Ventana, est: &Est, id: i64) {
    match comprobantes::pedir_al_marcar(ui, est, id) {
        Ok(true) => {}
        Ok(false) => pagar(ui, est, id, None),
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

/// Pasa un gasto al primer estado que cuenta como pagado, con deshacer. `soporte`: los comprobantes
/// elegidos y si falta el obligatorio; sin él, quedan los que tenga.
pub fn pagar(ui: &Ventana, est: &Est, id: i64, soporte: Option<(Vec<Comprobante>, bool)>) {
    let r = (|| -> Result<(String, Deshacer), String> {
        let e = est.borrow();
        let pagado = repo::listar_estados(&e.c)
            .map_err(|x| x.to_string())?
            .into_iter()
            .find(|x| x.cuenta_pagado)
            .ok_or("No hay ningún estado que cuente como pagado. Revísalo en Catálogos.")?;
        let g = repo::gasto(&e.c, id).map_err(|x| x.to_string())?;
        let anterior = g.clone();
        let mut nuevo = g;
        nuevo.estado_id = pagado.id.unwrap_or(0);
        let (nuevos, falta) = soporte.unwrap_or((nuevo.comprobantes.clone(), false));
        nuevo.falta_comprobante = falta;
        nuevo.comprobantes = nuevos;
        guardar_con_comprobantes(&e.c, &nuevo)?;
        Ok((
            format!("«{}» marcado como {}.", anterior.concepto, pagado.nombre),
            Box::new(move |c: &_| guardar_con_comprobantes(c, &anterior)),
        ))
    })();
    match r {
        Ok((m, d)) => {
            notificaciones::notificar(ui, est, Tipo::Exito, &m, Some(d));
            recargar(ui, est);
        }
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

fn guardar_con_comprobantes(c: &Connection, g: &Gasto) -> Result<(), String> {
    let e = |x: &dyn std::fmt::Display| x.to_string();
    let tx = c.unchecked_transaction().map_err(|x| e(&x))?;
    let id = repo::guardar_gasto(&tx, g).map_err(|x| e(&x))?.id;
    repo::poner_comprobantes(&tx, id.unwrap_or(0), &g.comprobantes).map_err(|x| e(&x))?;
    tx.commit().map_err(|x| e(&x))
}

/// Reglas de comprobante que se fueron al borrar algo.
fn reglas_perdidas(
    c: &Connection,
    mut antes: Vec<(Ambito, Regla)>,
) -> Result<Vec<(Ambito, Regla)>, String> {
    let quedan = repo::listar_reglas(c).map_err(|x| x.to_string())?;
    antes.retain(|x| !quedan.iter().any(|y| y.0 == x.0));
    Ok(antes)
}

fn reponer_reglas(c: &Connection, perdidas: &[(Ambito, Regla)]) -> Result<(), String> {
    perdidas
        .iter()
        .try_for_each(|(a, r)| repo::poner_regla(c, *a, Some(*r)))
        .map_err(|x| x.to_string())
}

pub fn agregar_item(ui: &Ventana, est: &Est, tipo: i32, nombre: &str) {
    let r = {
        let e = est.borrow();
        if tipo == 0 {
            vistas::guardar_estado(
                &e.c,
                EstadoGasto {
                    id: None,
                    nombre: nombre.into(),
                    cuenta_pagado: false,
                    orden: 50,
                },
            )
            .map(|_| ())
        } else {
            vistas::guardar_item(
                &e.c,
                pantallas::catalogo_de(tipo),
                Item {
                    id: None,
                    nombre: nombre.into(),
                },
            )
            .map(|_| ())
        }
    };
    match r {
        Ok(()) => {
            notificaciones::exito(ui, est, &format!("«{}» añadido.", nombre.trim()));
            recargar(ui, est);
        }
        Err(m) => notificaciones::error(ui, est, &m),
    }
}

// ---------- Importar y exportar ----------

fn filtro_ods(d: rfd::FileDialog) -> rfd::FileDialog {
    d.add_filter("Hoja de cálculo OpenDocument", &["ods"])
}

pub fn importar(ui: &Ventana, est: &Est, forzar: bool) {
    let Some(ruta) =
        filtro_ods(rfd::FileDialog::new().set_title("Elige la hoja de cálculo")).pick_file()
    else {
        return;
    };
    let r = sueldapp_ods::importar::importar_archivo(&mut est.borrow_mut().c, &ruta, forzar);
    match r {
        Ok(inf) => {
            let ok = inf.ok;
            est.borrow_mut().ultimo_informe = Some(inf);
            {
                let mut e = est.borrow_mut();
                e.cursores.clear();
                e.inicios.clear();
                e.rango = None;
            }
            if ok {
                notificaciones::exito(ui, est, "Importación terminada.");
            } else {
                notificaciones::error(ui, est, "La importación falló; revisa el informe.");
            }
            recargar(ui, est);
        }
        Err(e) => notificaciones::error(ui, est, &e.to_string()),
    }
}

fn guardar_como(titulo: &str, nombre: &str) -> Option<std::path::PathBuf> {
    let mut r = filtro_ods(
        rfd::FileDialog::new()
            .set_title(titulo)
            .set_file_name(nombre),
    )
    .save_file()?;
    if r.extension().is_none() {
        r.set_extension("ods");
    }
    Some(r)
}

pub fn plantilla(ui: &Ventana, est: &Est) {
    let Some(ruta) = guardar_como("Guardar plantilla para llenar", "sueldapp-plantilla.ods") else {
        return;
    };
    match sueldapp_ods::escritura::exportar_plantilla(&ruta) {
        Ok(()) => notificaciones::exito(
            ui,
            est,
            &format!("Plantilla guardada en {}", ruta.display()),
        ),
        Err(e) => notificaciones::error(ui, est, &e.to_string()),
    }
}

pub fn exportar_ods(ui: &Ventana, est: &Est) {
    let Some(ruta) = guardar_como("Guardar exportación", "sueldapp-exportacion.ods") else {
        return;
    };
    let r = sueldapp_ods::escritura::exportar_ods(&est.borrow().c, &ruta);
    match r {
        Ok(()) => notificaciones::exito(ui, est, &format!("Exportado en {}", ruta.display())),
        Err(e) => notificaciones::error(ui, est, &e.to_string()),
    }
}

pub fn exportar_csv(ui: &Ventana, est: &Est) {
    let Some(carpeta) = rfd::FileDialog::new()
        .set_title("Elige la carpeta para los CSV")
        .pick_folder()
    else {
        return;
    };
    let r = sueldapp_ods::csv::exportar_csv(&est.borrow().c, &carpeta);
    match r {
        Ok(v) => notificaciones::exito(ui, est, &format!("{} archivos CSV guardados.", v.len())),
        Err(e) => notificaciones::error(ui, est, &e.to_string()),
    }
}

/// Conecta un callback de la interfaz con una acción que recibe la ventana y el estado.
pub fn con<F: Fn(&Ventana, &Est) + 'static>(ui: &Ventana, est: &Est, f: F) -> impl Fn() + 'static {
    let (debil, est): (Weak<Ventana>, Est) = (ui.as_weak(), est.clone());
    move || {
        if let Some(ui) = debil.upgrade() {
            f(&ui, &est);
        }
    }
}
