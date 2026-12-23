//! Vistas: datos ya calculados y formateados que muestra la interfaz. Todo el dinero sale del
//! núcleo como `Monto {valor, texto}`: la interfaz nunca calcula ni formatea dinero.

use crate::estado::{clave, de_clave};
use std::collections::{HashMap, HashSet};
use sueldapp_almacen::repo::{self, Catalogo, MesCompleto};
use sueldapp_almacen::Connection;
use sueldapp_dominio::calculos::{
    cargos_al_anio, cargos_al_mes, costo_mensual, estado_espera_pago, estado_mes, saldo_deuda,
    saldo_tarjeta, situacion_mes, sumar, totales_mes, Cuota, EstadoMes, ResumenEstados,
    SituacionMes, TotalesMes,
};
use sueldapp_dominio::comprobantes::{regla_de, Comprobante, Regla};
use sueldapp_dominio::formato::{dias_entre, formatear, formatear_fecha, leer_monto};
use sueldapp_dominio::paginacion::{paginar, Direccion};
use sueldapp_dominio::texto::{contiene, normalizar};
use sueldapp_dominio::{
    Cargo, Decimal, Deuda, Estado, Gasto, Ingreso, Item, Mes, Periodo, Recurrente, Tarjeta,
    TipoCargo, NOMBRES_MES,
};

type R<T> = Result<T, String>;

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

pub struct Monto {
    pub valor: Decimal,
    pub texto: String,
    pub negativo: bool,
}

fn monto(d: Decimal) -> Monto {
    Monto {
        valor: d,
        texto: formatear(d),
        negativo: d.is_sign_negative() && !d.is_zero(),
    }
}

fn nombre_periodo((anio, mes): Periodo) -> String {
    format!(
        "{} {anio}",
        NOMBRES_MES.get(mes as usize - 1).copied().unwrap_or("?")
    )
}

pub struct Totales {
    pub ingreso: Monto,
    pub total: Monto,
    pub pagado: Monto,
    pub pendiente: Monto,
    pub restante: Monto,
    pub restante_pagado: Monto,
}

fn totales(t: &TotalesMes) -> Totales {
    Totales {
        ingreso: monto(t.ingreso),
        total: monto(t.total),
        pagado: monto(t.pagado),
        pendiente: monto(t.total - t.pagado),
        restante: monto(t.restante),
        restante_pagado: monto(t.restante_pagado),
    }
}

/// Datos de apoyo para mostrar y filtrar: catálogos y periodos.
struct Contexto {
    estados: Vec<Estado>,
    periodos: HashMap<i64, Periodo>,
    deudas: HashMap<i64, String>,
    tarjetas: HashMap<i64, String>,
    categorias: HashMap<i64, String>,
    fuentes: HashMap<i64, String>,
}

impl Contexto {
    fn cargar(c: &Connection) -> R<Contexto> {
        let mapa = |v: Vec<Item>| {
            v.into_iter()
                .filter_map(|i| Some((i.id?, i.nombre)))
                .collect()
        };
        Ok(Contexto {
            estados: repo::listar_estados(c).map_err(e)?,
            periodos: repo::listar_meses(c)
                .map_err(e)?
                .into_iter()
                .filter_map(|m| Some((m.id?, (m.anio, m.mes))))
                .collect(),
            deudas: repo::listar_deudas(c)
                .map_err(e)?
                .into_iter()
                .filter_map(|d| Some((d.id?, d.nombre)))
                .collect(),
            tarjetas: repo::listar_tarjetas(c)
                .map_err(e)?
                .into_iter()
                .filter_map(|t| Some((t.id?, t.nombre)))
                .collect(),
            categorias: mapa(repo::listar_items(c, Catalogo::Categorias).map_err(e)?),
            fuentes: mapa(repo::listar_items(c, Catalogo::Fuentes).map_err(e)?),
        })
    }

    fn pagado(&self, estado_id: i64) -> bool {
        self.estados
            .iter()
            .any(|x| x.id == Some(estado_id) && x.cuenta_pagado)
    }

    fn espera_pago(&self, estado_id: i64) -> bool {
        self.estados
            .iter()
            .find(|x| x.id == Some(estado_id))
            .is_none_or(|x| estado_espera_pago(&x.nombre, x.cuenta_pagado))
    }

    fn situacion(&self, mes: Option<&Mes>, gastos: &[Gasto]) -> SituacionMes {
        situacion_mes(mes.is_some_and(|m| m.cerrado), gastos, |x| {
            self.espera_pago(x)
        })
    }

    fn periodo(&self, mes_id: i64) -> Periodo {
        self.periodos.get(&mes_id).copied().unwrap_or((0, 1))
    }

    fn gasto(&self, g: Gasto) -> GastoVista {
        let estado = self
            .estados
            .iter()
            .find(|x| x.id == Some(g.estado_id))
            .map(|x| x.nombre.clone())
            .unwrap_or_default();
        let periodo = self.periodo(g.mes_id);
        GastoVista {
            monto_texto: formatear(g.monto),
            pagado: self.pagado(g.estado_id),
            estado,
            periodo: nombre_periodo(periodo),
            deuda: g.deuda_id.and_then(|i| self.deudas.get(&i).cloned()),
            tarjeta: g.tarjeta_id.and_then(|i| self.tarjetas.get(&i).cloned()),
            categoria: g
                .categoria_id
                .and_then(|i| self.categorias.get(&i).cloned()),
            gasto: g,
        }
    }

    fn ingreso(&self, i: Ingreso) -> IngresoVista {
        IngresoVista {
            monto_texto: formatear(i.monto),
            fuente: self.fuentes.get(&i.fuente_id).cloned().unwrap_or_default(),
            ingreso: i,
        }
    }
}

pub struct GastoVista {
    pub gasto: Gasto,
    pub monto_texto: String,
    pub pagado: bool,
    pub estado: String,
    pub periodo: String,
    pub deuda: Option<String>,
    pub tarjeta: Option<String>,
    pub categoria: Option<String>,
}

pub struct IngresoVista {
    pub ingreso: Ingreso,
    pub monto_texto: String,
    pub fuente: String,
}

// ---------- Config y catálogos ----------

pub struct Catalogos {
    pub estados: Vec<Estado>,
    pub categorias: Vec<Item>,
    pub fuentes: Vec<Item>,
    pub deudas: Vec<Item>,
    pub tarjetas: Vec<Item>,
}

pub fn catalogos(c: &Connection) -> R<Catalogos> {
    Ok(Catalogos {
        estados: repo::listar_estados(c).map_err(e)?,
        categorias: repo::listar_items(c, Catalogo::Categorias).map_err(e)?,
        fuentes: repo::listar_items(c, Catalogo::Fuentes).map_err(e)?,
        deudas: repo::listar_deudas(c)
            .map_err(e)?
            .into_iter()
            .map(|d| Item {
                id: d.id,
                nombre: d.nombre,
            })
            .collect(),
        tarjetas: repo::listar_tarjetas(c)
            .map_err(e)?
            .into_iter()
            .map(|t| Item {
                id: t.id,
                nombre: t.nombre,
            })
            .collect(),
    })
}

// ---------- Meses y resúmenes ----------

pub fn guardar_mes(c: &Connection, mes: Mes) -> R<Mes> {
    if let (true, Some(id)) = (mes.cerrado, mes.id) {
        let ctx = Contexto::cargar(c)?;
        let gastos = repo::gastos_de_mes(c, id).map_err(e)?;
        if let SituacionMes::Pendientes(n) = ctx.situacion(Some(&mes), &gastos) {
            return Err(format!(
                "No puedes marcar {} como hecho: {}.",
                nombre_periodo((mes.anio, mes.mes)),
                texto_pendientes(n)
            ));
        }
    }
    repo::guardar_mes(c, &mes).map_err(e)
}

fn texto_pendientes(n: usize) -> String {
    if n == 1 {
        "falta 1 pago".into()
    } else {
        format!("faltan {n} pagos")
    }
}

/// Texto corto de la situación de un mes; vacío si no tiene gastos.
pub fn texto_situacion(s: SituacionMes) -> String {
    match s {
        SituacionMes::SinGastos => String::new(),
        SituacionMes::Pendientes(n) => {
            let t = texto_pendientes(n);
            t[..1].to_uppercase() + &t[1..]
        }
        SituacionMes::PorConfirmar => "Todo pagado".into(),
        SituacionMes::Hecho => "Hecho".into(),
    }
}

pub struct AlertaPago {
    pub gasto: GastoVista,
    /// Días hasta la fecha de pago; negativo si ya venció.
    pub dias: i64,
}

/// Pagos pendientes que vencen en `dias` o menos y, si se piden, los vencidos; primero los urgentes.
pub fn alertas_pago(c: &Connection, hoy: &str, dias: i64, vencidos: bool) -> R<Vec<AlertaPago>> {
    let tope = dias;
    let ctx = Contexto::cargar(c)?;
    let mut v: Vec<AlertaPago> = repo::todos_gastos(c)
        .map_err(e)?
        .into_iter()
        .filter(|g| !g.fuera_de_bloque && ctx.espera_pago(g.estado_id))
        .filter_map(|g| {
            let dias = dias_entre(hoy, g.fecha_pago.as_deref()?)?;
            (dias <= tope && (vencidos || dias >= 0)).then(|| AlertaPago {
                gasto: ctx.gasto(g),
                dias,
            })
        })
        .collect();
    v.sort_by_key(|a| a.dias);
    Ok(v)
}

pub fn texto_alerta(dias: i64) -> String {
    match dias {
        2.. => format!("Vence en {dias} días"),
        1 => "Vence mañana".into(),
        0 => "Vence hoy".into(),
        -1 => "Venció ayer".into(),
        _ => format!("Venció hace {} días", -dias),
    }
}

/// Resumen corto: "1 vencido, 2 próximos".
pub fn texto_alertas(alertas: &[AlertaPago]) -> String {
    let vencidos = alertas.iter().filter(|a| a.dias < 0).count();
    let proximos = alertas.len() - vencidos;
    let mut partes = Vec::new();
    match vencidos {
        0 => {}
        1 => partes.push("1 pago vencido".to_string()),
        n => partes.push(format!("{n} pagos vencidos")),
    }
    match proximos {
        0 => {}
        1 => partes.push("1 pago próximo".to_string()),
        n => partes.push(format!("{n} pagos próximos")),
    }
    partes.join(", ")
}

pub struct MesVista {
    pub estado: EstadoMes,
    pub nombre: String,
    pub total: Monto,
    pub pagado: Monto,
    pub por_pagar: Monto,
    /// Porcentaje pagado de los gastos del mes, si tiene.
    pub avance: Option<Decimal>,
}

/// Situación de todos los meses, en orden. `hoy` en `AAAA-MM-DD`.
pub fn meses_vista(c: &Connection, hoy: &str) -> R<Vec<MesVista>> {
    let ctx = Contexto::cargar(c)?;
    let gastos = repo::todos_gastos(c).map_err(e)?;
    repo::listar_meses(c)
        .map_err(e)?
        .into_iter()
        .map(|m| {
            let id = m.id.unwrap_or_default();
            let del_mes: Vec<Gasto> = gastos.iter().filter(|g| g.mes_id == id).cloned().collect();
            let periodo = (m.anio, m.mes);
            let estado = estado_mes(periodo, m.cerrado, &del_mes, |x| ctx.espera_pago(x), hoy);
            let t = totales_mes(&del_mes, &[], |x| ctx.pagado(x));
            Ok(MesVista {
                nombre: nombre_periodo(periodo),
                total: monto(t.total),
                pagado: monto(t.pagado),
                por_pagar: monto(estado.por_pagar),
                avance: sueldapp_dominio::estadisticas::porcentaje(t.pagado, t.total),
                estado,
            })
        })
        .collect()
}

/// Cifras de la situación de unos meses, para el módulo Meses y el Tablero.
pub fn cifras_meses(r: &ResumenEstados) -> Vec<(String, String, String, bool)> {
    let completos = r.hechos + r.por_confirmar;
    let dinero = |d| formatear(d);
    vec![
        (
            "Meses completos".into(),
            format!("{completos} de {}", r.con_gastos),
            format!("{} hechos", r.hechos),
            false,
        ),
        (
            "Por confirmar".into(),
            r.por_confirmar.to_string(),
            "Todo pagado, falta marcarlos".into(),
            false,
        ),
        (
            "Con pagos pendientes".into(),
            r.pendientes.to_string(),
            r.pendiente_mas_antiguo
                .map(|p| format!("El más antiguo: {}", nombre_periodo(p)))
                .unwrap_or_default(),
            false,
        ),
        (
            "Meses atrasados".into(),
            r.atrasados.to_string(),
            "Ya pasaron y deben pagos".into(),
            r.atrasados > 0,
        ),
        (
            "Pagos pendientes".into(),
            r.pagos_pendientes.to_string(),
            format!("{} atrasados", r.pagos_atrasados),
            false,
        ),
        (
            "Falta por pagar".into(),
            dinero(r.por_pagar),
            "Sin contar No ni Aplazado".into(),
            false,
        ),
        (
            "Atrasado por pagar".into(),
            dinero(r.por_pagar_atrasado),
            String::new(),
            r.por_pagar_atrasado > Decimal::ZERO,
        ),
    ]
}

/// Porcentaje de meses completos; `None` si ningún mes tiene gastos.
pub fn avance_meses(r: &ResumenEstados) -> Option<Decimal> {
    sueldapp_dominio::estadisticas::porcentaje(
        Decimal::from(r.hechos + r.por_confirmar),
        Decimal::from(r.con_gastos),
    )
}

pub struct MesesSincronizados {
    /// Meses que estaban hechos y volvieron a tener pagos pendientes.
    pub reabiertos: Vec<String>,
    /// Ids de los meses con gastos y sin pagos pendientes, confirmados o no.
    pub completos: HashSet<i64>,
    /// Los de `completos` aún sin confirmar.
    pub por_confirmar: Vec<Mes>,
}

/// Un mes hecho no puede tener pagos pendientes: si vuelve a tenerlos, deja de estar hecho.
pub fn sincronizar_meses(c: &Connection) -> R<MesesSincronizados> {
    let ctx = Contexto::cargar(c)?;
    let gastos = repo::todos_gastos(c).map_err(e)?;
    let mut r = MesesSincronizados {
        reabiertos: Vec::new(),
        completos: HashSet::new(),
        por_confirmar: Vec::new(),
    };
    for mut m in repo::listar_meses(c).map_err(e)? {
        let id = m.id.unwrap_or_default();
        let del_mes: Vec<Gasto> = gastos.iter().filter(|g| g.mes_id == id).cloned().collect();
        match ctx.situacion(Some(&m), &del_mes) {
            SituacionMes::Pendientes(_) if m.cerrado => {
                m.cerrado = false;
                repo::guardar_mes(c, &m).map_err(e)?;
                r.reabiertos.push(nombre_periodo((m.anio, m.mes)));
            }
            SituacionMes::PorConfirmar => {
                r.completos.insert(id);
                r.por_confirmar.push(m);
            }
            SituacionMes::Hecho if !del_mes.is_empty() => {
                r.completos.insert(id);
            }
            _ => {}
        }
    }
    Ok(r)
}

/// Marca o desmarca un mes como hecho.
pub fn marcar_mes(c: &Connection, id: i64, hecho: bool) -> R<Mes> {
    let mut m = repo::mes(c, id).map_err(e)?;
    m.cerrado = hecho;
    guardar_mes(c, m)
}

pub fn borrar_mes(c: &Connection, id: i64) -> R<MesCompleto> {
    repo::borrar_mes(c, id).map_err(e)
}

pub fn restaurar_mes(c: &Connection, mes: MesCompleto) -> R<()> {
    repo::restaurar_mes(c, &mes).map_err(e)
}

pub struct ResumenMes {
    pub situacion: SituacionMes,
    pub mes: Option<Mes>,
    pub nombre: String,
    pub totales: Totales,
    pub ingresos: Vec<IngresoVista>,
    pub proximos: Vec<GastoVista>,
}

pub fn resumen_mes(c: &Connection, anio: i32, mes: u32) -> R<ResumenMes> {
    let ctx = Contexto::cargar(c)?;
    let m = repo::mes_por_periodo(c, anio, mes).map_err(e)?;
    let (gastos, ingresos) = match m.as_ref().and_then(|m| m.id) {
        Some(id) => (
            repo::gastos_de_mes(c, id).map_err(e)?,
            repo::ingresos_de_mes(c, id).map_err(e)?,
        ),
        None => (vec![], vec![]),
    };
    let t = totales_mes(&gastos, &ingresos, |x| ctx.pagado(x));
    let proximos = gastos
        .iter()
        .filter(|g| !ctx.pagado(g.estado_id) && !g.fuera_de_bloque)
        .cloned()
        .map(|g| ctx.gasto(g))
        .collect();
    Ok(ResumenMes {
        situacion: ctx.situacion(m.as_ref(), &gastos),
        nombre: nombre_periodo((anio, mes)),
        mes: m,
        totales: totales(&t),
        ingresos: ingresos.into_iter().map(|i| ctx.ingreso(i)).collect(),
        proximos,
    })
}

pub struct MesDelAnio {
    pub nombre: String,
    pub existe: bool,
    pub situacion: SituacionMes,
    pub totales: Totales,
}

pub struct ResumenAnio {
    pub totales: Totales,
    pub meses: Vec<MesDelAnio>,
}

pub fn resumen_anio(c: &Connection, anio: i32) -> R<ResumenAnio> {
    let ctx = Contexto::cargar(c)?;
    let meses = repo::listar_meses(c).map_err(e)?;
    let mut lista = Vec::new();
    let mut todos = Vec::new();
    for mes in 1..=12 {
        let m = meses.iter().find(|m| m.anio == anio && m.mes == mes);
        let (t, situacion) = match m.and_then(|m| m.id) {
            Some(id) => {
                let gastos = repo::gastos_de_mes(c, id).map_err(e)?;
                (
                    totales_mes(&gastos, &repo::ingresos_de_mes(c, id).map_err(e)?, |x| {
                        ctx.pagado(x)
                    }),
                    ctx.situacion(m, &gastos),
                )
            }
            None => (TotalesMes::default(), SituacionMes::SinGastos),
        };
        lista.push(MesDelAnio {
            nombre: NOMBRES_MES[mes as usize - 1].to_string(),
            existe: m.is_some(),
            situacion,
            totales: totales(&t),
        });
        todos.push(t);
    }
    Ok(ResumenAnio {
        totales: totales(&sumar(&todos)),
        meses: lista,
    })
}

// ---------- Gastos e ingresos ----------

#[derive(Default, Clone)]
pub struct Filtro {
    pub texto: Option<String>,
    pub anio: Option<i32>,
    pub mes: Option<u32>,
    pub estado_id: Option<i64>,
    pub categoria_id: Option<i64>,
    pub deuda_id: Option<i64>,
    pub tarjeta_id: Option<i64>,
    pub recurrente_id: Option<i64>,
    /// `"pagados"` o `"pendientes"`.
    pub pago: Option<String>,
    /// `true`: con comprobante; `false`: se pagó y falta el obligatorio.
    pub con_comprobante: Option<bool>,
    /// Cursor devuelto por la página anterior (`cursor_siguiente` o `cursor_anterior`).
    pub cursor: Option<String>,
    pub direccion: Option<Direccion>,
    /// Elementos por página (10 por defecto).
    pub limite: Option<usize>,
}

pub struct Busqueda {
    pub gastos: Vec<GastoVista>,
    /// Suma y cantidad de todos los resultados, no solo de la página.
    pub total: Monto,
    pub cantidad: usize,
    pub desde: usize,
    pub hasta: usize,
    pub cursor_siguiente: Option<String>,
    pub cursor_anterior: Option<String>,
}

/// Clave de orden de los gastos: mes más reciente primero; dentro del mes, orden de la hoja.
type ClaveGasto = (std::cmp::Reverse<Periodo>, i64, i64);

fn cursor_texto(k: &ClaveGasto) -> String {
    let ((a, m), o, id) = (k.0 .0, k.1, k.2);
    format!("{a}:{m}:{o}:{id}")
}

fn cursor_clave(t: &str) -> R<ClaveGasto> {
    let p: Vec<&str> = t.split(':').collect();
    let error = || "Cursor de página inválido.".to_string();
    if p.len() != 4 {
        return Err(error());
    }
    Ok((
        std::cmp::Reverse((
            p[0].parse().map_err(|_| error())?,
            p[1].parse().map_err(|_| error())?,
        )),
        p[2].parse().map_err(|_| error())?,
        p[3].parse().map_err(|_| error())?,
    ))
}

pub fn buscar_gastos(c: &Connection, filtro: Filtro) -> R<Busqueda> {
    let ctx = Contexto::cargar(c)?;
    let texto = filtro.texto.unwrap_or_default();
    let mut v: Vec<Gasto> = repo::todos_gastos(c)
        .map_err(e)?
        .into_iter()
        .filter(|g| {
            let (a, m) = ctx.periodo(g.mes_id);
            (texto.trim().is_empty()
                || contiene(&g.concepto, texto.trim())
                || contiene(&g.nota, texto.trim())
                || g.comprobantes
                    .iter()
                    .any(|x| contiene(&x.nombre, texto.trim())))
                && filtro.anio.is_none_or(|x| x == a)
                && filtro.mes.is_none_or(|x| x == m)
                && filtro.estado_id.is_none_or(|x| x == g.estado_id)
                && filtro
                    .categoria_id
                    .is_none_or(|x| Some(x) == g.categoria_id)
                && filtro.deuda_id.is_none_or(|x| Some(x) == g.deuda_id)
                && filtro.tarjeta_id.is_none_or(|x| Some(x) == g.tarjeta_id)
                && filtro
                    .recurrente_id
                    .is_none_or(|x| Some(x) == g.recurrente_id)
                && match filtro.con_comprobante {
                    Some(true) => !g.comprobantes.is_empty(),
                    // La marca puede venir de antes: reimportar o borrar un estado la conservan.
                    Some(false) => g.falta_comprobante && ctx.pagado(g.estado_id),
                    None => true,
                }
                && match filtro.pago.as_deref() {
                    Some("pagados") => ctx.pagado(g.estado_id),
                    Some("pendientes") => !ctx.pagado(g.estado_id),
                    _ => true,
                }
        })
        .collect();
    let clave = |g: &Gasto| -> ClaveGasto {
        (
            std::cmp::Reverse(ctx.periodo(g.mes_id)),
            g.orden,
            g.id.unwrap_or(0),
        )
    };
    v.sort_by_key(clave);
    let total = v.iter().map(|g| g.monto).sum();
    let cursor = filtro.cursor.as_deref().map(cursor_clave).transpose()?;
    let p = paginar(
        v,
        clave,
        cursor.as_ref(),
        filtro.direccion.unwrap_or_default(),
        filtro.limite.unwrap_or(10),
    );
    Ok(Busqueda {
        total: monto(total),
        cantidad: p.cantidad,
        desde: p.desde,
        hasta: p.hasta,
        cursor_siguiente: p.cursor_siguiente.as_ref().map(cursor_texto),
        cursor_anterior: p.cursor_anterior.as_ref().map(cursor_texto),
        gastos: p.elementos.into_iter().map(|g| ctx.gasto(g)).collect(),
    })
}

/// Datos de un formulario de gasto. El monto llega como lo escribió el usuario.
pub struct GastoEntrada {
    pub id: Option<i64>,
    pub anio: i32,
    pub mes: u32,
    pub concepto: String,
    pub monto: String,
    pub estado_id: i64,
    pub categoria_id: Option<i64>,
    pub deuda_id: Option<i64>,
    pub tarjeta_id: Option<i64>,
    pub nota: String,
    pub fuera_de_bloque: bool,
    /// Tal como la escribió el usuario (`día/mes/año`); vacío si no hay.
    pub fecha_pago: String,
    pub comprobantes: Vec<Comprobante>,
    /// Se decidió pagar sin el comprobante obligatorio.
    pub falta_comprobante: bool,
}

/// Id del mes; lo crea si no existe.
fn mes_id(c: &Connection, anio: i32, mes: u32) -> R<i64> {
    let m = repo::guardar_mes(
        c,
        &Mes {
            id: None,
            anio,
            mes,
            cerrado: repo::mes_por_periodo(c, anio, mes)
                .map_err(e)?
                .is_some_and(|m| m.cerrado),
        },
    )
    .map_err(e)?;
    m.id.ok_or_else(|| "mes sin id".to_string())
}

/// Regla que se aplica a un pago según su categoría, deuda, tarjeta y suscripción.
pub fn regla_de_pago(c: &Connection, g: &Gasto) -> R<Regla> {
    Ok(regla_de(g, &repo::listar_reglas(c).map_err(e)?))
}

/// Si guardar este formulario marca el pago como pagado y hay que pedir un comprobante. Los datos
/// inválidos dan su error antes de preguntar nada.
pub fn regla_al_guardar(c: &Connection, gasto: &GastoEntrada) -> R<Regla> {
    let (g, previo) = leer_gasto(c, gasto)?;
    g.validar().map_err(e)?;
    let ctx = Contexto::cargar(c)?;
    let ya_pagado = previo.is_some_and(|p| ctx.pagado(p.estado_id));
    if ya_pagado || !ctx.pagado(g.estado_id) || !gasto.comprobantes.is_empty() {
        return Ok(Regla::NoPedir);
    }
    regla_de_pago(c, &g)
}

pub fn guardar_gasto(c: &Connection, gasto: GastoEntrada) -> R<GastoVista> {
    let (mut g, _) = leer_gasto(c, &gasto)?;
    let tx = c.unchecked_transaction().map_err(e)?;
    g.mes_id = mes_id(&tx, gasto.anio, gasto.mes)?;
    let g = repo::guardar_gasto(&tx, &g).map_err(e)?;
    let id = g.id.ok_or("gasto sin id")?;
    repo::poner_comprobantes(&tx, id, &gasto.comprobantes).map_err(e)?;
    let g = repo::gasto(&tx, id).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(Contexto::cargar(c)?.gasto(g))
}

/// El gasto como quedaría (sin mes todavía) y como está.
fn leer_gasto(c: &Connection, gasto: &GastoEntrada) -> R<(Gasto, Option<Gasto>)> {
    let previo = gasto
        .id
        .map(|id| repo::gasto(c, id))
        .transpose()
        .map_err(e)?;
    let monto = leer_monto(&gasto.monto).map_err(e)?;
    let ctx = Contexto::cargar(c)?;
    let g = Gasto {
        id: gasto.id,
        mes_id: 0,
        concepto: gasto.concepto.clone(),
        monto,
        estado_id: gasto.estado_id,
        categoria_id: gasto.categoria_id,
        deuda_id: gasto.deuda_id,
        tarjeta_id: gasto.tarjeta_id,
        // El desglose de la hoja solo vale mientras el monto no cambie.
        desglose: previo
            .as_ref()
            .filter(|p| p.monto == monto)
            .and_then(|p| p.desglose.clone()),
        nota: gasto.nota.clone(),
        fuera_de_bloque: gasto.fuera_de_bloque,
        orden: previo.as_ref().map(|p| p.orden).unwrap_or(i64::MAX / 2),
        recurrente_id: previo.as_ref().and_then(|p| p.recurrente_id),
        // Los cargos son de la cuota de esa deuda: en otra, o sin deuda, ya no valen.
        cargos: previo
            .as_ref()
            .filter(|p| p.deuda_id == gasto.deuda_id)
            .map_or(Decimal::ZERO, |p| p.cargos.min(monto)),
        origen: previo.as_ref().and_then(|p| p.origen.clone()),
        fecha_pago: sueldapp_dominio::formato::leer_fecha(&gasto.fecha_pago).map_err(e)?,
        // Al adjuntarlo, o si deja de estar pagado, ya no falta. La marca previa solo vale si seguía
        // pagado.
        falta_comprobante: (gasto.falta_comprobante
            || previo
                .as_ref()
                .is_some_and(|p| p.falta_comprobante && ctx.pagado(p.estado_id)))
            && gasto.comprobantes.is_empty()
            && ctx.pagado(gasto.estado_id),
        comprobantes: Vec::new(),
    };
    Ok((g, previo))
}

pub fn borrar_gasto(c: &Connection, id: i64) -> R<Gasto> {
    repo::borrar_gasto(c, id).map_err(e)
}

pub fn restaurar_gasto(c: &Connection, gasto: Gasto) -> R<Gasto> {
    repo::restaurar_gasto(c, &gasto).map_err(e)
}

pub struct IngresoEntrada {
    pub id: Option<i64>,
    pub anio: i32,
    pub mes: u32,
    pub fuente_id: i64,
    pub monto: String,
    pub nota: String,
}

pub fn guardar_ingreso(c: &Connection, ingreso: IngresoEntrada) -> R<IngresoVista> {
    let previo = ingreso
        .id
        .map(|id| repo::ingreso(c, id))
        .transpose()
        .map_err(e)?;
    let monto = leer_monto(&ingreso.monto).map_err(e)?;
    let i = Ingreso {
        id: ingreso.id,
        mes_id: mes_id(c, ingreso.anio, ingreso.mes)?,
        fuente_id: ingreso.fuente_id,
        monto,
        desglose: previo
            .as_ref()
            .filter(|p| p.monto == monto)
            .and_then(|p| p.desglose.clone()),
        nota: ingreso.nota,
        origen: previo.and_then(|p| p.origen),
    };
    let i = repo::guardar_ingreso(c, &i).map_err(e)?;
    Ok(Contexto::cargar(c)?.ingreso(i))
}

pub fn borrar_ingreso(c: &Connection, id: i64) -> R<Ingreso> {
    repo::borrar_ingreso(c, id).map_err(e)
}

pub fn restaurar_ingreso(c: &Connection, ingreso: Ingreso) -> R<Ingreso> {
    repo::restaurar_ingreso(c, &ingreso).map_err(e)
}

// ---------- Cargos del banco ----------

/// Una fila del formulario, como la escribió la persona.
pub struct CargoEntrada {
    pub tipo: TipoCargo,
    pub nombre: String,
    pub monto: String,
    pub cada: u32,
}

/// Las filas vacías no cuentan; una cuota de manejo de 0 es no tenerla.
fn leer_cargos(filas: Vec<CargoEntrada>) -> R<Vec<Cargo>> {
    let mut v = Vec::new();
    for f in filas {
        let nombre = f.nombre.trim().to_string();
        let manejo = f.tipo == TipoCargo::Manejo;
        if f.monto.trim().is_empty() {
            if manejo || nombre.is_empty() {
                continue;
            }
            return Err(format!("Escribe el monto de «{nombre}»."));
        }
        let monto = leer_monto(&f.monto).map_err(e)?;
        if !(manejo && monto.is_zero()) {
            v.push(Cargo {
                tipo: f.tipo,
                nombre,
                monto,
                cada: f.cada,
            });
        }
    }
    Ok(v)
}

/// Mientras se escribe: cuánto suman las filas con monto, y lo de cada mes para la cuota.
pub fn vista_previa_cargos(filas: Vec<CargoEntrada>) -> (String, Decimal) {
    let v: Vec<Cargo> = filas
        .into_iter()
        .filter_map(|f| leer_cargos(vec![f]).ok()?.pop())
        .collect();
    (texto_cargos(&v), cargos_al_mes(&v))
}

/// "$ 33.000,00 cada mes · $ 396.000,00 al año". Vacío sin cargos.
fn texto_cargos(cargos: &[Cargo]) -> String {
    let (mes, anio) = (cargos_al_mes(cargos), cargos_al_anio(cargos));
    match (cargos.is_empty(), mes.is_zero(), anio.is_zero()) {
        (true, ..) => String::new(),
        (_, _, true) => "Solo por uso o una vez".into(),
        (_, true, _) => format!("{} al año", formatear(anio)),
        _ => format!("{} cada mes · {} al año", formatear(mes), formatear(anio)),
    }
}

/// Cada cargo con su monto: "Seguro de vida: $ 8.000,00 cada mes · Comisión Avance: …".
fn detalle_cargos(cargos: &[Cargo]) -> String {
    let uno = |x: &Cargo| {
        let clase = match x.tipo {
            TipoCargo::Manejo => "",
            TipoCargo::Comision => "Comisión ",
            TipoCargo::Seguro => "Seguro ",
        };
        // Sin repetir la palabra si el nombre ya empieza por ella.
        let clase = if normalizar(&x.nombre).starts_with(normalizar(clase).trim()) {
            ""
        } else {
            clase
        };
        let cada = match x.cada {
            1 => "cada mes",
            3 => "cada 3 meses",
            12 => "cada año",
            _ => "por uso o una vez",
        };
        format!("{clase}{}: {} {cada}", x.nombre, formatear(x.monto))
    };
    cargos.iter().map(uno).collect::<Vec<_>>().join(" · ")
}

// ---------- Deudas ----------

pub struct DeudaVista {
    pub deuda: Deuda,
    pub total_texto: Option<String>,
    pub pagado: Monto,
    pub pendiente: Option<Monto>,
    pub progreso: Option<Decimal>,
    pub cuotas_pagadas: usize,
    pub cuotas_total: usize,
    pub fin_estimado: Option<String>,
    /// "Cuota de $ … · Intereses $ …" cuando la deuda tiene interés.
    pub plan_texto: Option<String>,
    /// Lo que suman los cargos y lo ya pagado en ellos; vacío si no tiene.
    pub cargos_texto: String,
    pub cargos_detalle: String,
    pub cuotas: Vec<GastoVista>,
}

/// Resumen del plan para mostrar: cuota, total a pagar e intereses. Vacío sin plan.
pub fn texto_plan(d: &Deuda) -> Option<String> {
    let plan = d.plan();
    let (total, a_pagar) = (d.total?, d.total_a_pagar()?);
    let cuota = *plan.first()?;
    let cargos = cargos_al_mes(&d.cargos);
    let mut t = format!("Cuota de {}", formatear(cuota + cargos));
    if !cargos.is_zero() {
        t += &format!(", con {} de cargos", formatear(cargos));
    }
    t += &if a_pagar > total {
        format!(
            " · Total a pagar {} · Intereses {}",
            formatear(a_pagar),
            formatear(a_pagar - total)
        )
    } else {
        " · Sin intereses".into()
    };
    if !cargos.is_zero() {
        let todos = cargos * Decimal::from(plan.len());
        t += &format!(" · Cargos aparte {}", formatear(todos));
    }
    Some(t)
}

/// Porcentaje escrito por la persona: "2,1", "1.875" o "26,82".
fn leer_porcentaje(texto: &str) -> R<Decimal> {
    use std::str::FromStr;
    Decimal::from_str(&texto.trim().replace(',', "."))
        .map_err(|_| "Escribe el interés como un número, por ejemplo 2,1.".to_string())
}

/// Vista previa del formulario de deuda, a partir de lo que va escribiendo la persona.
/// `cargos`: lo que suman los de cada mes.
pub fn vista_previa_plan(
    total: &str,
    cuotas: &str,
    interes: &str,
    anual: bool,
    cargos: Decimal,
) -> String {
    let d = Deuda {
        id: None,
        nombre: String::new(),
        total: leer_monto(total).ok(),
        ajuste: Decimal::ZERO,
        saldada: false,
        notas: String::new(),
        origen: None,
        cuotas: cuotas.trim().parse().ok().filter(|n| *n > 0),
        interes: leer_porcentaje(interes).ok(),
        interes_anual: anual,
        primera: None,
        cargos: vec![Cargo {
            tipo: TipoCargo::Seguro,
            nombre: String::new(),
            monto: cargos,
            cada: 1,
        }],
    };
    texto_plan(&d).unwrap_or_default()
}

pub fn listar_deudas(c: &Connection) -> R<Vec<DeudaVista>> {
    let ctx = Contexto::cargar(c)?;
    let gastos = repo::todos_gastos(c).map_err(e)?;
    let mut v = Vec::new();
    for d in repo::listar_deudas(c).map_err(e)? {
        let mut propias: Vec<Gasto> = gastos
            .iter()
            .filter(|g| g.deuda_id.is_some() && g.deuda_id == d.id)
            .cloned()
            .collect();
        propias.sort_by_key(|g| (ctx.periodo(g.mes_id), g.orden));
        let cuotas: Vec<Cuota> = propias
            .iter()
            .map(|g| Cuota {
                monto: g.monto - g.cargos,
                pagada: ctx.pagado(g.estado_id),
                periodo: ctx.periodo(g.mes_id),
            })
            .collect();
        let s = saldo_deuda(d.total_a_pagar(), d.ajuste, &cuotas, d.cuotas);
        let en_cargos: Decimal = propias
            .iter()
            .filter(|g| ctx.pagado(g.estado_id))
            .map(|g| g.cargos)
            .sum();
        let mut cargos_texto = texto_cargos(&d.cargos);
        if !en_cargos.is_zero() {
            if !cargos_texto.is_empty() {
                cargos_texto += " · ";
            }
            cargos_texto += &format!("Ya pagaste {}", formatear(en_cargos));
        }
        v.push(DeudaVista {
            cargos_texto,
            cargos_detalle: detalle_cargos(&d.cargos),
            total_texto: d.total_a_pagar().map(formatear),
            plan_texto: d.interes.filter(|i| !i.is_zero()).and(texto_plan(&d)),
            pagado: monto(s.pagado),
            pendiente: s.pendiente.map(monto),
            progreso: s.progreso,
            cuotas_pagadas: s.cuotas_pagadas,
            cuotas_total: s.cuotas_total,
            fin_estimado: s.fin_estimado.map(nombre_periodo),
            cuotas: propias.into_iter().map(|g| ctx.gasto(g)).collect(),
            deuda: d,
        });
    }
    Ok(v)
}

fn monto_opcional(t: &Option<String>) -> R<Option<Decimal>> {
    match t.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => leer_monto(s).map(Some).map_err(e),
    }
}

pub struct DeudaEntrada {
    pub id: Option<i64>,
    pub nombre: String,
    pub total: Option<String>,
    pub ajuste: Option<String>,
    pub saldada: bool,
    pub notas: String,
    /// Tal como la escribió el usuario; vacío si no se conoce.
    pub cuotas: String,
    /// 1–12, o 0 si no se sabe.
    pub primera_mes: u32,
    pub primera_anio: String,
    pub interes: String,
    pub interes_anual: bool,
    /// Crear las cuotas que falten desde la primera.
    pub crear_cuotas: bool,
    pub cargos: Vec<CargoEntrada>,
}

/// Lo que cambió al guardar una deuda.
pub struct CambioDeuda {
    previa: Option<Deuda>,
    /// Ids de las cuotas creadas.
    pub creadas: Vec<i64>,
    /// Cuotas pendientes a las que les cambió la parte de cargos, como estaban.
    pub actualizadas: Vec<Gasto>,
}

/// Guarda la deuda, lleva los cargos nuevos a sus cuotas pendientes desde `hoy` (mes actual) y, si se
/// pide, crea las cuotas que falten.
pub fn guardar_deuda(c: &Connection, deuda: DeudaEntrada, hoy: Periodo) -> R<(Deuda, CambioDeuda)> {
    let tx = c.unchecked_transaction().map_err(e)?;
    let crear = deuda.crear_cuotas;
    let previa = deuda
        .id
        .map(|id| repo::deuda(&tx, id))
        .transpose()
        .map_err(e)?;
    let deuda = guardar_solo_deuda(&tx, deuda)?;
    let actualizadas = match &previa {
        Some(p) => actualizar_cargos(&tx, p, &deuda, hoy)?,
        None => Vec::new(),
    };
    let creadas = if crear {
        crear_cuotas(&tx, &deuda)?
    } else {
        Vec::new()
    };
    tx.commit().map_err(e)?;
    let cambio = CambioDeuda {
        previa,
        creadas,
        actualizadas,
    };
    Ok((deuda, cambio))
}

/// Quita las cuotas creadas y, si cambiaron las pendientes, las deja como estaban junto con la deuda.
pub fn deshacer_deuda(c: &Connection, x: CambioDeuda) -> R<()> {
    let tx = c.unchecked_transaction().map_err(e)?;
    for id in &x.creadas {
        repo::borrar_gasto(&tx, *id).map_err(e)?;
    }
    if let (Some(p), false) = (&x.previa, x.actualizadas.is_empty()) {
        repo::guardar_deuda(&tx, p).map_err(e)?;
    }
    for g in &x.actualizadas {
        repo::guardar_gasto(&tx, g).map_err(e)?;
    }
    tx.commit().map_err(e)
}

/// Cambia la parte de cargos de las cuotas pendientes desde este mes. Solo toca las que siguen el
/// plan de la deuda: una cuota con otro monto la escribió la persona. Devuelve cómo estaban.
fn actualizar_cargos(c: &Connection, antes: &Deuda, ahora: &Deuda, hoy: Periodo) -> R<Vec<Gasto>> {
    let (viejos, nuevos) = (cargos_al_mes(&antes.cargos), cargos_al_mes(&ahora.cargos));
    if viejos == nuevos {
        return Ok(Vec::new());
    }
    let ctx = Contexto::cargar(c)?;
    let mut plan = antes.plan();
    plan.extend(ahora.plan());
    let mut cambiadas = Vec::new();
    for g in repo::todos_gastos(c).map_err(e)? {
        let base = g.monto - g.cargos;
        if g.deuda_id != ahora.id
            || !ctx.espera_pago(g.estado_id)
            || ctx.periodo(g.mes_id) < hoy
            || g.cargos != viejos
            || !plan.contains(&base)
        {
            continue;
        }
        let mut n = g.clone();
        n.cargos = nuevos;
        n.monto = base + nuevos;
        n.desglose = None;
        repo::guardar_gasto(c, &n).map_err(e)?;
        cambiadas.push(g);
    }
    Ok(cambiadas)
}

/// Estado con el que nacen los pagos que crea la app.
fn estado_pendiente(c: &Connection, ctx: &Contexto) -> R<i64> {
    repo::id_estado(c, "Pendiente")
        .ok()
        .or_else(|| {
            ctx.estados
                .iter()
                .find(|x| !x.cuenta_pagado)
                .and_then(|x| x.id)
        })
        .ok_or_else(|| "No hay un estado de pago pendiente. Revísalo en Catálogos.".into())
}

/// Cuotas que faltan entre la primera y la última: una por mes, sin tocar los meses que ya tienen
/// una cuota de esta deuda. El monto sale del plan más los cargos de cada mes o, sin total, de la
/// cuota ya registrada.
fn crear_cuotas(c: &Connection, d: &Deuda) -> R<Vec<i64>> {
    let (Some(n), Some((a, m)), Some(id)) = (d.cuotas, d.primera, d.id) else {
        return Ok(Vec::new());
    };
    let ctx = Contexto::cargar(c)?;
    let propias: Vec<Gasto> = repo::todos_gastos(c)
        .map_err(e)?
        .into_iter()
        .filter(|g| g.deuda_id == Some(id))
        .collect();
    let ocupados: HashSet<Periodo> = propias.iter().map(|g| ctx.periodo(g.mes_id)).collect();
    let plan = d.plan();
    let modelo = propias.first();
    let al_mes = cargos_al_mes(&d.cargos);
    let estado = estado_pendiente(c, &ctx)?;
    let mut creadas = Vec::new();
    for k in 0..n {
        let i = a * 12 + m as i32 - 1 + k as i32;
        let periodo = (i.div_euclid(12), i.rem_euclid(12) as u32 + 1);
        if ocupados.contains(&periodo) {
            continue;
        }
        let (monto, cargos) = plan
            .get(k as usize)
            .map(|cuota| (*cuota + al_mes, al_mes))
            .or(modelo.map(|g| (g.monto, g.cargos)))
            .ok_or(
                "Para crear las cuotas escribe el total de la deuda o registra la primera cuota.",
            )?;
        let g = repo::guardar_gasto(
            c,
            &Gasto {
                id: None,
                mes_id: mes_id(c, periodo.0, periodo.1)?,
                concepto: format!("{} - Cuota {}", d.nombre.trim(), k + 1),
                monto,
                estado_id: estado,
                categoria_id: modelo.and_then(|g| g.categoria_id),
                deuda_id: Some(id),
                tarjeta_id: None,
                desglose: None,
                nota: String::new(),
                fuera_de_bloque: false,
                orden: i64::MAX / 2,
                origen: None,
                fecha_pago: None,
                recurrente_id: None,
                cargos,
                comprobantes: vec![],
                falta_comprobante: false,
            },
        )
        .map_err(e)?;
        creadas.extend(g.id);
    }
    Ok(creadas)
}

fn guardar_solo_deuda(c: &Connection, deuda: DeudaEntrada) -> R<Deuda> {
    let previo = deuda
        .id
        .map(|id| repo::deuda(c, id))
        .transpose()
        .map_err(e)?;
    let d =
        Deuda {
            id: deuda.id,
            nombre: deuda.nombre,
            total: monto_opcional(&deuda.total)?,
            ajuste: monto_opcional(&deuda.ajuste)?.unwrap_or_default(),
            saldada: deuda.saldada,
            notas: deuda.notas,
            origen: previo.and_then(|p| p.origen),
            cuotas: match deuda.cuotas.trim() {
                "" => None,
                t => Some(
                    t.parse()
                        .map_err(|_| "El número de cuotas debe ser un número entero, como 12.")?,
                ),
            },
            interes: match deuda.interes.trim() {
                "" => None,
                t => Some(leer_porcentaje(t)?),
            },
            interes_anual: deuda.interes_anual,
            primera: match deuda.primera_mes {
                0 => None,
                m => Some((
                    deuda.primera_anio.trim().parse().map_err(|_| {
                        "El año de la primera cuota debe ser un número de 4 cifras."
                    })?,
                    m,
                )),
            },
            cargos: leer_cargos(deuda.cargos)?,
        };
    repo::guardar_deuda(c, &d).map_err(e)
}

pub struct Borrado<T> {
    pub registro: T,
    pub vinculados: Vec<i64>,
}

pub fn borrar_deuda(c: &Connection, id: i64) -> R<Borrado<Deuda>> {
    let (registro, vinculados) = repo::borrar_deuda(c, id).map_err(e)?;
    Ok(Borrado {
        registro,
        vinculados,
    })
}

pub fn restaurar_deuda(c: &Connection, borrado: Borrado<Deuda>) -> R<Deuda> {
    repo::restaurar_deuda(c, &borrado.registro, &borrado.vinculados).map_err(e)
}

// ---------- Suscripciones y facturas ----------

pub struct RecurrenteVista {
    pub recurrente: Recurrente,
    pub monto_texto: String,
    /// Fecha (o mes) del pago pendiente más antiguo.
    pub por_pagar: Option<String>,
    pub total_pagado: Monto,
    pub pagos: usize,
}

pub fn listar_recurrentes(c: &Connection) -> R<Vec<RecurrenteVista>> {
    let ctx = Contexto::cargar(c)?;
    let gastos = repo::todos_gastos(c).map_err(e)?;
    Ok(repo::listar_recurrentes(c)
        .map_err(e)?
        .into_iter()
        .map(|r| {
            let pagos: Vec<&Gasto> = gastos
                .iter()
                .filter(|g| g.recurrente_id.is_some() && g.recurrente_id == r.id)
                .collect();
            RecurrenteVista {
                monto_texto: formatear(r.monto),
                por_pagar: pagos
                    .iter()
                    .filter(|g| ctx.espera_pago(g.estado_id))
                    .min_by_key(|g| ctx.periodo(g.mes_id))
                    .map(|g| match &g.fecha_pago {
                        Some(f) => formatear_fecha(f),
                        None => nombre_periodo(ctx.periodo(g.mes_id)),
                    }),
                total_pagado: monto(
                    pagos
                        .iter()
                        .filter(|g| ctx.pagado(g.estado_id))
                        .map(|g| g.monto)
                        .sum(),
                ),
                pagos: pagos.len(),
                recurrente: r,
            }
        })
        .collect())
}

/// Lo que cuestan las activas: al mes, al año, y cuánto es de suscripciones y de facturas.
pub fn cifras_recurrentes(lista: &[RecurrenteVista]) -> Vec<(String, String, String, bool)> {
    let activas = || lista.iter().map(|v| &v.recurrente).filter(|r| r.activa);
    let total = costo_mensual(activas());
    let grupo = |factura: bool| {
        let n = activas().filter(|r| r.factura == factura).count();
        (
            formatear(costo_mensual(activas().filter(|r| r.factura == factura))),
            format!("{n} {}", if n == 1 { "activa" } else { "activas" }),
        )
    };
    let (suscripciones, facturas) = (grupo(false), grupo(true));
    vec![
        ("Al mes".into(), formatear(total), String::new(), false),
        (
            "Al año".into(),
            formatear(total * Decimal::from(12)),
            "Si nada cambia".into(),
            false,
        ),
        (
            "Suscripciones al mes".into(),
            suscripciones.0,
            suscripciones.1,
            false,
        ),
        ("Facturas al mes".into(), facturas.0, facturas.1, false),
    ]
}

pub struct RecurrenteEntrada {
    pub id: Option<i64>,
    pub nombre: String,
    pub factura: bool,
    pub monto: String,
    /// Tal como lo escribió el usuario; vacío si no tiene.
    pub dia_pago: String,
    pub categoria_id: Option<i64>,
    pub desde_mes: u32,
    pub desde_anio: String,
    pub activa: bool,
    pub notas: String,
}

/// Lo que cambió al guardar o borrar una suscripción, para poder deshacerlo entero.
pub struct CambioRecurrente {
    id: i64,
    /// Cómo estaba; `None` si es nueva.
    previa: Option<Recurrente>,
    /// Si se borró, los pagos que tenía enlazados.
    borrada: Option<Vec<i64>>,
    pub creados: Vec<i64>,
    /// Pagos que ya existían y se enlazaron, como estaban.
    pub enlazados: Vec<Gasto>,
    cambiados: Vec<Gasto>,
    pub quitados: Vec<Gasto>,
}

/// Guarda la suscripción, pone al día sus pagos pendientes y crea los que falten. `hoy`: mes actual.
pub fn guardar_recurrente(
    c: &Connection,
    r: RecurrenteEntrada,
    hoy: Periodo,
) -> R<CambioRecurrente> {
    let tx = c.unchecked_transaction().map_err(e)?;
    let previa =
        r.id.map(|id| repo::recurrente(&tx, id))
            .transpose()
            .map_err(e)?;
    let desde = (
        r.desde_anio
            .trim()
            .parse()
            .map_err(|_| "El año debe ser un número de 4 cifras.")?,
        r.desde_mes,
    );
    let generado = match &previa {
        Some(p) if p.desde == desde => match (p.activa, r.activa) {
            // Al reanudar no se cobran los meses en pausa.
            (false, true) => p.generado.max(Some(de_clave(clave(hoy) - 1))),
            // En pausa se quitan los pagos de los meses siguientes: al reanudar vuelven a crearse.
            (_, false) => p.generado.map(|g| g.min(hoy)),
            _ => p.generado,
        },
        _ => None,
    };
    let nueva = repo::guardar_recurrente(
        &tx,
        &Recurrente {
            id: r.id,
            nombre: r.nombre.trim().to_string(),
            factura: r.factura,
            monto: leer_monto(&r.monto).map_err(e)?,
            dia_pago: match r.dia_pago.trim() {
                "" => None,
                t => Some(
                    t.parse()
                        .map_err(|_| "El día debe ser un número entre 1 y 31.")?,
                ),
            },
            categoria_id: r.categoria_id,
            desde,
            activa: r.activa,
            notas: r.notas,
            generado,
        },
    )
    .map_err(e)?;
    let mut cambio = CambioRecurrente {
        id: nueva.id.unwrap_or_default(),
        previa,
        borrada: None,
        creados: Vec::new(),
        enlazados: Vec::new(),
        cambiados: Vec::new(),
        quitados: Vec::new(),
    };
    if !nueva.activa {
        cambio.quitados = quitar_pagos_futuros(&tx, cambio.id, hoy)?;
    }
    if let Some(p) = &cambio.previa {
        cambio.cambiados = actualizar_pendientes(&tx, p, &nueva, hoy)?;
    }
    let (creados, enlazados) = crear_pagos(&tx, &nueva, hoy)?;
    cambio.creados = creados;
    cambio.enlazados = enlazados;
    tx.commit().map_err(e)?;
    Ok(cambio)
}

/// Pagos sin pagar de una suscripción desde el mes `desde`.
fn pendientes_de(c: &Connection, ctx: &Contexto, id: i64, desde: Periodo) -> R<Vec<Gasto>> {
    Ok(repo::todos_gastos(c)
        .map_err(e)?
        .into_iter()
        .filter(|g| {
            g.recurrente_id == Some(id)
                && ctx.espera_pago(g.estado_id)
                && ctx.periodo(g.mes_id) >= desde
        })
        .collect())
}

fn quitar_pagos_futuros(c: &Connection, id: i64, hoy: Periodo) -> R<Vec<Gasto>> {
    let ctx = Contexto::cargar(c)?;
    let v = pendientes_de(c, &ctx, id, de_clave(clave(hoy) + 1))?;
    for g in &v {
        repo::borrar_gasto(c, g.id.unwrap_or_default()).map_err(e)?;
    }
    Ok(v)
}

/// Lleva los datos nuevos a los pagos pendientes desde este mes, salvo lo que la persona cambió a
/// mano en cada pago. Devuelve los que cambiaron, como estaban.
fn actualizar_pendientes(
    c: &Connection,
    antes: &Recurrente,
    ahora: &Recurrente,
    hoy: Periodo,
) -> R<Vec<Gasto>> {
    let ctx = Contexto::cargar(c)?;
    let mut cambiados = Vec::new();
    for g in pendientes_de(c, &ctx, ahora.id.unwrap_or_default(), hoy)? {
        let periodo = ctx.periodo(g.mes_id);
        let mut n = g.clone();
        if g.concepto == antes.nombre {
            n.concepto = ahora.nombre.clone();
        }
        if g.monto == antes.monto && antes.monto != ahora.monto {
            n.monto = ahora.monto;
            n.desglose = None;
        }
        if g.categoria_id == antes.categoria_id {
            n.categoria_id = ahora.categoria_id;
        }
        if g.fecha_pago == antes.fecha_pago(periodo) {
            n.fecha_pago = ahora.fecha_pago(periodo);
        }
        if n != g {
            repo::guardar_gasto(c, &n).map_err(e)?;
            cambiados.push(g);
        }
    }
    Ok(cambiados)
}

/// Crea el pago de cada mes que falte, hasta el mes siguiente a `hoy` (así las alertas avisan
/// antes de que cambie el mes). Si en el mes ya hay un gasto con ese nombre, lo enlaza en vez de
/// repetirlo. Devuelve los ids creados y los gastos enlazados, como estaban.
fn crear_pagos(c: &Connection, r: &Recurrente, hoy: Periodo) -> R<(Vec<i64>, Vec<Gasto>)> {
    let (mut creados, mut enlazados) = (Vec::new(), Vec::new());
    let desde = clave(r.desde).max(r.generado.map_or(i32::MIN, |g| clave(g) + 1));
    let hasta = clave(hoy) + 1;
    if !r.activa || desde > hasta {
        return Ok((creados, enlazados));
    }
    let ctx = Contexto::cargar(c)?;
    let estado = estado_pendiente(c, &ctx)?;
    for periodo in (desde..=hasta).map(de_clave) {
        let mes = mes_id(c, periodo.0, periodo.1)?;
        let gastos = repo::gastos_de_mes(c, mes).map_err(e)?;
        if gastos.iter().any(|g| g.recurrente_id == r.id) {
            continue;
        }
        let igual = gastos.into_iter().find(|g| {
            g.recurrente_id.is_none()
                && g.deuda_id.is_none()
                && !g.fuera_de_bloque
                && normalizar(g.concepto.trim()) == normalizar(&r.nombre)
        });
        if let Some(g) = igual {
            let mut n = g.clone();
            n.recurrente_id = r.id;
            repo::guardar_gasto(c, &n).map_err(e)?;
            enlazados.push(g);
            continue;
        }
        let g = repo::guardar_gasto(
            c,
            &Gasto {
                id: None,
                mes_id: mes,
                concepto: r.nombre.clone(),
                monto: r.monto,
                estado_id: estado,
                categoria_id: r.categoria_id,
                deuda_id: None,
                tarjeta_id: None,
                desglose: None,
                nota: String::new(),
                fuera_de_bloque: false,
                orden: i64::MAX / 2,
                origen: None,
                fecha_pago: r.fecha_pago(periodo),
                recurrente_id: r.id,
                cargos: Decimal::ZERO,
                comprobantes: vec![],
                falta_comprobante: false,
            },
        )
        .map_err(e)?;
        creados.extend(g.id);
    }
    let mut r = r.clone();
    r.generado = Some(de_clave(hasta));
    repo::guardar_recurrente(c, &r).map_err(e)?;
    Ok((creados, enlazados))
}

/// Crea los pagos que falten de todas las suscripciones activas. Devuelve los ids creados.
pub fn crear_pagos_recurrentes(c: &Connection, hoy: Periodo) -> R<Vec<i64>> {
    let tx = c.unchecked_transaction().map_err(e)?;
    let mut creados = Vec::new();
    for r in repo::listar_recurrentes(&tx).map_err(e)? {
        creados.extend(crear_pagos(&tx, &r, hoy)?.0);
    }
    tx.commit().map_err(e)?;
    Ok(creados)
}

/// Borra la suscripción y sus pagos pendientes de los meses siguientes; los demás quedan como gastos.
pub fn borrar_recurrente(c: &Connection, id: i64, hoy: Periodo) -> R<CambioRecurrente> {
    let tx = c.unchecked_transaction().map_err(e)?;
    let quitados = quitar_pagos_futuros(&tx, id, hoy)?;
    let (previa, pagos) = repo::borrar_recurrente(&tx, id).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(CambioRecurrente {
        id,
        previa: Some(previa),
        borrada: Some(pagos),
        creados: Vec::new(),
        enlazados: Vec::new(),
        cambiados: Vec::new(),
        quitados,
    })
}

pub fn deshacer_recurrente(c: &Connection, x: CambioRecurrente) -> R<()> {
    let tx = c.unchecked_transaction().map_err(e)?;
    for id in &x.creados {
        repo::borrar_gasto(&tx, *id).map_err(e)?;
    }
    match (&x.previa, &x.borrada) {
        (Some(p), Some(pagos)) => repo::restaurar_recurrente(&tx, p, pagos).map(|_| ()),
        (Some(p), None) => repo::guardar_recurrente(&tx, p).map(|_| ()),
        (None, _) => repo::borrar_recurrente(&tx, x.id).map(|_| ()),
    }
    .map_err(e)?;
    for g in &x.quitados {
        repo::restaurar_gasto(&tx, g).map_err(e)?;
    }
    for g in x.enlazados.iter().chain(&x.cambiados) {
        repo::guardar_gasto(&tx, g).map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------- Tarjetas ----------

pub struct TarjetaVista {
    pub tarjeta: Tarjeta,
    pub cupo_texto: Option<String>,
    pub saldo_texto: Option<String>,
    pub disponible: Option<Monto>,
    pub total_pagado: Monto,
    pub pagos_registrados: usize,
    /// Lo que suman los cargos; vacío si no tiene.
    pub cargos_texto: String,
    pub cargos_detalle: String,
    pub pagos: Vec<GastoVista>,
}

pub fn listar_tarjetas(c: &Connection) -> R<Vec<TarjetaVista>> {
    let ctx = Contexto::cargar(c)?;
    let gastos = repo::todos_gastos(c).map_err(e)?;
    let mut v = Vec::new();
    for t in repo::listar_tarjetas(c).map_err(e)? {
        let mut propios: Vec<Gasto> = gastos
            .iter()
            .filter(|g| g.tarjeta_id.is_some() && g.tarjeta_id == t.id)
            .cloned()
            .collect();
        propios.sort_by_key(|g| (ctx.periodo(g.mes_id), g.orden));
        let pagos: Vec<Cuota> = propios
            .iter()
            .map(|g| Cuota {
                monto: g.monto,
                pagada: ctx.pagado(g.estado_id),
                periodo: ctx.periodo(g.mes_id),
            })
            .collect();
        let s = saldo_tarjeta(&t, &pagos);
        v.push(TarjetaVista {
            cargos_texto: texto_cargos(&t.cargos),
            cargos_detalle: detalle_cargos(&t.cargos),
            cupo_texto: t.cupo.map(formatear),
            saldo_texto: t.saldo.map(formatear),
            disponible: s.disponible.map(monto),
            total_pagado: monto(s.total_pagado),
            pagos_registrados: s.pagos_registrados,
            pagos: propios.into_iter().map(|g| ctx.gasto(g)).collect(),
            tarjeta: t,
        });
    }
    Ok(v)
}

pub struct TarjetaEntrada {
    pub id: Option<i64>,
    pub nombre: String,
    pub cupo: Option<String>,
    pub saldo: Option<String>,
    pub dia_corte: Option<u8>,
    pub dia_pago: Option<u8>,
    pub cargos: Vec<CargoEntrada>,
}

/// `hoy` (`AAAA-MM-DD`) queda como fecha del saldo si cambió.
pub fn guardar_tarjeta(c: &Connection, tarjeta: TarjetaEntrada, hoy: &str) -> R<Tarjeta> {
    let tx = c.unchecked_transaction().map_err(e)?;
    let previo = tarjeta
        .id
        .map(|id| repo::tarjeta(&tx, id))
        .transpose()
        .map_err(e)?;
    let saldo = monto_opcional(&tarjeta.saldo)?;
    let t = Tarjeta {
        id: tarjeta.id,
        nombre: tarjeta.nombre,
        cupo: monto_opcional(&tarjeta.cupo)?,
        saldo,
        saldo_fecha: match &previo {
            Some(p) if p.saldo == saldo => p.saldo_fecha.clone(),
            _ => saldo.map(|_| hoy.into()),
        },
        dia_corte: tarjeta.dia_corte,
        dia_pago: tarjeta.dia_pago,
        origen: previo.and_then(|p| p.origen),
        cargos: leer_cargos(tarjeta.cargos)?,
    };
    let t = repo::guardar_tarjeta(&tx, &t).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(t)
}

pub fn borrar_tarjeta(c: &Connection, id: i64) -> R<Borrado<Tarjeta>> {
    let (registro, vinculados) = repo::borrar_tarjeta(c, id).map_err(e)?;
    Ok(Borrado {
        registro,
        vinculados,
    })
}

pub fn restaurar_tarjeta(c: &Connection, borrado: Borrado<Tarjeta>) -> R<Tarjeta> {
    repo::restaurar_tarjeta(c, &borrado.registro, &borrado.vinculados).map_err(e)
}

// ---------- Catálogos ----------

pub fn guardar_estado(c: &Connection, estado: Estado) -> R<Estado> {
    repo::guardar_estado(c, &estado).map_err(e)
}

pub fn borrar_estado(c: &Connection, id: i64, reasignar_a: Option<i64>) -> R<()> {
    repo::borrar_estado(c, id, reasignar_a).map_err(e)
}

pub fn guardar_item(c: &Connection, tipo: Catalogo, item: Item) -> R<Item> {
    repo::guardar_item(c, tipo, &item).map_err(e)
}

pub fn borrar_item(c: &Connection, tipo: Catalogo, id: i64, reasignar_a: Option<i64>) -> R<()> {
    repo::borrar_item(c, tipo, id, reasignar_a).map_err(e)
}

// ---------- Importar y exportar ----------

// ---------- Tablero ----------

pub struct Porcentaje {
    pub texto: String,
}

fn porcentaje(p: Option<Decimal>) -> Option<Porcentaje> {
    p.map(|v| Porcentaje {
        texto: format!("{} %", v.to_string().replace('.', ",")),
    })
}

pub struct MesTablero {
    pub nombre: String,
    pub corto: String,
    pub ingreso: Monto,
    pub gasto: Monto,
    pub pagado: Monto,
    pub balance: Monto,
    pub acumulado: Monto,
    pub tasa_ahorro: Option<Porcentaje>,
}

pub struct GrupoVista {
    pub nombre: String,
    pub monto: Monto,
    pub veces: usize,
    pub porcentaje: Option<Porcentaje>,
}

fn grupos(v: Vec<sueldapp_dominio::estadisticas::Grupo>, max: usize) -> Vec<GrupoVista> {
    v.into_iter()
        .take(max)
        .map(|g| GrupoVista {
            nombre: g.nombre,
            monto: monto(g.monto),
            veces: g.veces,
            porcentaje: porcentaje(g.porcentaje),
        })
        .collect()
}

pub struct MesValor {
    pub nombre: String,
    pub monto: Monto,
}

pub struct Kpis {
    pub meses: usize,
    pub ingreso: Monto,
    pub gasto: Monto,
    pub por_pagar: Monto,
    pub balance: Monto,
    pub sobrante: Monto,
    pub faltante: Monto,
    pub meses_con_sobrante: usize,
    pub meses_con_faltante: usize,
    pub promedio_ingreso: Monto,
    pub promedio_gasto: Monto,
    pub promedio_balance: Monto,
    pub tasa_ahorro: Option<Porcentaje>,
    pub mejor_mes: Option<MesValor>,
    pub peor_mes: Option<MesValor>,
    pub mes_mayor_gasto: Option<MesValor>,
}

pub struct DeudaTablero {
    pub nombre: String,
    pub pendiente: Monto,
    pub progreso: Option<Decimal>,
}

pub struct Tablero {
    pub desde: Option<String>,
    pub hasta: Option<String>,
    pub kpis: Kpis,
    pub meses: Vec<MesTablero>,
    pub por_categoria: Vec<GrupoVista>,
    pub por_destino: Vec<GrupoVista>,
    pub por_estado: Vec<GrupoVista>,
    pub por_fuente: Vec<GrupoVista>,
    pub top_conceptos: Vec<GrupoVista>,
    pub mayores_gastos: Vec<GastoVista>,
    pub deuda_pendiente: Monto,
    pub deuda_pagada: Monto,
    pub deudas: Vec<DeudaTablero>,
}

fn corto((anio, mes): Periodo) -> String {
    let n = NOMBRES_MES.get(mes as usize - 1).copied().unwrap_or("?");
    format!("{} {:02}", &n[..3], anio % 100)
}

/// Estadísticas de los meses entre `desde` y `hasta` (incluidos), como `[anio, mes]`.
pub fn tablero(c: &Connection, desde: Option<(i32, u32)>, hasta: Option<(i32, u32)>) -> R<Tablero> {
    use sueldapp_dominio::estadisticas::{acumulado, agrupar, indicadores};
    use sueldapp_dominio::texto::{etiqueta_concepto, raiz_concepto};
    let ctx = Contexto::cargar(c)?;
    let en_rango = |p: Periodo| desde.is_none_or(|d| p >= d) && hasta.is_none_or(|h| p <= h);
    let meses: Vec<Mes> = repo::listar_meses(c)
        .map_err(e)?
        .into_iter()
        .filter(|m| en_rango((m.anio, m.mes)))
        .collect();
    let ids: std::collections::HashSet<i64> = meses.iter().filter_map(|m| m.id).collect();
    let gastos: Vec<Gasto> = repo::todos_gastos(c)
        .map_err(e)?
        .into_iter()
        .filter(|g| ids.contains(&g.mes_id) && !g.fuera_de_bloque)
        .collect();
    let ingresos: Vec<Ingreso> = repo::todos_ingresos(c)
        .map_err(e)?
        .into_iter()
        .filter(|i| ids.contains(&i.mes_id))
        .collect();

    let mut por_mes = Vec::new();
    for m in &meses {
        let id = m.id.unwrap_or_default();
        let g: Vec<Gasto> = gastos.iter().filter(|x| x.mes_id == id).cloned().collect();
        let i: Vec<Ingreso> = ingresos
            .iter()
            .filter(|x| x.mes_id == id)
            .cloned()
            .collect();
        por_mes.push(((m.anio, m.mes), totales_mes(&g, &i, |x| ctx.pagado(x))));
    }
    let k = indicadores(&por_mes);
    let acum = acumulado(&por_mes.iter().map(|(_, t)| t.restante).collect::<Vec<_>>());
    let mes_valor = |x: Option<(Periodo, Decimal)>| {
        x.map(|(p, v)| MesValor {
            nombre: nombre_periodo(p),
            monto: monto(v),
        })
    };

    let nombre_o = |m: &HashMap<i64, String>, id: Option<i64>, defecto: &str| {
        id.and_then(|i| m.get(&i).cloned())
            .unwrap_or_else(|| defecto.to_string())
    };
    let por_categoria = agrupar(
        gastos.iter(),
        |g| {
            let n = nombre_o(&ctx.categorias, g.categoria_id, "Sin categoría");
            (n.clone(), n)
        },
        |g| g.monto,
    );
    let por_destino = agrupar(
        gastos.iter(),
        |g| {
            let n = if g.deuda_id.is_some() {
                "Cuotas de deudas"
            } else if g.tarjeta_id.is_some() {
                "Tarjetas de crédito"
            } else {
                "Otros gastos"
            };
            (n.into(), n.into())
        },
        |g| g.monto,
    );
    let estado_de = |id: i64| {
        ctx.estados
            .iter()
            .find(|x| x.id == Some(id))
            .map(|x| x.nombre.clone())
            .unwrap_or_default()
    };
    let por_estado = agrupar(
        gastos.iter(),
        |g| {
            let n = estado_de(g.estado_id);
            (n.clone(), n)
        },
        |g| g.monto,
    );
    let por_fuente = agrupar(
        ingresos.iter(),
        |i| {
            let n = nombre_o(&ctx.fuentes, Some(i.fuente_id), "Sin fuente");
            (n.clone(), n)
        },
        |i| i.monto,
    );
    let top_conceptos = agrupar(
        gastos.iter(),
        |g| (raiz_concepto(&g.concepto), etiqueta_concepto(&g.concepto)),
        |g| g.monto,
    );
    let mut mayores = gastos.clone();
    mayores.sort_by_key(|g| std::cmp::Reverse(g.monto));

    // Deudas: estado actual (no depende del rango).
    let todos = repo::todos_gastos(c).map_err(e)?;
    let mut deudas = Vec::new();
    let (mut pendiente, mut pagada) = (Decimal::ZERO, Decimal::ZERO);
    for d in repo::listar_deudas(c).map_err(e)? {
        let cuotas: Vec<Cuota> = todos
            .iter()
            .filter(|g| g.deuda_id.is_some() && g.deuda_id == d.id)
            .map(|g| Cuota {
                monto: g.monto - g.cargos,
                pagada: ctx.pagado(g.estado_id),
                periodo: ctx.periodo(g.mes_id),
            })
            .collect();
        let s = saldo_deuda(d.total_a_pagar(), d.ajuste, &cuotas, d.cuotas);
        pagada += s.pagado;
        if let Some(p) = s.pendiente.filter(|p| p.is_sign_positive() && !p.is_zero()) {
            pendiente += p;
            if !d.saldada {
                deudas.push(DeudaTablero {
                    nombre: d.nombre,
                    pendiente: monto(p),
                    progreso: s.progreso,
                });
            }
        }
    }
    deudas.sort_by_key(|d| std::cmp::Reverse(d.pendiente.valor));

    Ok(Tablero {
        desde: por_mes.first().map(|(p, _)| nombre_periodo(*p)),
        hasta: por_mes.last().map(|(p, _)| nombre_periodo(*p)),
        kpis: Kpis {
            meses: k.meses,
            ingreso: monto(k.ingreso),
            gasto: monto(k.gasto),
            por_pagar: monto(k.gasto - k.pagado),
            balance: monto(k.balance),
            sobrante: monto(k.sobrante),
            faltante: monto(k.faltante),
            meses_con_sobrante: k.meses_con_sobrante,
            meses_con_faltante: k.meses_con_faltante,
            promedio_ingreso: monto(k.promedio_ingreso),
            promedio_gasto: monto(k.promedio_gasto),
            promedio_balance: monto(k.promedio_balance),
            tasa_ahorro: porcentaje(k.tasa_ahorro),
            mejor_mes: mes_valor(k.mejor_mes),
            peor_mes: mes_valor(k.peor_mes),
            mes_mayor_gasto: mes_valor(k.mes_mayor_gasto),
        },
        meses: por_mes
            .iter()
            .zip(acum)
            .map(|((p, t), a)| MesTablero {
                nombre: nombre_periodo(*p),
                corto: corto(*p),
                ingreso: monto(t.ingreso),
                gasto: monto(t.total),
                pagado: monto(t.pagado),
                balance: monto(t.restante),
                acumulado: monto(a),
                tasa_ahorro: porcentaje(sueldapp_dominio::estadisticas::porcentaje(
                    t.restante, t.ingreso,
                )),
            })
            .collect(),
        por_categoria: grupos(por_categoria, 8),
        por_destino: grupos(por_destino, 3),
        por_estado: grupos(por_estado, 8),
        por_fuente: grupos(por_fuente, 8),
        top_conceptos: grupos(top_conceptos, 10),
        mayores_gastos: mayores.into_iter().take(5).map(|g| ctx.gasto(g)).collect(),
        deuda_pendiente: monto(pendiente),
        deuda_pagada: monto(pagada),
        deudas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sueldapp_almacen::abrir_memoria;
    use sueldapp_dominio::paginacion::Direccion;

    fn gasto(
        c: &Connection,
        concepto: &str,
        monto: &str,
        mes: u32,
        deuda_id: Option<i64>,
    ) -> GastoVista {
        guardar_gasto(
            c,
            GastoEntrada {
                id: None,
                anio: 2026,
                mes,
                concepto: concepto.into(),
                monto: monto.into(),
                estado_id: 2,
                categoria_id: None,
                deuda_id,
                tarjeta_id: None,
                nota: String::new(),
                fuera_de_bloque: false,
                fecha_pago: String::new(),
                comprobantes: vec![],
                falta_comprobante: false,
            },
        )
        .unwrap()
    }

    #[test]
    fn meses_y_sus_cifras() {
        let c = abrir_memoria().unwrap();
        let pagado = repo::listar_estados(&c)
            .unwrap()
            .into_iter()
            .find(|x| x.cuenta_pagado)
            .and_then(|x| x.id)
            .unwrap();
        let mut g = gasto(&c, "Pagado", "100", 9, None).gasto;
        g.estado_id = pagado;
        repo::guardar_gasto(&c, &g).unwrap();
        let mut g = gasto(&c, "Pendiente", "40", 10, None).gasto;
        g.estado_id = repo::id_estado(&c, "Pendiente").unwrap();
        repo::guardar_gasto(&c, &g).unwrap();

        let v = meses_vista(&c, "2026-11-02").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].estado.situacion, SituacionMes::PorConfirmar);
        assert_eq!(v[1].estado.situacion, SituacionMes::Pendientes(1));
        assert_eq!(v[1].por_pagar.texto, "$ 40,00");
        assert_eq!(v[1].estado.pagos_atrasados, 1);

        let estados: Vec<_> = v.into_iter().map(|m| m.estado).collect();
        let r = sueldapp_dominio::calculos::resumir_estados(&estados);
        assert_eq!(avance_meses(&r).map(|d| d.round()), Some(Decimal::from(50)));
        let cifras = cifras_meses(&r);
        assert_eq!(cifras[0].1, "1 de 2");
        assert_eq!(cifras[3].1, "1");
        assert!(cifras[3].3);
        assert_eq!(cifras[6].1, "$ 40,00");
    }

    #[test]
    fn alertas_de_pagos_cercanos() {
        let c = abrir_memoria().unwrap();
        let estado = |nombre: &str| {
            repo::listar_estados(&c)
                .unwrap()
                .into_iter()
                .find(|x| x.nombre == nombre)
                .and_then(|x| x.id)
                .unwrap()
        };
        let con = |concepto: &str, fecha: Option<&str>, est: &str, fuera: bool| {
            let mut g = gasto(&c, concepto, "100", 11, None).gasto;
            g.fecha_pago = fecha.map(String::from);
            g.estado_id = estado(est);
            g.fuera_de_bloque = fuera;
            repo::guardar_gasto(&c, &g).unwrap();
        };
        con("Vencido", Some("2026-11-22"), "Pendiente", false);
        con("Hoy", Some("2026-11-23"), "Pendiente", false);
        con("Limite", Some("2026-11-30"), "Sin estado", false);
        con("Lejos", Some("2026-12-01"), "Pendiente", false);
        con("Sin fecha", None, "Pendiente", false);
        con("Ya pagado", Some("2026-11-23"), "Pagado", false);
        con("Decidido", Some("2026-11-23"), "No", false);
        con("Aplazado", Some("2026-11-23"), "Aplazado", false);
        con("Sin contar", Some("2026-11-23"), "Pendiente", true);

        let a = alertas_pago(&c, "2026-11-23", 7, true).unwrap();
        let v: Vec<_> = a
            .iter()
            .map(|x| (x.gasto.gasto.concepto.as_str(), x.dias))
            .collect();
        assert_eq!(v, [("Vencido", -1), ("Hoy", 0), ("Limite", 7)]);
        assert_eq!(texto_alertas(&a), "1 pago vencido, 2 pagos próximos");
        assert!(alertas_pago(&c, "2026-11-01", 7, true).unwrap().is_empty());
        // Configurable: anticipación y vencidos.
        let n = |d, v| alertas_pago(&c, "2026-11-23", d, v).unwrap().len();
        assert_eq!(n(1, true), 2);
        assert_eq!(n(8, true), 4);
        assert_eq!(n(7, false), 2);
        assert_eq!(n(1, false), 1);
        assert_eq!(texto_alertas(&[]), "");
        assert_eq!(texto_alerta(2), "Vence en 2 días");
        assert_eq!(texto_alerta(1), "Vence mañana");
        assert_eq!(texto_alerta(0), "Vence hoy");
        assert_eq!(texto_alerta(-1), "Venció ayer");
        assert_eq!(texto_alerta(-3), "Venció hace 3 días");
    }

    #[test]
    fn un_mes_solo_queda_hecho_con_todo_pagado() {
        let c = abrir_memoria().unwrap();
        let estado = |nombre: &str| {
            repo::listar_estados(&c)
                .unwrap()
                .into_iter()
                .find(|x| x.nombre == nombre)
                .and_then(|x| x.id)
                .unwrap()
        };
        let mut g = gasto(&c, "Cuota", "100", 10, None).gasto;
        g.estado_id = estado("Pendiente");
        repo::guardar_gasto(&c, &g).unwrap();
        let id = g.mes_id;

        // Con un pago pendiente no se puede marcar y no pide confirmación.
        let err = marcar_mes(&c, id, true).unwrap_err();
        assert!(err.contains("falta 1 pago"), "{err}");
        assert!(sincronizar_meses(&c).unwrap().por_confirmar.is_empty());

        // Pagado: queda por confirmar, sin marcarse solo.
        g.estado_id = estado("Pagado");
        repo::guardar_gasto(&c, &g).unwrap();
        let s = sincronizar_meses(&c).unwrap();
        assert_eq!(s.por_confirmar.len(), 1);
        assert!(s.completos.contains(&id));
        assert!(!repo::mes(&c, id).unwrap().cerrado);

        // Confirmado, sigue completo y ya no hay nada por confirmar.
        marcar_mes(&c, id, true).unwrap();
        let s = sincronizar_meses(&c).unwrap();
        assert!(s.por_confirmar.is_empty());
        assert!(s.completos.contains(&id));
        assert_eq!(
            resumen_mes(&c, 2026, 10).unwrap().situacion,
            SituacionMes::Hecho
        );

        // Un pago pendiente nuevo lo reabre, una sola vez.
        gasto(&c, "Otra", "5", 10, None);
        let mut otro = repo::gastos_de_mes(&c, id).unwrap().pop().unwrap();
        otro.estado_id = estado("Pendiente");
        repo::guardar_gasto(&c, &otro).unwrap();
        let s = sincronizar_meses(&c).unwrap();
        assert_eq!(s.reabiertos.len(), 1);
        assert!(!s.completos.contains(&id));
        assert!(!repo::mes(&c, id).unwrap().cerrado);
        assert!(sincronizar_meses(&c).unwrap().reabiertos.is_empty());

        // "No" y "Aplazado" no bloquean; el año muestra la misma situación.
        otro.estado_id = estado("Aplazado");
        repo::guardar_gasto(&c, &otro).unwrap();
        marcar_mes(&c, id, true).unwrap();
        let anio = resumen_anio(&c, 2026).unwrap();
        assert_eq!(anio.meses[9].situacion, SituacionMes::Hecho);
        assert_eq!(anio.meses[0].situacion, SituacionMes::SinGastos);
    }

    #[test]
    fn gastos_resumen_y_deshacer() {
        let c = abrir_memoria().unwrap();
        let g = gasto(&c, "Arriendo", "950.000", 10, None);
        assert_eq!(g.monto_texto, "$ 950.000,00");
        guardar_ingreso(
            &c,
            IngresoEntrada {
                id: None,
                anio: 2026,
                mes: 10,
                fuente_id: 1,
                monto: "3.200.000".into(),
                nota: String::new(),
            },
        )
        .unwrap();
        let r = resumen_mes(&c, 2026, 10).unwrap();
        assert_eq!(r.totales.restante.texto, "$ 2.250.000,00");
        assert_eq!(r.proximos.len(), 1);
        // Monto inválido: error en lenguaje sencillo, nada se guarda.
        let mal = guardar_gasto(
            &c,
            GastoEntrada {
                id: None,
                anio: 2026,
                mes: 10,
                concepto: "X".into(),
                monto: "abc".into(),
                estado_id: 2,
                categoria_id: None,
                deuda_id: None,
                tarjeta_id: None,
                nota: String::new(),
                fuera_de_bloque: false,
                fecha_pago: String::new(),
                comprobantes: vec![],
                falta_comprobante: false,
            },
        );
        assert!(mal.is_err());
        let borrado = borrar_gasto(&c, g.gasto.id.unwrap()).unwrap();
        assert!(resumen_mes(&c, 2026, 10).unwrap().proximos.is_empty());
        restaurar_gasto(&c, borrado).unwrap();
        assert_eq!(resumen_mes(&c, 2026, 10).unwrap().proximos.len(), 1);
    }

    #[test]
    fn paginacion_por_cursor_del_mas_reciente() {
        let c = abrir_memoria().unwrap();
        for mes in 1..=12 {
            gasto(&c, &format!("G{mes}"), "1000", mes, None);
        }
        let p1 = buscar_gastos(
            &c,
            Filtro {
                limite: Some(5),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p1.cantidad, 12);
        assert_eq!(p1.gastos[0].gasto.concepto, "G12");
        let p2 = buscar_gastos(
            &c,
            Filtro {
                limite: Some(5),
                cursor: p1.cursor_siguiente.clone(),
                direccion: Some(Direccion::Siguiente),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((p2.desde, p2.hasta), (6, 10));
        let vuelta = buscar_gastos(
            &c,
            Filtro {
                limite: Some(5),
                cursor: p2.cursor_anterior.clone(),
                direccion: Some(Direccion::Anterior),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(vuelta.gastos[0].gasto.concepto, "G12");
    }

    #[test]
    fn crea_las_cuotas_que_faltan_con_interes() {
        let c = abrir_memoria().unwrap();
        let entrada = |id, crear| DeudaEntrada {
            id,
            nombre: "Reloj".into(),
            total: Some("1.000.000".into()),
            ajuste: None,
            saldada: false,
            notas: String::new(),
            cuotas: "12".into(),
            primera_mes: 11,
            primera_anio: "2026".into(),
            interes: "2".into(),
            interes_anual: false,
            crear_cuotas: crear,
            cargos: vec![],
        };
        let guardar = |x| {
            let (d, cambio) = guardar_deuda(&c, x, (2026, 11)).unwrap();
            (d, cambio.creadas)
        };
        let (d, creadas) = guardar(entrada(None, false));
        assert!(creadas.is_empty());
        // La primera cuota ya la registró la persona, con otro monto: se respeta.
        let mut primera = gasto(&c, "Reloj - Cuota 1", "100.000", 11, d.id).gasto;
        primera.categoria_id = repo::listar_items(&c, Catalogo::Categorias)
            .unwrap()
            .first()
            .and_then(|x| x.id);
        repo::guardar_gasto(&c, &primera).unwrap();

        let (d, creadas) = guardar(entrada(d.id, true));
        assert_eq!(creadas.len(), 11);
        let cuotas: Vec<Gasto> = repo::todos_gastos(&c)
            .unwrap()
            .into_iter()
            .filter(|g| g.deuda_id == d.id)
            .collect();
        assert_eq!(cuotas.len(), 12);
        let segunda = cuotas
            .iter()
            .find(|g| g.concepto == "Reloj - Cuota 2")
            .unwrap();
        assert_eq!(segunda.monto, Decimal::new(9_455_960, 2));
        assert_eq!(segunda.categoria_id, primera.categoria_id);
        let ultima = cuotas
            .iter()
            .find(|g| g.concepto == "Reloj - Cuota 12")
            .unwrap();
        assert_eq!(repo::mes(&c, ultima.mes_id).unwrap().mes, 10);
        // Volver a guardar no duplica nada.
        assert!(guardar(entrada(d.id, true)).1.is_empty());
        // Lo que se paga al final incluye los intereses.
        let v = listar_deudas(&c).unwrap();
        let t = v[0].total_texto.clone().unwrap();
        assert!(t.starts_with("$ 1.134."), "{t}");
        assert!(v[0].plan_texto.clone().unwrap().contains("Intereses"));
        assert_eq!(
            vista_previa_plan("1.000.000", "12", "26,82", true, Decimal::ZERO)
                .split(" · ")
                .next()
                .unwrap(),
            "Cuota de $ 94.557,97"
        );
        // El interés admite más de dos decimales y coma o punto.
        assert_eq!(leer_porcentaje(" 1,875 ").unwrap(), Decimal::new(1875, 3));
        assert!(leer_porcentaje("dos").is_err());
        assert_eq!(vista_previa_plan("", "12", "2", false, Decimal::ZERO), "");
    }

    #[test]
    fn deudas_y_tablero() {
        let c = abrir_memoria().unwrap();
        let d = guardar_deuda(
            &c,
            DeudaEntrada {
                id: None,
                nombre: "Portátil".into(),
                total: Some("1.000.000".into()),
                ajuste: None,
                saldada: false,
                notas: String::new(),
                cuotas: "12".into(),
                primera_mes: 0,
                primera_anio: String::new(),
                interes: String::new(),
                interes_anual: false,
                crear_cuotas: false,
                cargos: vec![],
            },
            (2026, 9),
        )
        .unwrap()
        .0;
        let g = gasto(&c, "Portátil – Cuota 1", "250.000", 9, d.id);
        let mut pagada = sueldapp_almacen::repo::gasto(&c, g.gasto.id.unwrap()).unwrap();
        pagada.estado_id = 1;
        sueldapp_almacen::repo::guardar_gasto(&c, &pagada).unwrap();
        let v = listar_deudas(&c).unwrap();
        assert_eq!(v[0].pagado.texto, "$ 250.000,00");
        assert_eq!(v[0].pendiente.as_ref().unwrap().texto, "$ 750.000,00");
        let t = tablero(&c, Some((2026, 1)), Some((2026, 12))).unwrap();
        assert_eq!(t.meses.len(), 1);
        assert_eq!(t.kpis.gasto.texto, "$ 250.000,00");
        assert_eq!(t.deuda_pendiente.texto, "$ 750.000,00");
    }

    fn entrada(id: Option<i64>, monto: &str) -> RecurrenteEntrada {
        RecurrenteEntrada {
            id,
            nombre: "Música en línea".into(),
            factura: false,
            monto: monto.into(),
            dia_pago: "31".into(),
            categoria_id: None,
            desde_mes: 11,
            desde_anio: "2026".into(),
            activa: true,
            notas: String::new(),
        }
    }

    /// Todo lo que una suscripción puede cambiar, para comprobar que deshacer lo deja igual.
    fn foto(c: &Connection) -> (Vec<Recurrente>, Vec<Gasto>) {
        let mut g = repo::todos_gastos(c).unwrap();
        g.sort_by_key(|g| g.id);
        (repo::listar_recurrentes(c).unwrap(), g)
    }

    #[test]
    fn una_suscripcion_crea_el_pago_de_cada_mes() {
        let c = abrir_memoria().unwrap();
        // Ya anotado a mano (sin tildes ni mayúsculas iguales): se enlaza, no se repite.
        let a_mano = gasto(&c, "musica en linea", "15.000", 11, None).gasto;
        let antes = foto(&c);
        let x = guardar_recurrente(&c, entrada(None, "16.900"), (2026, 12)).unwrap();
        assert_eq!((x.creados.len(), x.enlazados.len()), (2, 1));
        let pago = |id: i64| repo::gasto(&c, id).unwrap();
        assert_eq!(pago(a_mano.id.unwrap()).recurrente_id, Some(x.id));
        assert_eq!(pago(a_mano.id.unwrap()).monto, Decimal::from(15_000));
        let enero = pago(x.creados[1]);
        assert_eq!(enero.fecha_pago.as_deref(), Some("2027-01-31"));
        assert_eq!(repo::mes(&c, enero.mes_id).unwrap().anio, 2027);
        assert_eq!(enero.monto, Decimal::from(16_900));

        // El mismo mes no repite nada; un pago borrado no vuelve; cada mes nuevo crea uno.
        borrar_gasto(&c, x.creados[1]).unwrap();
        assert!(crear_pagos_recurrentes(&c, (2026, 12)).unwrap().is_empty());
        let febrero = crear_pagos_recurrentes(&c, (2027, 1)).unwrap();
        assert_eq!(febrero.len(), 1);
        assert_eq!(pago(febrero[0]).fecha_pago.as_deref(), Some("2027-02-28"));
        // Varios meses sin abrir la app: se ponen al día.
        assert_eq!(crear_pagos_recurrentes(&c, (2027, 4)).unwrap().len(), 3);

        // Deshacer la creación deja todo como estaba.
        let c = abrir_memoria().unwrap();
        gasto(&c, "musica en linea", "15.000", 11, None);
        let x = guardar_recurrente(&c, entrada(None, "16.900"), (2026, 12)).unwrap();
        deshacer_recurrente(&c, x).unwrap();
        assert_eq!(foto(&c), antes);
    }

    #[test]
    fn editar_una_suscripcion_respeta_lo_pagado_y_lo_cambiado_a_mano() {
        let c = abrir_memoria().unwrap();
        let x = guardar_recurrente(&c, entrada(None, "16.900"), (2026, 12)).unwrap();
        let (id, pagos) = (x.id, x.creados);
        let pago = |i: usize| repo::gasto(&c, pagos[i]).unwrap();
        let mut diciembre = pago(1);
        diciembre.monto = Decimal::from(20_000);
        repo::guardar_gasto(&c, &diciembre).unwrap();

        let antes = foto(&c);
        let mut nueva = entrada(Some(id), "18.900");
        nueva.dia_pago = "5".into();
        let x = guardar_recurrente(&c, nueva, (2026, 12)).unwrap();
        // Noviembre ya pasó: no cambia. Diciembre conserva su monto, pero toma la fecha nueva.
        assert_eq!(pago(0).monto, Decimal::from(16_900));
        assert_eq!(pago(1).monto, Decimal::from(20_000));
        assert_eq!(pago(1).fecha_pago.as_deref(), Some("2026-12-05"));
        assert_eq!(pago(2).monto, Decimal::from(18_900));
        assert!(x.creados.is_empty());
        deshacer_recurrente(&c, x).unwrap();
        assert_eq!(foto(&c), antes);

        // Editar un pago desde su formulario no lo desenlaza.
        let g = pago(1);
        guardar_gasto(
            &c,
            GastoEntrada {
                id: g.id,
                anio: 2026,
                mes: 12,
                concepto: g.concepto,
                monto: "21.000".into(),
                estado_id: g.estado_id,
                categoria_id: None,
                deuda_id: None,
                tarjeta_id: None,
                nota: String::new(),
                fuera_de_bloque: false,
                fecha_pago: String::new(),
                comprobantes: vec![],
                falta_comprobante: false,
            },
        )
        .unwrap();
        assert_eq!(pago(1).recurrente_id, Some(id));
    }

    #[test]
    fn pausar_reanudar_y_borrar_una_suscripcion() {
        let c = abrir_memoria().unwrap();
        let id = guardar_recurrente(&c, entrada(None, "16.900"), (2026, 12))
            .unwrap()
            .id;
        let antes = foto(&c);
        let pausa = || RecurrenteEntrada {
            activa: false,
            ..entrada(Some(id), "16.900")
        };
        // En pausa se quita el pago de enero y no se crean más.
        let x = guardar_recurrente(&c, pausa(), (2026, 12)).unwrap();
        assert_eq!(x.quitados.len(), 1);
        assert!(crear_pagos_recurrentes(&c, (2027, 3)).unwrap().is_empty());
        deshacer_recurrente(&c, x).unwrap();
        assert_eq!(foto(&c), antes);

        // Al reanudar en marzo no se cobran enero ni febrero.
        guardar_recurrente(&c, pausa(), (2026, 12)).unwrap();
        let x = guardar_recurrente(&c, entrada(Some(id), "16.900"), (2027, 3)).unwrap();
        let ctx = Contexto::cargar(&c).unwrap();
        let meses: Vec<Periodo> = x
            .creados
            .iter()
            .map(|id| ctx.periodo(repo::gasto(&c, *id).unwrap().mes_id))
            .collect();
        assert_eq!(meses, [(2027, 3), (2027, 4)]);

        // Pausar y reanudar el mismo mes recupera el pago siguiente.
        guardar_recurrente(&c, pausa(), (2027, 3)).unwrap();
        let x = guardar_recurrente(&c, entrada(Some(id), "16.900"), (2027, 3)).unwrap();
        assert_eq!(x.creados.len(), 1);

        // Las cifras solo cuentan las activas.
        let v = listar_recurrentes(&c).unwrap();
        assert_eq!(v[0].por_pagar.as_deref(), Some("30/11/2026"));
        let cifras = cifras_recurrentes(&v);
        assert_eq!(cifras[0].1, "$ 16.900,00");
        assert_eq!(cifras[1].1, "$ 202.800,00");
        assert_eq!(cifras[2].2, "1 activa");
        assert_eq!(cifras[3].1, "$ 0,00");

        // Borrar conserva los pagos hasta este mes; deshacer devuelve todo.
        let antes = foto(&c);
        let x = borrar_recurrente(&c, id, (2027, 3)).unwrap();
        assert_eq!(x.quitados.len(), 1);
        assert_eq!(repo::todos_gastos(&c).unwrap().len(), 3);
        deshacer_recurrente(&c, x).unwrap();
        assert_eq!(foto(&c), antes);
    }

    #[test]
    fn suscripcion_con_datos_invalidos_no_guarda_nada() {
        let c = abrir_memoria().unwrap();
        for mala in [
            RecurrenteEntrada {
                nombre: " ".into(),
                ..entrada(None, "1")
            },
            entrada(None, "abc"),
            RecurrenteEntrada {
                dia_pago: "32".into(),
                ..entrada(None, "1")
            },
            RecurrenteEntrada {
                desde_anio: "26".into(),
                ..entrada(None, "1")
            },
        ] {
            assert!(guardar_recurrente(&c, mala, (2026, 12)).is_err());
        }
        assert!(foto(&c).0.is_empty() && foto(&c).1.is_empty());
    }

    #[test]
    fn cargos_en_las_cuotas_sin_bajar_la_deuda() {
        let c = abrir_memoria().unwrap();
        let seguro = |nombre: &str, monto: &str, cada| CargoEntrada {
            tipo: TipoCargo::Seguro,
            nombre: nombre.into(),
            monto: monto.into(),
            cada,
        };
        let entrada = |id, crear, cargos| DeudaEntrada {
            id,
            nombre: "Préstamo".into(),
            total: Some("1.200.000".into()),
            ajuste: None,
            saldada: false,
            notas: String::new(),
            cuotas: "4".into(),
            primera_mes: 11,
            primera_anio: "2026".into(),
            interes: String::new(),
            interes_anual: false,
            crear_cuotas: crear,
            cargos,
        };
        let cuotas = || -> Vec<(String, String)> {
            repo::todos_gastos(&c)
                .unwrap()
                .iter()
                .map(|g| (formatear(g.monto), formatear(g.cargos)))
                .collect()
        };
        let par = |a: &str, b: &str| (format!("$ {a},00"), format!("$ {b},00"));
        // Solo los de cada mes entran en la cuota; las filas vacías no cuentan.
        let hoy = (2026, 12);
        let filas = vec![
            seguro("Vida", "8.000", 1),
            seguro("Incendio", "60.000", 12),
            seguro(" ", "", 1),
        ];
        let (d, x) = guardar_deuda(&c, entrada(None, true, filas), hoy).unwrap();
        let id = d.id;
        assert_eq!((d.cargos.len(), x.creadas.len()), (2, 4));
        assert_eq!(cuotas(), vec![par("308.000", "8.000"); 4]);

        // Pagar una cuota baja la deuda en lo que no son cargos.
        let mut g = repo::gasto(&c, x.creadas[1]).unwrap();
        g.estado_id = 1;
        repo::guardar_gasto(&c, &g).unwrap();
        let v = listar_deudas(&c).unwrap().remove(0);
        assert_eq!(v.pagado.texto, "$ 300.000,00");
        assert_eq!(v.pendiente.unwrap().texto, "$ 900.000,00");
        assert_eq!(
            v.cargos_texto,
            "$ 8.000,00 cada mes · $ 156.000,00 al año · Ya pagaste $ 8.000,00"
        );
        let t = tablero(&c, None, None).unwrap();
        assert_eq!(t.deuda_pendiente.texto, "$ 900.000,00");

        // Una cuota con otro monto la escribió la persona: se respeta, y conserva sus cargos.
        let entrada_gasto = |g: &Gasto, monto: &str, deuda_id| GastoEntrada {
            id: g.id,
            anio: 2027,
            mes: 2,
            concepto: g.concepto.clone(),
            monto: monto.into(),
            estado_id: g.estado_id,
            categoria_id: None,
            deuda_id,
            tarjeta_id: None,
            nota: String::new(),
            fuera_de_bloque: false,
            fecha_pago: String::new(),
            comprobantes: vec![],
            falta_comprobante: false,
        };
        let g = repo::gasto(&c, x.creadas[3]).unwrap();
        guardar_gasto(&c, entrada_gasto(&g, "310.000", id)).unwrap();

        // Cambiar el seguro: noviembre ya pasó, diciembre está pagada y febrero se escribió a mano.
        let antes = (
            repo::listar_deudas(&c).unwrap(),
            repo::todos_gastos(&c).unwrap(),
        );
        let filas = vec![seguro("Vida", "10.000", 1)];
        let (_, x) = guardar_deuda(&c, entrada(id, true, filas), hoy).unwrap();
        assert_eq!((x.creadas.len(), x.actualizadas.len()), (0, 1));
        assert_eq!(
            cuotas(),
            [
                par("308.000", "8.000"),
                par("308.000", "8.000"),
                par("310.000", "10.000"),
                par("310.000", "8.000"),
            ]
        );
        deshacer_deuda(&c, x).unwrap();
        let despues = (
            repo::listar_deudas(&c).unwrap(),
            repo::todos_gastos(&c).unwrap(),
        );
        assert_eq!(antes, despues);

        // Sin deuda, el gasto deja de tener cargos.
        let g = guardar_gasto(&c, entrada_gasto(&g, "310.000", None)).unwrap();
        assert!(g.gasto.cargos.is_zero());

        // Falta el monto o el nombre: error claro y nada se guarda.
        let mal = |f| {
            guardar_deuda(&c, entrada(id, false, vec![f]), hoy)
                .err()
                .unwrap()
        };
        assert_eq!(mal(seguro("Vida", "", 1)), "Escribe el monto de «Vida».");
        assert_eq!(mal(seguro("", "5.000", 1)), "Escribe el nombre del seguro.");
        assert_eq!(repo::listar_deudas(&c).unwrap(), antes.0);
        assert_eq!(
            vista_previa_plan("1.200.000", "4", "", false, Decimal::from(8000)),
            "Cuota de $ 308.000,00, con $ 8.000,00 de cargos · Sin intereses · Cargos aparte $ 32.000,00"
        );
    }

    #[test]
    fn cargos_de_una_tarjeta() {
        let c = abrir_memoria().unwrap();
        let fila = |tipo, nombre: &str, monto: &str, cada| CargoEntrada {
            tipo,
            nombre: nombre.into(),
            monto: monto.into(),
            cada,
        };
        let guardar = |cargos| {
            guardar_tarjeta(
                &c,
                TarjetaEntrada {
                    id: None,
                    nombre: "Tarjeta Azul".into(),
                    cupo: None,
                    saldo: None,
                    dia_corte: None,
                    dia_pago: None,
                    cargos,
                },
                "2026-12-01",
            )
            .unwrap();
            listar_tarjetas(&c).unwrap().pop().unwrap()
        };
        let v = guardar(vec![
            fila(TipoCargo::Manejo, "Cuota de manejo", "25.000", 3),
            fila(TipoCargo::Comision, "Avance", "6.900", 0),
            fila(TipoCargo::Seguro, "Seguro de vida", "8.000", 1),
        ]);
        assert_eq!(v.cargos_texto, "$ 8.000,00 cada mes · $ 196.000,00 al año");
        assert_eq!(
            v.cargos_detalle,
            "Cuota de manejo: $ 25.000,00 cada 3 meses · Comisión Avance: $ 6.900,00 por uso o una vez \
             · Seguro de vida: $ 8.000,00 cada mes"
        );
        // Una cuota de manejo de 0 es no tenerla.
        let v = guardar(vec![fila(TipoCargo::Manejo, "Cuota de manejo", "0", 1)]);
        assert_eq!((v.tarjeta.cargos.len(), v.cargos_texto.as_str()), (0, ""));
    }

    #[test]
    fn comprobante_al_guardar_como_pagado() {
        use sueldapp_dominio::comprobantes::{Ambito, TipoArchivo};
        let c = sueldapp_almacen::abrir_memoria().unwrap();
        let [pagado, pendiente] = ["Pagado", "Pendiente"].map(|n| repo::id_estado(&c, n).unwrap());
        let entrada = |id, estado_id, comprobantes, falta_comprobante| GastoEntrada {
            id,
            anio: 2026,
            mes: 11,
            concepto: "Arriendo".into(),
            monto: "900.000".into(),
            estado_id,
            categoria_id: None,
            deuda_id: None,
            tarjeta_id: None,
            nota: String::new(),
            fuera_de_bloque: false,
            fecha_pago: String::new(),
            comprobantes,
            falta_comprobante,
        };
        let recibo = Comprobante {
            huella: "0a".repeat(32),
            nombre: "Recibo.pdf".into(),
            tipo: TipoArchivo::Pdf,
            tamano: 10,
        };
        let regla = |x| regla_al_guardar(&c, &x).unwrap();
        assert_eq!(regla(entrada(None, pagado, vec![], false)), Regla::NoPedir);
        repo::poner_regla(&c, Ambito::General, Some(Regla::Obligatorio)).unwrap();
        assert_eq!(
            regla(entrada(None, pendiente, vec![], false)),
            Regla::NoPedir
        );
        assert_eq!(
            regla(entrada(None, pagado, vec![recibo.clone()], false)),
            Regla::NoPedir
        );
        assert_eq!(
            regla(entrada(None, pagado, vec![], false)),
            Regla::Obligatorio
        );

        // Se paga sin él: queda señalado, y no se vuelve a preguntar al editarlo.
        let g = guardar_gasto(&c, entrada(None, pagado, vec![], true))
            .unwrap()
            .gasto;
        assert!(g.falta_comprobante);
        assert_eq!(regla(entrada(g.id, pagado, vec![], false)), Regla::NoPedir);
        let g = guardar_gasto(&c, entrada(g.id, pagado, vec![], false))
            .unwrap()
            .gasto;
        assert!(g.falta_comprobante);
        // Al adjuntarlo, ya no falta.
        let g = guardar_gasto(&c, entrada(g.id, pagado, vec![recibo.clone()], false))
            .unwrap()
            .gasto;
        assert_eq!((g.falta_comprobante, g.comprobantes), (false, vec![recibo]));
        // Si deja de estar pagado, tampoco.
        let g = guardar_gasto(&c, entrada(g.id, pagado, vec![], true))
            .unwrap()
            .gasto;
        let g = guardar_gasto(&c, entrada(g.id, pendiente, vec![], false))
            .unwrap()
            .gasto;
        assert!(!g.falta_comprobante);
    }

    #[test]
    fn solo_falta_comprobante_si_esta_pagado() {
        let c = sueldapp_almacen::abrir_memoria().unwrap();
        let [pagado, pendiente] = ["Pagado", "Pendiente"].map(|n| repo::id_estado(&c, n).unwrap());
        let mes_id = mes_id(&c, 2026, 11).unwrap();
        let de_la_hoja = |concepto: &str, estado_id| Gasto {
            id: None,
            mes_id,
            concepto: concepto.into(),
            monto: Decimal::from(900_000),
            estado_id,
            categoria_id: None,
            deuda_id: None,
            tarjeta_id: None,
            desglose: None,
            nota: String::new(),
            fuera_de_bloque: false,
            orden: 0,
            origen: Some(format!("Hoja!{concepto}")),
            fecha_pago: None,
            recurrente_id: None,
            cargos: Decimal::ZERO,
            comprobantes: vec![],
            falta_comprobante: true,
        };
        // Cuántos salen en el filtro y cuántos llevan la etiqueta.
        let faltan = || {
            let ver = |con_comprobante| {
                let f = Filtro {
                    con_comprobante,
                    ..Default::default()
                };
                buscar_gastos(&c, f).unwrap().gastos
            };
            let con_etiqueta = |g: &GastoVista| {
                slint::Model::iter(&crate::comun::fila(g).etiquetas)
                    .any(|x| x == "Falta comprobante")
            };
            let todos = ver(None);
            (
                ver(Some(false)).len(),
                todos.iter().filter(|g| con_etiqueta(g)).count(),
            )
        };
        repo::guardar_gasto(&c, &de_la_hoja("Arriendo", pagado)).unwrap();
        let agua = repo::guardar_gasto(&c, &de_la_hoja("Agua", pagado)).unwrap();
        assert_eq!(faltan(), (2, 2));

        // Reimportar la hoja con el pago otra vez pendiente.
        repo::guardar_gasto(&c, &de_la_hoja("Agua", pendiente)).unwrap();
        assert_eq!(faltan(), (1, 1));
        // Volver a pagarlo desde el formulario, sin regla que lo pida, no revive la marca.
        let entrada = GastoEntrada {
            id: agua.id,
            anio: 2026,
            mes: 11,
            concepto: "Agua".into(),
            monto: "900.000".into(),
            estado_id: pagado,
            categoria_id: None,
            deuda_id: None,
            tarjeta_id: None,
            nota: String::new(),
            fuera_de_bloque: false,
            fecha_pago: String::new(),
            comprobantes: vec![],
            falta_comprobante: false,
        };
        guardar_gasto(&c, entrada).unwrap();
        assert_eq!(faltan(), (1, 1));
        // Borrar el estado y pasar sus gastos a uno pendiente.
        repo::borrar_estado(&c, pagado, Some(pendiente)).unwrap();
        assert_eq!(faltan(), (0, 0));
    }

    #[test]
    fn los_pagos_bajan_el_saldo_de_la_tarjeta() {
        let c = abrir_memoria().unwrap();
        let [pagado, pendiente] = ["Pagado", "Pendiente"].map(|n| repo::id_estado(&c, n).unwrap());
        let tarjeta = |id, nombre: &str, saldo: Option<&str>, hoy: &str| {
            let datos = TarjetaEntrada {
                id,
                nombre: nombre.into(),
                cupo: Some("1.000.000".into()),
                saldo: saldo.map(Into::into),
                dia_corte: None,
                dia_pago: None,
                cargos: vec![],
            };
            guardar_tarjeta(&c, datos, hoy).unwrap().id
        };
        let id = tarjeta(None, "Tarjeta Azul", None, "2026-11-01");
        let pago = |gasto: Option<i64>, estado_id, monto: &str| {
            let datos = GastoEntrada {
                id: gasto,
                anio: 2026,
                mes: 12,
                concepto: "Pago de la tarjeta".into(),
                monto: monto.into(),
                estado_id,
                categoria_id: None,
                deuda_id: None,
                tarjeta_id: id,
                nota: String::new(),
                fuera_de_bloque: false,
                fecha_pago: String::new(),
                comprobantes: vec![],
                falta_comprobante: false,
            };
            guardar_gasto(&c, datos).unwrap().gasto.id
        };
        let ver = || {
            let v = listar_tarjetas(&c).unwrap().remove(0);
            (
                v.saldo_texto.unwrap_or_default(),
                v.disponible.map(|d| d.texto).unwrap_or_default(),
                v.tarjeta.saldo_fecha.unwrap_or_default(),
            )
        };
        let es = |saldo: &str, disponible: &str, fecha: &str| {
            assert_eq!(ver(), (saldo.into(), disponible.into(), fecha.into()));
        };
        // Lo pagado antes de anotar el saldo ya está contado, y sin saldo no se inventa uno.
        pago(None, pagado, "100.000");
        es("", "", "");
        tarjeta(id, "Tarjeta Azul", Some("800.000"), "2026-12-01");
        es("$ 800.000,00", "$ 200.000,00", "2026-12-01");

        // Pendiente no baja; pagar, corregir el monto y desmarcar sí se reflejan.
        let p = pago(None, pendiente, "250.000,50");
        es("$ 800.000,00", "$ 200.000,00", "2026-12-01");
        pago(p, pagado, "250.000,50");
        es("$ 549.999,50", "$ 450.000,50", "2026-12-01");
        pago(p, pagado, "300.000");
        es("$ 500.000,00", "$ 500.000,00", "2026-12-01");
        pago(p, pendiente, "300.000");
        es("$ 800.000,00", "$ 200.000,00", "2026-12-01");
        pago(p, pagado, "300.000");

        // Borrar el pago lo devuelve y deshacer lo vuelve a restar.
        let borrado = borrar_gasto(&c, p.unwrap()).unwrap();
        es("$ 800.000,00", "$ 200.000,00", "2026-12-01");
        restaurar_gasto(&c, borrado).unwrap();
        es("$ 500.000,00", "$ 500.000,00", "2026-12-01");

        // Cambiar otro dato, o borrar la tarjeta y deshacer, no resta los pagos dos veces.
        tarjeta(id, "Tarjeta Verde", Some("500.000"), "2026-12-05");
        es("$ 500.000,00", "$ 500.000,00", "2026-12-01");
        let b = borrar_tarjeta(&c, id.unwrap()).unwrap();
        restaurar_tarjeta(&c, b).unwrap();
        es("$ 500.000,00", "$ 500.000,00", "2026-12-01");

        // Anotar otro saldo manda, con su fecha. Pagar de más deja saldo a favor.
        tarjeta(id, "Tarjeta Verde", Some("610.000"), "2026-12-08");
        es("$ 610.000,00", "$ 390.000,00", "2026-12-08");
        pago(None, pagado, "700.000");
        assert_eq!(
            repo::tarjeta(&c, id.unwrap()).unwrap().saldo,
            Some(Decimal::from(-90_000))
        );
    }
}
