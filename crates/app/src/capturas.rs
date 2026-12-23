//! Capturas de todas las pantallas en los 4 modos (claro/oscuro × vidrio/sólido), para revisar
//! el diseño y la documentación: `SUELDAPP_CAPTURAS=<carpeta>`. Usa `Window::take_snapshot`,
//! así que no depende de herramientas del sistema. Al terminar cierra la app.

use crate::acciones::{abrir_gasto, navegar, Est};
use crate::{App, Comp, Form, Tema, Ventana};
use slint::{ComponentHandle, Model, Timer};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use sueldapp_almacen::repo;
use sueldapp_dominio::Gasto;

enum Paso {
    Prueba,
    Modo(i32, bool, &'static str),
    Vista(i32, &'static str),
    /// Tablero completo, con la ventana alta para que entren todos los gráficos.
    TableroAlto,
    /// Tooltip de una barra con el puntero encima (sin pulsar).
    Tooltip,
    /// Las tres clases de notificación a la vez.
    Notificaciones,
    DeudaAbierta,
    ResumenAnio,
    Dialogo,
    Alertas,
    TableroEditable,
    TableroEditor,
    /// Pagar lo último de un mes: pregunta, botón de Resumen y reapertura.
    /// Pantalla con la ventana de un tamaño dado.
    Tamano(f32, f32, i32, String),
    /// Formularios en la ventana más pequeña.
    DialogoMovil,
    DialogoDeuda,
    DialogoRecurrente,
    /// Tarjeta con cargos: ventana alta y la más pequeña.
    DialogoCargos(f32, f32, &'static str),
    PruebaCasillas,
    /// Pasos de comprobantes: la carga termina en otro hilo, por eso son varios.
    Comprobantes(fn(&Ventana, &Est) -> Result<(), String>, &'static str),
    AlertasMovil,
    PruebaMenu,
    Arrastre,
    Soltar,
    MesPregunta,
    MesPorConfirmar,
    MesHecho,
    MesReabierto,
    Cerrar,
}

fn guardar(ui: &Ventana, ruta: &PathBuf) -> Result<(), String> {
    let img = ui.window().take_snapshot().map_err(|e| e.to_string())?;
    let f = std::fs::File::create(ruta).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width(), img.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut w| w.write_image_data(img.as_bytes()))
        .map_err(|e| e.to_string())
}

pub fn iniciar(ui: &Ventana, est: &Est, carpeta: PathBuf) {
    let _ = std::fs::create_dir_all(&carpeta);
    let vistas = [
        (0, "tablero"),
        (1, "resumen"),
        (8, "meses"),
        (2, "movimientos"),
        (3, "deudas"),
        (9, "suscripciones"),
        (4, "tarjetas"),
        (5, "catalogos"),
        (6, "datos"),
        (7, "ajustes"),
    ];
    let mut pasos = Vec::new();
    for (modo, solido, nombre) in [
        (1, false, "claro"),
        (2, false, "oscuro"),
        (1, true, "claro-solido"),
        (2, true, "oscuro-solido"),
    ] {
        pasos.push(Paso::Modo(modo, solido, nombre));
        for (v, n) in vistas {
            pasos.push(Paso::Vista(v, n));
        }
        pasos.extend([
            Paso::TableroAlto,
            Paso::Tooltip,
            Paso::Notificaciones,
            Paso::DeudaAbierta,
            Paso::ResumenAnio,
            Paso::Dialogo,
            Paso::Alertas,
            Paso::TableroEditable,
            Paso::TableroEditor,
        ]);
    }
    pasos.push(Paso::Prueba);
    pasos.extend([
        Paso::Arrastre,
        Paso::Soltar,
        Paso::MesPregunta,
        Paso::MesPorConfirmar,
        Paso::MesHecho,
        Paso::MesReabierto,
    ]);
    // Al final: cambian el tamaño de la ventana y las pruebas de ratón usan posiciones fijas.
    pasos.push(Paso::PruebaMenu);
    for (ancho, alto, nombre) in [
        (360.0, 640.0, "movil"),
        (600.0, 800.0, "estrecha"),
        (768.0, 1024.0, "tableta"),
        (1024.0, 700.0, "media"),
        (800.0, 420.0, "baja"),
        (1920.0, 1080.0, "ancha"),
    ] {
        for (v, n) in vistas {
            pasos.push(Paso::Tamano(
                ancho,
                alto,
                v,
                format!("adaptar-{nombre}-{n}"),
            ));
        }
    }
    pasos.extend([
        Paso::DialogoMovil,
        Paso::AlertasMovil,
        Paso::DialogoDeuda,
        Paso::DialogoRecurrente,
        Paso::DialogoCargos(1280., 1100., "dialogo-cargos"),
        Paso::DialogoCargos(360., 1300., "adaptar-movil-cargos"),
        Paso::PruebaCasillas,
        Paso::Comprobantes(comp_pedir, "comprobante-pedir"),
        Paso::Comprobantes(comp_cargar, ""),
        Paso::Comprobantes(comp_cargado, "comprobante-cargado"),
        Paso::Comprobantes(comp_pagar, "comprobantes-movimientos"),
        Paso::Comprobantes(comp_ajustes, "comprobantes-ajustes"),
        Paso::Comprobantes(comp_ajustes_movil, "adaptar-movil-comprobantes-ajustes"),
        Paso::Comprobantes(comp_formulario, "comprobantes-formulario"),
        Paso::Comprobantes(
            comp_formulario_movil,
            "adaptar-movil-comprobantes-formulario",
        ),
        Paso::Comprobantes(comp_respaldo, "comprobantes-datos"),
    ]);
    pasos.push(Paso::Cerrar);
    pasos.reverse();

    let pasos = Rc::new(RefCell::new(pasos));
    let sufijo = Rc::new(RefCell::new(String::new()));
    let (debil, est) = (ui.as_weak(), est.clone());
    let temporizador = Rc::new(Timer::default());
    let t2 = temporizador.clone();
    // Cada 700 ms: captura lo que se ve y avanza al siguiente paso.
    let pendiente: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    temporizador.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(700),
        move || {
            let Some(ui) = debil.upgrade() else { return };
            if ui.global::<Comp>().get_cargando() {
                return;
            }
            if let Some(nombre) = pendiente.borrow_mut().take() {
                if let Err(e) = guardar(&ui, &carpeta.join(format!("{nombre}.png"))) {
                    eprintln!("captura {nombre}: {e}");
                }
                ui.global::<Form>().set_tipo(0);
                ui.global::<App>().set_alertas_abiertas(false);
                let t = ui.global::<crate::TableroD>();
                if t.get_arr_tipo() < 0 {
                    t.set_editando(false);
                    t.set_editor_abierto(false);
                }
                ui.window().set_size(slint::LogicalSize::new(1280., 840.));
                est.borrow_mut().abiertas.clear();
                let ids: Vec<i32> = est.borrow().avisos.iter().map(|a| a.id).collect();
                for id in ids {
                    crate::notificaciones::quitar(&ui, &est, id);
                }
                est.borrow_mut().modo_resumen = 0;
            }
            let paso = pasos.borrow_mut().pop();
            match paso {
                Some(Paso::Modo(modo, solido, n)) => {
                    let t = ui.global::<Tema>();
                    t.set_modo(modo);
                    t.set_solido(solido);
                    t.set_sin_movimiento(true);
                    *sufijo.borrow_mut() = n.to_string();
                }
                Some(Paso::Vista(v, n)) => {
                    navegar(&ui, &est, v);
                    *pendiente.borrow_mut() = Some(format!("{n}-{}", sufijo.borrow()));
                }
                Some(Paso::TableroAlto) => {
                    ui.window().set_size(slint::LogicalSize::new(1280., 1900.));
                    navegar(&ui, &est, 0);
                    *pendiente.borrow_mut() = Some(format!("tablero-2-{}", sufijo.borrow()));
                }
                Some(Paso::Tooltip) => {
                    ui.window().set_size(slint::LogicalSize::new(1280., 1900.));
                    navegar(&ui, &est, 0);
                    ui.window()
                        .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                            position: slint::LogicalPosition::new(560., 880.),
                        });
                    *pendiente.borrow_mut() = Some(format!("tooltip-{}", sufijo.borrow()));
                }
                Some(Paso::Notificaciones) => {
                    use crate::notificaciones::{notificar, Tipo};
                    ui.window()
                        .dispatch_event(slint::platform::WindowEvent::PointerExited);
                    navegar(&ui, &est, 1);
                    notificar(
                        &ui,
                        &est,
                        Tipo::Error,
                        "No se pudo guardar: el monto no es válido.",
                        None,
                    );
                    notificar(&ui, &est, Tipo::Advertencia, "Cambio deshecho.", None);
                    notificar(
                        &ui,
                        &est,
                        Tipo::Exito,
                        "«Portátil – Cuota 4» marcado como Pagado.",
                        Some(Box::new(|_| Ok(()))),
                    );
                    *pendiente.borrow_mut() = Some(format!("notificaciones-{}", sufijo.borrow()));
                }
                Some(Paso::DeudaAbierta) => {
                    let id = crate::vistas::listar_deudas(&est.borrow().c)
                        .ok()
                        .and_then(|v| v.first().and_then(|d| d.deuda.id));
                    est.borrow_mut().abiertas.extend(id);
                    navegar(&ui, &est, 3);
                    *pendiente.borrow_mut() = Some(format!("deudas-detalle-{}", sufijo.borrow()));
                }
                Some(Paso::ResumenAnio) => {
                    est.borrow_mut().modo_resumen = 1;
                    navegar(&ui, &est, 1);
                    *pendiente.borrow_mut() = Some(format!("resumen-anio-{}", sufijo.borrow()));
                }
                Some(Paso::Dialogo) => {
                    navegar(&ui, &est, 1);
                    let id = est.borrow().visibles.keys().min().copied();
                    abrir_gasto(&ui, &est, id, None, None);
                    *pendiente.borrow_mut() = Some(format!("dialogo-gasto-{}", sufijo.borrow()));
                }
                Some(Paso::Alertas) => {
                    navegar(&ui, &est, 1);
                    ui.global::<App>().set_alertas_abiertas(true);
                    *pendiente.borrow_mut() = Some(format!("alertas-{}", sufijo.borrow()));
                }
                Some(Paso::TableroEditable) => {
                    ui.global::<crate::TableroD>().set_editando(true);
                    navegar(&ui, &est, 0);
                    *pendiente.borrow_mut() = Some(format!("tablero-editar-{}", sufijo.borrow()));
                }
                Some(Paso::TableroEditor) => {
                    let t = ui.global::<crate::TableroD>();
                    t.set_editando(true);
                    navegar(&ui, &est, 0);
                    t.invoke_abrir_editor(6);
                    *pendiente.borrow_mut() = Some(format!("tablero-modulo-{}", sufijo.borrow()));
                }
                Some(Paso::Tamano(ancho, alto, v, nombre)) => {
                    tamano(&ui, ancho, alto);
                    navegar(&ui, &est, v);
                    *pendiente.borrow_mut() = Some(nombre);
                }
                Some(Paso::DialogoMovil) => {
                    tamano(&ui, 360., 640.);
                    navegar(&ui, &est, 1);
                    let id = est.borrow().visibles.keys().min().copied();
                    abrir_gasto(&ui, &est, id, None, None);
                    *pendiente.borrow_mut() = Some("adaptar-movil-dialogo".to_string());
                }
                Some(Paso::DialogoDeuda) => {
                    tamano(&ui, 1280., 840.);
                    navegar(&ui, &est, 3);
                    crate::acciones::abrir_deuda(&ui, &est, None);
                    let f = ui.global::<Form>();
                    f.set_t1("Reloj".into());
                    f.set_t2("1.019.800".into());
                    f.set_t5("12".into());
                    f.set_s2(11);
                    f.set_t7("2,1".into());
                    *pendiente.borrow_mut() = Some("dialogo-deuda".to_string());
                }
                Some(Paso::DialogoRecurrente) => {
                    tamano(&ui, 1280., 840.);
                    navegar(&ui, &est, 9);
                    crate::acciones::abrir_recurrente(&ui, &est, None);
                    let f = ui.global::<Form>();
                    f.set_t1("Plan móvil".into());
                    f.set_s1(1);
                    f.set_t2("45.000".into());
                    f.set_t3("5".into());
                    *pendiente.borrow_mut() = Some("dialogo-suscripcion".to_string());
                }
                Some(Paso::DialogoCargos(ancho, alto, nombre)) => {
                    tamano(&ui, ancho, alto);
                    navegar(&ui, &est, 4);
                    let id = sueldapp_almacen::repo::listar_tarjetas(&est.borrow().c)
                        .ok()
                        .and_then(|v| v.first()?.id);
                    crate::acciones::abrir_tarjeta(&ui, &est, id);
                    *pendiente.borrow_mut() = Some(nombre.to_string());
                }
                Some(Paso::PruebaCasillas) => {
                    if let Err(e) = probar_casillas(&ui, &est) {
                        eprintln!("casillas: {e}");
                        let _ = std::fs::write(carpeta.join("prueba-casillas-fallo.txt"), &e);
                    }
                    if let Err(e) = probar_un_clic(&ui, &est) {
                        eprintln!("un clic: {e}");
                        let _ = std::fs::write(carpeta.join("prueba-un-clic-fallo.txt"), &e);
                    }
                }
                Some(Paso::Comprobantes(paso, nombre)) => match paso(&ui, &est) {
                    Ok(()) if nombre.is_empty() => {}
                    Ok(()) => *pendiente.borrow_mut() = Some(nombre.to_string()),
                    Err(e) => {
                        eprintln!("{nombre}: {e}");
                        let ruta = carpeta.join(format!("prueba-fallo-comp-{nombre}.txt"));
                        let _ = std::fs::write(ruta, &e);
                    }
                },
                Some(Paso::AlertasMovil) => {
                    tamano(&ui, 360., 640.);
                    navegar(&ui, &est, 1);
                    ui.global::<App>().set_alertas_abiertas(true);
                    *pendiente.borrow_mut() = Some("adaptar-movil-alertas".to_string());
                }
                Some(Paso::PruebaMenu) => {
                    if let Err(e) = probar_menu(&ui) {
                        eprintln!("menú: {e}");
                        let _ = std::fs::write(carpeta.join("prueba-menu-fallo.txt"), &e);
                    }
                }
                Some(Paso::Arrastre) => match iniciar_arrastre(&ui, &est) {
                    Ok(()) => *pendiente.borrow_mut() = Some("tablero-arrastre".to_string()),
                    Err(e) => {
                        eprintln!("arrastre: {e}");
                        let _ = std::fs::write(carpeta.join("prueba-arrastre-fallo.txt"), &e);
                    }
                },
                Some(Paso::Soltar) => {
                    if let Err(e) = probar_gestos(&ui, &est) {
                        eprintln!("gestos: {e}");
                        let _ = std::fs::write(carpeta.join("prueba-gestos-fallo.txt"), &e);
                    }
                }
                Some(Paso::Prueba) => {
                    let r = prueba_de_humo(&ui, &est);
                    let nombre = match &r {
                        Ok(()) => "prueba-ok".to_string(),
                        Err(e) => format!(
                            "prueba-fallo-{}",
                            e.replace(|c: char| !c.is_alphanumeric(), "-")
                        ),
                    };
                    if let Err(e) = &r {
                        eprintln!("prueba de humo: {e}");
                    }
                    let _ = std::fs::write(carpeta.join(format!("{nombre}.txt")), "");
                }
                Some(
                    p @ (Paso::MesPregunta
                    | Paso::MesPorConfirmar
                    | Paso::MesHecho
                    | Paso::MesReabierto),
                ) => {
                    let (r, nombre) = match p {
                        Paso::MesPregunta => (mes_pregunta(&ui, &est), "mes-pregunta"),
                        Paso::MesPorConfirmar => {
                            (mes_por_confirmar(&ui, &est), "mes-por-confirmar")
                        }
                        Paso::MesHecho => (mes_hecho(&ui, &est), "mes-hecho"),
                        _ => (mes_reabierto(&ui, &est), "mes-reabierto"),
                    };
                    match r {
                        Ok(()) => *pendiente.borrow_mut() = Some(nombre.to_string()),
                        Err(e) => {
                            eprintln!("prueba de mes: {e}");
                            let _ = std::fs::write(carpeta.join("prueba-mes-fallo.txt"), &e);
                        }
                    }
                }
                Some(Paso::Cerrar) | None => {
                    t2.stop();
                    let _ = slint::quit_event_loop();
                }
            }
        },
    );
}

fn tamano(ui: &Ventana, w: f32, h: f32) {
    let size = slint::LogicalSize::new(w, h);
    ui.window().set_size(size);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::Resized { size });
    // `changed width` corre en el siguiente ciclo de eventos; la prueba lo necesita ya.
    ui.global::<crate::Disp>().set_ventana(w);
    ui.global::<crate::Disp>().set_alto(h);
}

/// Marca y desmarca con clics reales cada casilla: sobre la caja y sobre su texto.
fn probar_casillas(ui: &Ventana, est: &Est) -> Result<(), String> {
    let f = ui.global::<Form>();
    let clic = |x: f32, y: f32| {
        pulsar(ui, x, y);
        soltar(ui, x, y);
    };
    // Busca la fila de la casilla de abajo hacia arriba, para no pulsar antes otros campos.
    let probar = |nombre: &str,
                  leer: &dyn Fn() -> bool,
                  (x, x_texto): (f32, f32),
                  ys: (i32, i32)|
     -> Result<(), String> {
        let inicial = leer();
        let fila = (ys.0..ys.1)
            .rev()
            .step_by(4)
            .find(|y| {
                clic(x, *y as f32);
                leer() != inicial
            })
            .ok_or(format!("{nombre}: no se pudo marcar"))?;
        // Desmarcar: sobre la caja y, otra vez, sobre el texto.
        clic(x, fila as f32);
        if leer() != inicial {
            return Err(format!("{nombre}: no se pudo desmarcar"));
        }
        clic(x_texto, fila as f32);
        clic(x_texto, fila as f32);
        if leer() != inicial {
            return Err(format!("{nombre}: el texto no alterna"));
        }
        Ok(())
    };
    tamano(ui, 1280.0, 840.0);
    navegar(ui, est, 3);
    crate::acciones::abrir_deuda(ui, est, None);
    // Diálogo de 560 de ancho, centrado: la caja queda a 34 del borde izquierdo.
    probar("Deuda saldada", &|| f.get_b1(), (394.0, 450.0), (560, 700))?;
    ui.global::<Form>().invoke_cancelar();
    navegar(ui, est, 6);
    let d = ui.global::<crate::DatosD>();
    // A la derecha de los botones, que abrirían el diálogo de archivos: la casilla ocupa todo el ancho.
    probar(
        "Volver a importar",
        &|| d.get_forzar(),
        (900.0, 700.0),
        (100, 300),
    )?;
    Ok(())
}

/// Un control sin foco debe responder al primer clic, no gastarlo en tomar el foco.
fn probar_un_clic(ui: &Ventana, est: &Est) -> Result<(), String> {
    let clic = |x: f32, y: f32| {
        pulsar(ui, x, y);
        soltar(ui, x, y);
    };
    let abierto = || match est.borrow().form {
        Some(crate::estado::Formulario::Gasto { id, .. }) => id,
        _ => None,
    };
    tamano(ui, 1280.0, 840.0);
    navegar(ui, est, 2);
    // Ubicar una fila y pulsar la de encima, que aún no tiene el foco. Cada fila mide 58.
    let y = (500..820)
        .rev()
        .step_by(4)
        .find(|y| {
            clic(500.0, *y as f32);
            abierto().is_some()
        })
        .ok_or("no se encontró ningún gasto en la lista")?;
    let primero = abierto();
    ui.global::<Form>().invoke_cancelar();
    clic(500.0, (y - 58) as f32);
    let segundo = abierto();
    ui.global::<Form>().invoke_cancelar();
    if segundo.is_none() || segundo == primero {
        return Err("un gasto de la lista no abrió con un clic".into());
    }

    // Selector Mes / Año: ubicar «Año», y repetir con la pantalla recién abierta.
    let r = ui.global::<crate::ResumenD>();
    navegar(ui, est, 1);
    let x = (700..1240)
        .step_by(6)
        .find(|x| {
            clic(*x as f32, 50.0);
            r.get_modo() == 1
        })
        .ok_or("no se encontró el selector de año")?;
    r.set_modo(0);
    navegar(ui, est, 2);
    navegar(ui, est, 1);
    clic(x as f32, 50.0);
    let modo = r.get_modo();
    r.set_modo(0);
    navegar(ui, est, 1);
    if modo != 1 {
        return Err("el selector Mes / Año no cambió con un clic".into());
    }
    Ok(())
}

/// Colapsa y expande el menú con clics reales, y comprueba el modo automático.
fn probar_menu(ui: &Ventana) -> Result<(), String> {
    use crate::Disp;
    let d = ui.global::<Disp>();
    let clic = |x: f32, y: f32| {
        pulsar(ui, x, y);
        soltar(ui, x, y);
    };
    tamano(ui, 1280.0, 840.0);
    if d.get_compacto() {
        return Err("el menú debe empezar completo".into());
    }
    for x in (216..276).step_by(6) {
        clic(x as f32, 50.0);
        if d.get_compacto() {
            break;
        }
    }
    if !d.get_compacto() || d.get_ancho_menu() != 72.0 {
        return Err("el botón no contrajo el menú".into());
    }
    if !crate::estado::leer_ajustes().menu_compacto {
        return Err("no se guardó el menú compacto".into());
    }
    for y in (60..140).step_by(6) {
        clic(54.0, y as f32);
        if !d.get_compacto() {
            break;
        }
    }
    if d.get_compacto() {
        return Err("el botón no expandió el menú".into());
    }
    // Ventana estrecha: se compacta sola y el botón lo abre encima, sin cambiar la preferencia.
    tamano(ui, 700.0, 700.0);
    if !d.get_forzado() || !d.get_compacto() || d.get_menu_compacto() {
        return Err("no se compactó solo".into());
    }
    for y in (60..140).step_by(6) {
        clic(54.0, y as f32);
        if d.get_menu_abierto() {
            break;
        }
    }
    if !d.get_menu_abierto() {
        return Err("el botón no abrió el menú encima".into());
    }
    tamano(ui, 1280.0, 840.0);
    // El menú encima solo se dibuja con la ventana estrecha; `changed width` limpia la marca después.
    if d.get_forzado() || d.get_compacto() {
        return Err("al ensanchar debe volver a la forma normal".into());
    }
    Ok(())
}

fn raton(ui: &Ventana, ev: slint::platform::WindowEvent) {
    ui.window().dispatch_event(ev);
}

fn pulsar(ui: &Ventana, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    raton(ui, WindowEvent::PointerMoved { position });
    raton(
        ui,
        WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        },
    );
}

fn mover(ui: &Ventana, x: f32, y: f32) {
    raton(
        ui,
        slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        },
    );
}

fn soltar(ui: &Ventana, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    raton(
        ui,
        WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        },
    );
}

/// Arrastra con eventos de ratón reales el primer módulo sobre el siguiente, sin soltarlo.
fn iniciar_arrastre(ui: &Ventana, est: &Est) -> Result<(), String> {
    let t = ui.global::<crate::TableroD>();
    t.set_editando(true);
    navegar(ui, est, 0);
    pulsar(ui, 500.0, 300.0);
    mover(ui, 520.0, 400.0);
    mover(ui, 620.0, 620.0);
    if t.get_arr_tipo() != 0 {
        return Err(format!("no empezó a arrastrar: {}", t.get_arr_tipo()));
    }
    Ok(())
}

/// Termina el arrastre y prueba con ratón los bordes y el botón de quitar.
fn probar_gestos(ui: &Ventana, est: &Est) -> Result<(), String> {
    let t = ui.global::<crate::TableroD>();
    let cfg = |est: &Est| est.borrow().tablero.clone();
    soltar(ui, 620.0, 620.0);
    if t.get_arr_tipo() != -1 {
        return Err("el arrastre no terminó".into());
    }
    let primero = cfg(est).modulos[0].tipo;
    if primero == 0 {
        return Err("soltar no cambió el orden".into());
    }

    // Borde derecho del primer módulo: buscar su altura, porque depende del contenido.
    let derecha = 1233.0;
    let ancho = |est: &Est| cfg(est).modulos[0].ancho;
    let inicial = ancho(est);
    for y in (240..460).step_by(12) {
        pulsar(ui, derecha, y as f32);
        mover(ui, 720.0, y as f32);
        soltar(ui, 720.0, y as f32);
        if ancho(est) != inicial {
            break;
        }
    }
    if ancho(est) == inicial {
        return Err("el borde derecho no cambió el ancho".into());
    }

    // Borde inferior de un gráfico.
    t.invoke_restablecer();
    ui.global::<crate::Confirmar>().invoke_si();
    // Solo el gráfico: pulsar fuera del borde arrastraría el módulo sobre otro.
    for k in (0..14).filter(|k| *k != 3) {
        t.invoke_ocultar(k, false);
    }
    let alto = |est: &Est| cfg(est).modulo(3).map(|m| m.tam);
    let tam = alto(est);
    for y in (360..760).step_by(8) {
        pulsar(ui, 760.0, y as f32);
        mover(ui, 760.0, (y + 80) as f32);
        soltar(ui, 760.0, (y + 80) as f32);
        if alto(est) != tam {
            break;
        }
    }
    if alto(est) == tam {
        return Err("el borde inferior no cambió el tamaño".into());
    }

    // Botón − del primer módulo visible.
    let visibles = |est: &Est| cfg(est).modulos.iter().filter(|m| m.visible).count();
    let n = visibles(est);
    for y in (190..320).step_by(4) {
        pulsar(ui, 302.0, y as f32);
        soltar(ui, 302.0, y as f32);
        if visibles(est) != n {
            break;
        }
    }
    if visibles(est) != n - 1 {
        return Err("el botón − no quitó el módulo".into());
    }

    t.invoke_restablecer();
    ui.global::<crate::Confirmar>().invoke_si();
    t.set_editando(false);
    navegar(ui, est, 0);
    Ok(())
}

/// Alertas y tablero configurables: mismos callbacks que los controles de la interfaz.
fn prueba_configuracion(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::{Confirmar, TableroD};
    use slint::Model;
    let app = ui.global::<App>();
    navegar(ui, est, 0);
    if app.get_alertas().row_count() == 0 {
        return Err("el modo demo debe tener alertas".into());
    }
    // Depende de la fecha de hoy: lo fijo es que no quede ninguna vencida.
    let vencidas = |app: &App| {
        app.get_alertas()
            .iter()
            .filter(|f| {
                f.etiquetas
                    .row_data(0)
                    .is_some_and(|e| e.starts_with("Venció"))
            })
            .count()
    };
    if vencidas(&app) == 0 {
        return Err("el modo demo debe tener una alerta vencida".into());
    }
    app.set_alerta_vencidos(false);
    app.invoke_ajustes_cambiados();
    if vencidas(&app) != 0 {
        return Err("sin vencidos no debe quedar la alerta vencida".into());
    }
    app.set_alerta_vencidos(true);
    app.set_alerta_activas(false);
    app.invoke_ajustes_cambiados();
    if app.get_alertas().row_count() != 0 {
        return Err("desactivar no quitó las alertas".into());
    }
    app.set_alerta_activas(true);
    app.invoke_ajustes_cambiados();
    if crate::estado::leer_ajustes().alertas_activas != app.get_alerta_activas() {
        return Err("los ajustes de alertas no se guardaron".into());
    }

    let t = ui.global::<TableroD>();
    t.invoke_ocultar(1, false);
    if t.get_ocultos().row_count() != 1 {
        return Err("ocultar no funcionó".into());
    }
    t.invoke_ocultar(1, true);
    t.invoke_cambiar_ancho(3, 1);
    t.invoke_mover(4, true);
    let cuatro_primero = t
        .get_filas()
        .iter()
        .flat_map(|f| f.modulos.iter().collect::<Vec<_>>())
        .map(|m| m.tipo)
        .collect::<Vec<_>>();
    if cuatro_primero.get(3) != Some(&4) {
        return Err(format!("mover no funcionó: {cuatro_primero:?}"));
    }
    t.invoke_cambiar_tam(6, 0);
    if t.get_destino().row_count() > 3 {
        return Err("el tamaño no limitó la lista".into());
    }
    if crate::tablero_config::leer() != est.borrow().tablero {
        return Err("la configuración no se guardó".into());
    }
    t.invoke_restablecer();
    if !ui.global::<Confirmar>().get_visible() {
        return Err("restablecer no pidió confirmación".into());
    }
    ui.global::<Confirmar>().invoke_si();
    if est.borrow().tablero != Default::default() {
        return Err("restablecer no funcionó".into());
    }
    Ok(())
}

const MES_PRUEBA: (i32, u32) = (2026, 12);

/// Marca como pagado y, si pide comprobante, sigue sin él.
fn marcar(ui: &Ventana, id: i64) {
    ui.global::<crate::ResumenD>()
        .invoke_marcar_pagado(id as i32);
    if ui.global::<Comp>().get_visible() {
        ui.global::<Comp>().invoke_pagar();
    }
}

// ---------- Comprobantes ----------

const MES_COMPROBANTES: (i32, u32) = (2026, 11);

fn gastos_comp(est: &Est) -> Result<Vec<Gasto>, String> {
    let c = &est.borrow().c;
    let (anio, mes) = MES_COMPROBANTES;
    let m = repo::mes_por_periodo(c, anio, mes).map_err(|e| e.to_string())?;
    let id = m.and_then(|m| m.id).ok_or("sin mes")?;
    repo::gastos_de_mes(c, id).map_err(|e| e.to_string())
}

fn exigir(ok: bool, mensaje: &str) -> Result<(), String> {
    ok.then_some(()).ok_or_else(|| mensaje.to_string())
}

fn pagado(est: &Est, g: &Gasto) -> bool {
    repo::listar_estados(&est.borrow().c)
        .unwrap_or_default()
        .iter()
        .any(|x| x.id == Some(g.estado_id) && x.cuenta_pagado)
}

fn comp_pedir(ui: &Ventana, est: &Est) -> Result<(), String> {
    navegar(ui, est, 1);
    ui.global::<Comp>().invoke_cambiar_general(2);
    let g = &gastos_comp(est)?[0];
    exigir(!pagado(est, g), "el gasto de prueba ya estaba pagado")?;
    ui.global::<crate::ResumenD>()
        .invoke_marcar_pagado(g.id.unwrap_or(0) as i32);
    exigir(ui.global::<Comp>().get_visible(), "no pidió el comprobante")?;
    exigir(!pagado(est, &gastos_comp(est)?[0]), "pagó sin preguntar")
}

fn comp_cargar(ui: &Ventana, est: &Est) -> Result<(), String> {
    let dir = std::env::temp_dir();
    let (png, txt) = (
        dir.join("sueldapp-Recibo de prueba.png"),
        dir.join("sueldapp-notas.pdf"),
    );
    // Distinto del recibo de la demostración: el mismo contenido se guarda una sola vez.
    std::fs::write(&png, [crate::demo::recibo(), vec![0]].concat()).map_err(|e| e.to_string())?;
    std::fs::write(&txt, "no soy un pdf").map_err(|e| e.to_string())?;
    crate::comprobantes::cargar(ui, est, vec![png, txt]);
    let k = ui.global::<Comp>();
    exigir(k.get_cargando(), "no indicó que está cargando")?;
    k.invoke_pagar();
    exigir(k.get_visible(), "dejó pagar con la carga a medias")
}

fn comp_cargado(ui: &Ventana, _est: &Est) -> Result<(), String> {
    for n in ["sueldapp-Recibo de prueba.png", "sueldapp-notas.pdf"] {
        let _ = std::fs::remove_file(std::env::temp_dir().join(n));
    }
    let k = ui.global::<Comp>();
    exigir(!k.get_cargando(), "la carga no terminó")?;
    exigir(k.get_archivos().row_count() == 1, "no quedó un archivo")?;
    let a = k.get_archivos().row_data(0).ok_or("sin archivo")?;
    exigir(a.con_miniatura && a.disponible, "sin miniatura")?;
    exigir(k.get_error() != "", "aceptó un archivo que no es PDF")
}

fn comp_pagar(ui: &Ventana, est: &Est) -> Result<(), String> {
    let k = ui.global::<Comp>();
    k.invoke_pagar();
    let v = gastos_comp(est)?;
    exigir(
        pagado(est, &v[0]) && v[0].comprobantes.len() == 1 && !v[0].falta_comprobante,
        "no pagó con su comprobante",
    )?;
    // Sin archivo: queda señalado, y deshacer lo devuelve como estaba.
    marcar(ui, v[1].id.unwrap_or(0));
    let b = gastos_comp(est)?.swap_remove(1);
    exigir(
        pagado(est, &b) && b.falta_comprobante,
        "no señaló que falta",
    )?;
    let aviso = est
        .borrow()
        .avisos
        .last()
        .map(|a| a.id)
        .ok_or("sin aviso")?;
    ui.global::<App>().invoke_deshacer(aviso);
    let b = gastos_comp(est)?.swap_remove(1);
    exigir(
        !pagado(est, &b) && !b.falta_comprobante,
        "deshacer no lo devolvió",
    )?;
    // Cancelar no paga.
    ui.global::<crate::ResumenD>()
        .invoke_marcar_pagado(b.id.unwrap_or(0) as i32);
    k.invoke_cancelar();
    exigir(
        !k.get_visible() && !pagado(est, &gastos_comp(est)?[1]),
        "cancelar no canceló",
    )?;
    // Desde el formulario también pregunta, y luego termina de guardar.
    abrir_gasto(ui, est, b.id, None, None);
    let f = ui.global::<Form>();
    let i = {
        let e = est.borrow();
        let Some(crate::estado::Formulario::Gasto { estados, .. }) = &e.form else {
            return Err("no abrió el formulario".into());
        };
        let id = repo::id_estado(&e.c, "Pagado").map_err(|x| x.to_string())?;
        estados.iter().position(|x| *x == id).ok_or("sin Pagado")?
    };
    f.set_s1(i as i32);
    f.invoke_guardar();
    exigir(
        k.get_visible() && f.get_tipo() == 1 && !pagado(est, &gastos_comp(est)?[1]),
        "el formulario no pidió el comprobante",
    )?;
    k.invoke_pagar();
    exigir(
        f.get_tipo() == 0 && gastos_comp(est)?[1].falta_comprobante,
        "el formulario no guardó",
    )?;
    // Encontrarlos en Movimientos.
    let m = ui.global::<crate::MovsD>();
    navegar(ui, est, 2);
    let filas = |filtro, texto: &str| {
        m.set_comprobante(filtro);
        m.set_texto(texto.into());
        m.invoke_filtrar();
        m.get_filas().row_count()
    };
    exigir(filas(2, "") >= 2, "el filtro no encuentra los que faltan")?;
    exigir(
        filas(0, "recibo de prueba") == 1,
        "no se busca por el nombre del archivo",
    )?;
    exigir(filas(1, "") == 2, "el filtro no encuentra los que tienen")
}

fn comp_ajustes(ui: &Ventana, est: &Est) -> Result<(), String> {
    ui.global::<crate::MovsD>().invoke_limpiar();
    navegar(ui, est, 7);
    let k = ui.global::<Comp>();
    let n = k.get_excepciones().row_count();
    k.invoke_anadir_excepcion(1);
    exigir(
        k.get_excepciones().row_count() == n + 1,
        "no añadió la regla",
    )?;
    k.invoke_cambiar_excepcion(0, 0);
    let regla = k.get_excepciones().row_data(0).map(|x| x.regla);
    exigir(regla == Some(0), "no cambió la regla")?;
    tamano(ui, 1280., 1900.);
    Ok(())
}

fn comp_ajustes_movil(ui: &Ventana, est: &Est) -> Result<(), String> {
    tamano(ui, 360., 2100.);
    navegar(ui, est, 7);
    Ok(())
}

fn comp_formulario(ui: &Ventana, est: &Est) -> Result<(), String> {
    navegar(ui, est, 1);
    let id = gastos_comp(est)?[0].id;
    abrir_gasto(ui, est, id, None, None);
    exigir(
        ui.global::<Comp>().get_archivos().row_count() == 1,
        "el formulario no muestra el comprobante",
    )?;
    tamano(ui, 1280., 1100.);
    Ok(())
}

fn comp_formulario_movil(ui: &Ventana, est: &Est) -> Result<(), String> {
    comp_formulario(ui, est)?;
    tamano(ui, 360., 1300.);
    Ok(())
}

/// Copia completa, borrar un pago, restaurarla y limpiar lo que sobra.
fn comp_respaldo(ui: &Ventana, est: &Est) -> Result<(), String> {
    let base = sueldapp_almacen::ruta_por_defecto();
    let zip = std::env::temp_dir().join("sueldapp-copia-prueba.zip");
    let r = sueldapp_ods::respaldo::guardar(&base, &zip).map_err(|e| e.to_string())?;
    exigir(
        r.archivos == 2 && r.faltan == 0,
        "la copia no está completa",
    )?;
    let antes = gastos_comp(est)?;
    repo::borrar_gasto(&est.borrow().c, antes[0].id.unwrap_or(0)).map_err(|e| e.to_string())?;
    let en_uso = repo::huellas_en_uso(&est.borrow().c).map_err(|e| e.to_string())?;
    exigir(en_uso.len() == 1, "el comprobante sigue en uso")?;
    navegar(ui, est, 7);
    ui.global::<Comp>().invoke_limpiar();
    ui.global::<crate::Confirmar>().invoke_si();
    let carpeta = est.borrow().carpeta.clone();
    exigir(
        !carpeta.ruta(&antes[0].comprobantes[0]).exists(),
        "no quitó el archivo sin uso",
    )?;
    let copias = || -> Result<Vec<PathBuf>, String> {
        let hijos = std::fs::read_dir(base.parent().ok_or("sin carpeta")?);
        Ok(hijos
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|x| {
                let n = x.file_name();
                n.to_string_lossy()
                    .starts_with("sueldapp-antes-de-restaurar-")
            })
            .map(|x| x.path())
            .collect())
    };
    let previas = copias()?;
    let (nueva, r) = sueldapp_ods::respaldo::abrir(&zip, &base).map_err(|e| e.to_string())?;
    crate::comprobantes::aplicar_restauracion(ui, est, &nueva, &r)?;
    let _ = std::fs::remove_file(&zip);
    exigir(gastos_comp(est)? == antes, "restaurar no devolvió el pago")?;
    exigir(
        carpeta.ruta(&antes[0].comprobantes[0]).exists(),
        "restaurar no devolvió el archivo",
    )?;
    // La base anterior queda aparte. Solo se borra la que creó esta prueba.
    let creadas: Vec<_> = copias()?
        .into_iter()
        .filter(|x| !previas.contains(x))
        .collect();
    exigir(creadas.len() == 1, "no guardó la base anterior")?;
    let _ = std::fs::remove_file(&creadas[0]);
    navegar(ui, est, 6);
    tamano(ui, 1280., 1300.);
    Ok(())
}

fn mes_prueba(est: &Est) -> Result<sueldapp_dominio::Mes, String> {
    sueldapp_almacen::repo::mes_por_periodo(&est.borrow().c, MES_PRUEBA.0, MES_PRUEBA.1)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "sin mes de prueba".to_string())
}

fn mes_pregunta(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::Confirmar;
    est.borrow_mut().resumen = MES_PRUEBA;
    navegar(ui, est, 1);
    let id = mes_prueba(est)?.id.ok_or("mes sin id")?;
    let pendientes = {
        let e = est.borrow();
        let estados = sueldapp_almacen::repo::listar_estados(&e.c).map_err(|x| x.to_string())?;
        sueldapp_almacen::repo::gastos_de_mes(&e.c, id)
            .map_err(|x| x.to_string())?
            .into_iter()
            .filter(|g| {
                !estados
                    .iter()
                    .any(|x| x.id == Some(g.estado_id) && x.cuenta_pagado)
            })
            .filter_map(|g| g.id)
            .collect::<Vec<_>>()
    };
    let (ultimo, resto) = pendientes.split_last().ok_or("sin pendientes")?;
    for g in resto {
        marcar(ui, *g);
    }
    if ui.global::<Confirmar>().get_visible() {
        return Err("preguntó con pagos pendientes".into());
    }
    if mes_prueba(est)?.cerrado {
        return Err("se marcó sin confirmar".into());
    }
    marcar(ui, *ultimo);
    if !ui.global::<Confirmar>().get_visible() {
        return Err("no preguntó al pagar lo último".into());
    }
    Ok(())
}

fn mes_por_confirmar(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::{Confirmar, ResumenD};
    ui.global::<Confirmar>().invoke_no();
    est.borrow_mut().resumen = MES_PRUEBA;
    navegar(ui, est, 1);
    if mes_prueba(est)?.cerrado || !ui.global::<ResumenD>().get_por_confirmar() {
        return Err("«ahora no» debe dejarlo por confirmar".into());
    }
    if ui.global::<Confirmar>().get_visible() {
        return Err("volvió a preguntar".into());
    }
    Ok(())
}

fn mes_hecho(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::{MesesD, ResumenD};
    // «Ver mes» del módulo Meses abre el mes en Resumen.
    navegar(ui, est, 8);
    est.borrow_mut().resumen = (2026, 7);
    ui.global::<MesesD>()
        .invoke_abrir(crate::estado::clave(MES_PRUEBA));
    if ui.global::<App>().get_vista() != 1 || est.borrow().resumen != MES_PRUEBA {
        return Err("«Ver mes» no abrió el mes".into());
    }
    if slint::Model::row_count(&ui.global::<MesesD>().get_por_confirmar()) != 1 {
        navegar(ui, est, 8);
    }
    if slint::Model::row_count(&ui.global::<MesesD>().get_por_confirmar()) != 1 {
        return Err("Meses no lista el mes por confirmar".into());
    }
    navegar(ui, est, 1);
    ui.global::<ResumenD>().invoke_marcar_hecho();
    if !mes_prueba(est)?.cerrado || ui.global::<ResumenD>().get_situacion() != "Hecho" {
        return Err("el botón no lo marcó".into());
    }
    Ok(())
}

fn mes_reabierto(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::ResumenD;
    est.borrow_mut().resumen = MES_PRUEBA;
    navegar(ui, est, 1);
    // Un gasto nuevo nace pendiente.
    ui.global::<App>().invoke_nuevo_gasto();
    let f = ui.global::<Form>();
    f.set_t1("Pago nuevo".into());
    f.set_t2("1000".into());
    f.invoke_guardar();
    if f.get_tipo() != 0 {
        return Err(format!("no guardó: {}", f.get_error()));
    }
    if mes_prueba(est)?.cerrado || ui.global::<ResumenD>().get_situacion() != "Falta 1 pago" {
        return Err("un pago nuevo debe reabrir el mes".into());
    }
    // Y con pagos pendientes el formulario de Editar mes lo rechaza.
    crate::acciones::abrir_mes(ui, est);
    f.set_b1(true);
    f.invoke_guardar();
    if f.get_tipo() == 0 || f.get_error().is_empty() || mes_prueba(est)?.cerrado {
        return Err("Editar mes aceptó un mes con pendientes".into());
    }
    Ok(())
}

/// Crea una suscripción desde el formulario: aparece con sus dos pagos y deshacer la quita.
fn prueba_recurrente(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::RecurrentesD;
    let contar = || {
        sueldapp_almacen::repo::todos_gastos(&est.borrow().c)
            .map(|v| v.len())
            .map_err(|e| e.to_string())
    };
    navegar(ui, est, 9);
    let g = ui.global::<RecurrentesD>();
    let (pagos, activas) = (contar()?, g.get_num_activas());
    g.invoke_nueva();
    let f = ui.global::<Form>();
    f.set_t1("Prueba de suscripción".into());
    f.set_t2("16.900".into());
    f.set_t3("5".into());
    f.invoke_guardar();
    if f.get_tipo() != 0 {
        return Err(format!("no guardó la suscripción: {}", f.get_error()));
    }
    if g.get_num_activas() != activas + 1 || contar()? != pagos + 2 {
        return Err("la suscripción no creó sus dos pagos".into());
    }
    let aviso = est
        .borrow()
        .avisos
        .iter()
        // Tras el aviso de guardar puede llegar el de pagos cercanos.
        .rfind(|a| a.deshacer)
        .map(|a| a.id)
        .ok_or("sin aviso")?;
    ui.global::<App>().invoke_deshacer(aviso);
    if g.get_num_activas() != activas || contar()? != pagos {
        return Err("deshacer no quitó la suscripción".into());
    }
    Ok(())
}

/// Una deuda con seguro crea sus cuotas con él; cambiarlo las actualiza y deshacer las devuelve.
fn prueba_cargos(ui: &Ventana, est: &Est) -> Result<(), String> {
    use slint::Model;
    let deuda =
        |id: i64| sueldapp_almacen::repo::deuda(&est.borrow().c, id).map_err(|e| e.to_string());
    let cargos = |id: i64| -> Result<Vec<String>, String> {
        Ok(sueldapp_almacen::repo::todos_gastos(&est.borrow().c)
            .map_err(|e| e.to_string())?
            .iter()
            .filter(|g| g.deuda_id == Some(id))
            .map(|g| format!("{}/{}", g.monto.normalize(), g.cargos.normalize()))
            .collect())
    };
    let f = ui.global::<Form>();
    let guardar = |que: &str| match f.get_tipo() {
        0 => Err(format!("{que}: el formulario no estaba abierto")),
        _ => {
            f.invoke_guardar();
            match f.get_tipo() {
                0 => Ok(()),
                _ => Err(format!("{que}: {}", f.get_error())),
            }
        }
    };
    navegar(ui, est, 3);
    crate::acciones::abrir_deuda(ui, est, None);
    f.set_t1("Prueba de cargos".into());
    f.set_t2("300.000".into());
    f.set_t5("3".into());
    let (anio, mes) = crate::estado::hoy();
    f.set_s2(mes as i32);
    f.set_t6(anio.to_string().into());
    // Dos seguros y una comisión; se quita uno para comprobar que sale el correcto.
    f.invoke_anadir_cargo(true);
    f.invoke_anadir_cargo(true);
    f.invoke_anadir_cargo(false);
    let seguros = f.get_seguros();
    let fila = |nombre: &str, monto: &str| crate::CargoFila {
        nombre: nombre.into(),
        monto: monto.into(),
        cada: 0,
    };
    seguros.set_row_data(0, fila("Sobra", "1.000"));
    seguros.set_row_data(1, fila("Vida", "5.000"));
    f.invoke_quitar_cargo(true, 0);
    if !f.get_cargos_texto().starts_with("$ 5.000,00 cada mes") {
        return Err(format!("suma de cargos: {}", f.get_cargos_texto()));
    }
    guardar("deuda con seguro")?;
    let id = sueldapp_almacen::repo::listar_deudas(&est.borrow().c)
        .map_err(|e| e.to_string())?
        .iter()
        .find(|d| d.nombre == "Prueba de cargos")
        .and_then(|d| d.id)
        .ok_or("no se guardó la deuda con cargos")?;
    if deuda(id)?.cargos.len() != 1 || cargos(id)? != ["105000/5000"; 3] {
        return Err(format!("cuotas con seguro: {:?}", cargos(id)?));
    }
    crate::acciones::abrir_deuda(ui, est, Some(id));
    if f.get_seguros().row_count() != 1 || !f.get_cargos_abiertos() {
        return Err("el formulario no trae el seguro guardado".into());
    }
    f.get_seguros().set_row_data(0, fila("Vida", "8.000"));
    guardar("cambiar el seguro")?;
    if cargos(id)? != ["108000/8000"; 3] {
        return Err(format!("cuotas tras cambiar el seguro: {:?}", cargos(id)?));
    }
    let aviso = est
        .borrow()
        .avisos
        .iter()
        .rfind(|a| a.deshacer)
        .map(|a| a.id)
        .ok_or("sin aviso")?;
    ui.global::<App>().invoke_deshacer(aviso);
    if cargos(id)? != ["105000/5000"; 3] {
        return Err("deshacer no devolvió las cuotas".into());
    }
    // Deja la base como estaba para las demás pruebas.
    let e = est.borrow();
    let (_, cuotas) = sueldapp_almacen::repo::borrar_deuda(&e.c, id).map_err(|e| e.to_string())?;
    for g in cuotas {
        sueldapp_almacen::repo::borrar_gasto(&e.c, g).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Acciona los mismos callbacks que los botones y comprueba el efecto en la base.
fn prueba_de_humo(ui: &Ventana, est: &Est) -> Result<(), String> {
    use crate::Confirmar;
    let contar = |est: &Est| -> Result<usize, String> {
        sueldapp_almacen::repo::todos_gastos(&est.borrow().c)
            .map(|v| v.len())
            .map_err(|e| e.to_string())
    };
    prueba_configuracion(ui, est)?;
    prueba_recurrente(ui, est)?;
    prueba_cargos(ui, est)?;
    navegar(ui, est, 9);
    let antes = contar(est)?;
    // Pagar una alerta la quita de la lista, y deshacer la devuelve.
    let alertas = ui.global::<App>().get_alertas();
    let n = slint::Model::row_count(&alertas);
    let primera = slint::Model::row_data(&alertas, 0).ok_or("el modo demo debe tener alertas")?;
    marcar(ui, i64::from(primera.id));
    if slint::Model::row_count(&ui.global::<App>().get_alertas()) != n - 1 {
        return Err("pagar no quitó la alerta".into());
    }
    let aviso = est
        .borrow()
        .avisos
        .last()
        .map(|a| a.id)
        .ok_or("sin aviso")?;
    ui.global::<App>().invoke_deshacer(aviso);
    if slint::Model::row_count(&ui.global::<App>().get_alertas()) != n {
        return Err("deshacer no devolvió la alerta".into());
    }
    // Nuevo gasto desde el formulario, con la máscara de montos.
    ui.global::<App>().invoke_nuevo_gasto();
    let f = ui.global::<Form>();
    f.set_t1("Prueba de humo".into());
    f.set_t2(crate::mascara::formatear_entrada("1234567,891").into());
    f.invoke_guardar();
    if f.get_tipo() != 0 {
        return Err(format!("el formulario no se cerró: {}", f.get_error()));
    }
    if contar(est)? != antes + 1 {
        return Err("el gasto no se guardó".into());
    }
    let nuevo = sueldapp_almacen::repo::todos_gastos(&est.borrow().c)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|g| g.concepto == "Prueba de humo")
        .ok_or("no aparece el gasto")?;
    if nuevo.monto.to_string() != "1234567.89" {
        return Err(format!("monto mal leído: {}", nuevo.monto));
    }
    // Marcar pagado y deshacer.
    marcar(ui, nuevo.id.unwrap_or(0));
    let aviso = est
        .borrow()
        .avisos
        .last()
        .map(|a| a.id)
        .ok_or("sin aviso")?;
    ui.global::<App>().invoke_deshacer(aviso);
    // Borrar con confirmación y deshacer.
    abrir_gasto(ui, est, nuevo.id, None, None);
    ui.global::<Form>().invoke_borrar();
    if !ui.global::<Confirmar>().get_visible() {
        return Err("no pidió confirmación".into());
    }
    ui.global::<Confirmar>().invoke_si();
    if contar(est)? != antes {
        return Err("no se borró".into());
    }
    let aviso = est
        .borrow()
        .avisos
        .last()
        .map(|a| a.id)
        .ok_or("sin aviso al borrar")?;
    ui.global::<App>().invoke_deshacer(aviso);
    if contar(est)? != antes + 1 {
        return Err("deshacer no restauró".into());
    }
    Ok(())
}
