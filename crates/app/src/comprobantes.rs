//! Comprobantes en la interfaz: cargar, ver, pedirlos al pagar, reglas y copia completa.
//! Todo lo que lee o escribe archivos grandes va en otro hilo; el resultado vuelve por `Estado::cola`
//! y el callback `Comp.listo`, que corre en el hilo de la interfaz.

use crate::acciones::{self, recargar, Est};
use crate::comun::{modelo, s, textos};
use crate::estado::{Deshacer, Estado, Para};
use crate::notificaciones;
use crate::vistas;
use crate::{App, ArchivoFila, Comp, Confirmar, ReglaFila, Ventana};
use slint::{ComponentHandle, Weak};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use sueldapp_almacen::archivos::Carpeta;
use sueldapp_almacen::{repo, Connection};
use sueldapp_dominio::comprobantes::{Ambito, Comprobante, Regla, TipoArchivo};
use sueldapp_ods::respaldo;

pub enum Resultado {
    /// Archivos cargados para el formulario o diálogo de esa sesión.
    Cargados(u32, Vec<Result<Comprobante, String>>),
    Miniaturas,
    Respaldo(Result<String, String>),
    Restaurar(Result<(PathBuf, respaldo::Resumen), String>),
}

pub type Cola = Arc<Mutex<Vec<Resultado>>>;

fn en_segundo_plano(
    ui: Weak<Ventana>,
    cola: Cola,
    trabajo: impl FnOnce() -> Resultado + Send + 'static,
) {
    std::thread::spawn(move || {
        let r = trabajo();
        if let Ok(mut c) = cola.lock() {
            c.push(r);
        }
        // Si la ventana ya se cerró, no hay a quién avisar.
        let _ = ui.upgrade_in_event_loop(|ui| ui.global::<Comp>().invoke_listo());
    });
}

/// Recoge lo que terminaron los otros hilos.
pub fn listo(ui: &Ventana, est: &Est) {
    let cola = est.borrow().cola.clone();
    let v = cola
        .lock()
        .map(|mut c| std::mem::take(&mut *c))
        .unwrap_or_default();
    let g = ui.global::<Comp>();
    for r in v {
        match r {
            Resultado::Cargados(sesion, lista) => {
                // Se cerró o cambió el formulario mientras cargaba: esos archivos ya no van aquí.
                if sesion != est.borrow().comp_sesion {
                    continue;
                }
                let mut errores = Vec::new();
                for x in lista {
                    match x {
                        Ok(c) => {
                            let v = &mut est.borrow_mut().comprobantes;
                            if !v.iter().any(|y| y.huella == c.huella) {
                                v.push(c);
                            }
                        }
                        Err(m) => errores.push(m),
                    }
                }
                g.set_cargando(false);
                g.set_error(s(errores.join("\n")));
                mostrar(ui, est);
            }
            Resultado::Miniaturas => mostrar(ui, est),
            Resultado::Respaldo(r) => {
                g.set_ocupado(false);
                match r {
                    Ok(m) => notificaciones::exito(ui, est, &m),
                    Err(m) => notificaciones::error(ui, est, &m),
                }
            }
            Resultado::Restaurar(r) => {
                g.set_ocupado(false);
                match r.and_then(|(base, r)| aplicar_restauracion(ui, est, &base, &r)) {
                    Ok(m) => notificaciones::exito(ui, est, &m),
                    Err(m) => notificaciones::error(ui, est, &m),
                }
                recargar(ui, est);
            }
        }
    }
}

// ---------- Archivos del formulario o del diálogo de pago ----------

/// Empieza con estos comprobantes. Cambiar de sesión descarta cargas a medias.
pub fn preparar(ui: &Ventana, est: &Est, v: Vec<Comprobante>) {
    {
        let mut e = est.borrow_mut();
        e.comprobantes = v;
        e.comp_sesion += 1;
        e.comp_falta = None;
    }
    let g = ui.global::<Comp>();
    g.set_cargando(false);
    g.set_error(s(""));
    mostrar(ui, est);
}

/// "820 KB" o "1,4 MB", con enteros.
fn texto_tamano(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes < MB {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{},{} MB", bytes / MB, bytes % MB * 10 / MB)
    }
}

fn mostrar(ui: &Ventana, est: &Est) {
    let (v, carpeta) = {
        let e = est.borrow();
        (e.comprobantes.clone(), e.carpeta.clone())
    };
    let mut sin_miniatura = Vec::new();
    let filas = v
        .iter()
        .map(|c| {
            let disponible = carpeta.ruta(c).exists();
            let miniatura = slint::Image::load_from_path(&carpeta.miniatura(&c.huella)).ok();
            if miniatura.is_none() && disponible && c.tipo != TipoArchivo::Pdf {
                sin_miniatura.push(c.clone());
            }
            let detalle = format!(
                "{} · {}",
                c.tipo.clave().to_uppercase(),
                texto_tamano(c.tamano)
            );
            ArchivoFila {
                nombre: s(&c.nombre),
                detalle: s(if disponible {
                    detalle
                } else {
                    "El archivo no está en este equipo".into()
                }),
                con_miniatura: miniatura.is_some(),
                miniatura: miniatura.unwrap_or_default(),
                disponible,
            }
        })
        .collect();
    ui.global::<Comp>().set_archivos(modelo(filas));
    // Tras restaurar una copia no hay miniaturas: se crean al verlas, una sola vez por archivo.
    let mut e = est.borrow_mut();
    sin_miniatura.retain(|c| e.miniaturas_pedidas.insert(c.huella.clone()));
    if !sin_miniatura.is_empty() {
        en_segundo_plano(ui.as_weak(), e.cola.clone(), move || {
            for c in &sin_miniatura {
                crear_miniatura(&carpeta, c);
            }
            Resultado::Miniaturas
        });
    }
}

/// Imagen de 320 px como mucho. Si no se puede, el comprobante sirve igual: solo queda sin vista previa.
fn crear_miniatura(carpeta: &Carpeta, c: &Comprobante) {
    use image::{ImageDecoder, ImageReader};
    let destino = carpeta.miniatura(&c.huella);
    if c.tipo == TipoArchivo::Pdf || destino.exists() {
        return;
    }
    let crear = || -> Option<()> {
        let mut r = ImageReader::open(carpeta.ruta(c))
            .ok()?
            .with_guessed_format()
            .ok()?;
        // Una imagen pequeña en disco puede pedir gigas al abrirse.
        let mut limites = image::Limits::default();
        limites.max_image_width = Some(20_000);
        limites.max_image_height = Some(20_000);
        limites.max_alloc = Some(256 * 1024 * 1024);
        r.limits(limites);
        let mut d = r.into_decoder().ok()?;
        // Las fotos del celular suelen venir giradas.
        let giro = d.orientation().ok()?;
        let mut img = image::DynamicImage::from_decoder(d)
            .ok()?
            .thumbnail(320, 320);
        img.apply_orientation(giro);
        std::fs::create_dir_all(destino.parent()?).ok()?;
        let temporal = destino.with_extension("tmp");
        img.to_rgba8()
            .save_with_format(&temporal, image::ImageFormat::Png)
            .ok()?;
        std::fs::rename(temporal, &destino).ok()
    };
    // Un archivo malicioso no debe dejar la carga esperando para siempre.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(crear));
}

pub fn elegir(ui: &Ventana, est: &Est) {
    let v = rfd::FileDialog::new()
        .set_title("Elige el comprobante")
        .add_filter(
            "PDF o imagen",
            &[
                "pdf", "png", "jpg", "jpeg", "webp", "PDF", "PNG", "JPG", "JPEG", "WEBP",
            ],
        )
        .pick_files();
    if let Some(v) = v {
        cargar(ui, est, v);
    }
}

/// Copia los archivos en otro hilo, uno tras otro para no saturar el disco.
pub fn cargar(ui: &Ventana, est: &Est, rutas: Vec<PathBuf>) {
    let g = ui.global::<Comp>();
    if g.get_cargando() || rutas.is_empty() {
        return;
    }
    g.set_cargando(true);
    g.set_error(s(""));
    let e = est.borrow();
    let (carpeta, sesion) = (e.carpeta.clone(), e.comp_sesion);
    en_segundo_plano(ui.as_weak(), e.cola.clone(), move || {
        let lista = rutas
            .iter()
            .map(|r| {
                let c = carpeta.guardar(r).map_err(|e| e.to_string())?;
                crear_miniatura(&carpeta, &c);
                Ok(c)
            })
            .collect();
        Resultado::Cargados(sesion, lista)
    });
}

fn elegido(est: &Est, i: i32) -> Option<Comprobante> {
    est.borrow()
        .comprobantes
        .get(usize::try_from(i).ok()?)
        .cloned()
}

pub fn ver(ui: &Ventana, est: &Est, i: i32) {
    if let Some(c) = elegido(est, i) {
        abrir(ui, est, &c);
    }
}

/// Desde una lista: con un solo comprobante lo abre; con varios, abre el gasto para elegir.
pub fn ver_de(ui: &Ventana, est: &Est, gasto: i64) {
    let g = repo::gasto(&est.borrow().c, gasto);
    match g {
        Ok(g) if g.comprobantes.len() == 1 => abrir(ui, est, &g.comprobantes[0]),
        Ok(_) => acciones::abrir_gasto(ui, est, Some(gasto), None, None),
        Err(m) => notificaciones::error(ui, est, &m.to_string()),
    }
}

/// Abre el archivo con el programa del sistema.
fn abrir(ui: &Ventana, est: &Est, c: &Comprobante) {
    let ruta = est.borrow().carpeta.ruta(c);
    if !ruta.exists() {
        let m = format!("El archivo «{}» no está en este equipo.", c.nombre);
        return notificaciones::error(ui, est, &m);
    }
    let programa = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(programa).arg(&ruta).spawn() {
        // Esperarlo en otro hilo evita dejar un proceso zombi.
        Ok(mut p) => drop(std::thread::spawn(move || p.wait())),
        Err(e) => notificaciones::error(ui, est, &format!("No se pudo abrir el archivo: {e}")),
    }
}

pub fn guardar_copia(ui: &Ventana, est: &Est, i: i32) {
    let Some(c) = elegido(est, i) else { return };
    let Some(destino) = rfd::FileDialog::new()
        .set_title("Guardar una copia del comprobante")
        .set_file_name(&c.nombre)
        .save_file()
    else {
        return;
    };
    let origen = est.borrow().carpeta.ruta(&c);
    match std::fs::copy(origen, &destino) {
        Ok(_) => notificaciones::exito(ui, est, &format!("Guardado en {}", destino.display())),
        Err(e) => notificaciones::error(ui, est, &format!("No se pudo guardar la copia: {e}")),
    }
}

pub fn quitar(ui: &Ventana, est: &Est, i: i32) {
    {
        let v = &mut est.borrow_mut().comprobantes;
        if (i.max(0) as usize) < v.len() {
            v.remove(i.max(0) as usize);
        }
    }
    mostrar(ui, est);
}

// ---------- Pedirlo al pagar ----------

/// Abre el diálogo si la regla del pago lo pide y aún no tiene comprobante. Devuelve si lo abrió.
pub fn pedir_al_marcar(ui: &Ventana, est: &Est, id: i64) -> Result<bool, String> {
    let (g, regla) = {
        let e = est.borrow();
        let g = repo::gasto(&e.c, id).map_err(|x| x.to_string())?;
        let r = vistas::regla_de_pago(&e.c, &g)?;
        (g, r)
    };
    if regla == Regla::NoPedir || !g.comprobantes.is_empty() {
        return Ok(false);
    }
    preparar(ui, est, Vec::new());
    pedir(ui, est, Para::Pago(id), &g.concepto, regla);
    Ok(true)
}

pub fn pedir(ui: &Ventana, est: &Est, para: Para, concepto: &str, regla: Regla) {
    est.borrow_mut().comp_para = Some(para);
    let g = ui.global::<Comp>();
    g.set_concepto(s(concepto));
    g.set_obligatorio(regla == Regla::Obligatorio);
    g.set_visible(true);
}

pub fn cancelar(ui: &Ventana, est: &Est) {
    ui.global::<Comp>().set_visible(false);
    let para = est.borrow_mut().comp_para.take();
    // En el formulario, lo ya elegido sigue ahí.
    if matches!(para, Some(Para::Pago(_))) {
        preparar(ui, est, Vec::new());
    }
}

/// Sigue con el pago, con o sin archivos.
pub fn pagar(ui: &Ventana, est: &Est) {
    let g = ui.global::<Comp>();
    if g.get_cargando() {
        return;
    }
    g.set_visible(false);
    let para = est.borrow_mut().comp_para.take();
    let v = est.borrow().comprobantes.clone();
    let falta = g.get_obligatorio() && v.is_empty();
    match para {
        Some(Para::Pago(id)) => {
            acciones::pagar(ui, est, id, Some((v, falta)));
            preparar(ui, est, Vec::new());
        }
        Some(Para::Formulario) => {
            est.borrow_mut().comp_falta = Some(falta);
            acciones::guardar(ui, est);
        }
        None => {}
    }
}

// ---------- Reglas y espacio (Ajustes) ----------

/// Todo lo que puede tener su propia regla, con el nombre que se muestra.
fn ambitos(c: &Connection) -> Result<Vec<(Ambito, String)>, String> {
    let e = |x: sueldapp_almacen::Error| x.to_string();
    let mut v = Vec::new();
    for x in repo::listar_items(c, repo::Catalogo::Categorias).map_err(e)? {
        v.extend(x.id.map(|i| (Ambito::Categoria(i), format!("Categoría: {}", x.nombre))));
    }
    for x in repo::listar_deudas(c).map_err(e)? {
        v.extend(x.id.map(|i| (Ambito::Deuda(i), format!("Deuda: {}", x.nombre))));
    }
    for x in repo::listar_tarjetas(c).map_err(e)? {
        v.extend(x.id.map(|i| (Ambito::Tarjeta(i), format!("Tarjeta: {}", x.nombre))));
    }
    for x in repo::listar_recurrentes(c).map_err(e)? {
        v.extend(x.id.map(|i| (Ambito::Recurrente(i), format!("Suscripción: {}", x.nombre))));
    }
    Ok(v)
}

pub fn ajustes(ui: &Ventana, e: &mut Estado) -> Result<(), String> {
    let g = ui.global::<Comp>();
    let reglas = repo::listar_reglas(&e.c).map_err(|x| x.to_string())?;
    let general = reglas.iter().find(|x| x.0 == Ambito::General);
    g.set_general(general.map_or(0, |x| x.1 as i32));
    let (con, sin): (Vec<_>, Vec<_>) = ambitos(&e.c)?
        .into_iter()
        .partition(|(a, _)| reglas.iter().any(|r| r.0 == *a));
    g.set_excepciones(modelo(
        con.iter()
            .map(|(a, nombre)| ReglaFila {
                nombre: s(nombre),
                regla: reglas.iter().find(|r| r.0 == *a).map_or(0, |r| r.1 as i32),
            })
            .collect(),
    ));
    g.set_candidatos(textos(
        std::iter::once("Elige a qué aplicarla".to_string()).chain(sin.iter().map(|x| x.1.clone())),
    ));
    g.set_candidato(0);
    e.excepciones = con.into_iter().map(|x| x.0).collect();
    e.candidatos = sin.into_iter().map(|x| x.0).collect();

    let en_uso = repo::huellas_en_uso(&e.c).map_err(|x| x.to_string())?;
    let (_, sobra) = e.carpeta.sin_uso(&en_uso);
    g.set_espacio(s(format!(
        "{} · {} en total",
        match en_uso.len() {
            1 => "1 archivo".to_string(),
            n => format!("{n} archivos"),
        },
        texto_tamano(e.carpeta.ocupado())
    )));
    g.set_sin_uso(s(if sobra > 0 {
        texto_tamano(sobra)
    } else {
        String::new()
    }));
    Ok(())
}

fn cambiar_regla(ui: &Ventana, est: &Est, a: Option<Ambito>, r: Option<Regla>) {
    let Some(a) = a else { return };
    let r = repo::poner_regla(&est.borrow().c, a, r);
    if let Err(m) = r {
        notificaciones::error(ui, est, &m.to_string());
    }
    recargar(ui, est);
}

pub fn cambiar_general(ui: &Ventana, est: &Est, nivel: i32) {
    let r = Regla::de_numero(i64::from(nivel));
    cambiar_regla(ui, est, r.map(|_| Ambito::General), r);
}

pub fn cambiar_excepcion(ui: &Ventana, est: &Est, i: i32, nivel: i32) {
    let a = est.borrow().excepciones.get(i.max(0) as usize).copied();
    let r = Regla::de_numero(i64::from(nivel));
    cambiar_regla(ui, est, a.filter(|_| r.is_some()), r);
}

pub fn quitar_excepcion(ui: &Ventana, est: &Est, i: i32) {
    let a = est.borrow().excepciones.get(i.max(0) as usize).copied();
    cambiar_regla(ui, est, a, None);
}

/// Al elegir a qué aplicarla, la excepción nace obligatoria: es para lo que más se usa.
pub fn anadir_excepcion(ui: &Ventana, est: &Est, candidato: i32) {
    let a = usize::try_from(candidato - 1)
        .ok()
        .and_then(|i| est.borrow().candidatos.get(i).copied());
    cambiar_regla(ui, est, a, Some(Regla::Obligatorio));
}

fn confirmar(
    ui: &Ventana,
    est: &Est,
    (titulo, texto, boton): (&str, &str, &str),
    accion: impl FnOnce(&mut Estado) -> Result<String, String> + 'static,
) {
    {
        let mut e = est.borrow_mut();
        e.confirmar_exito = true;
        e.confirmar_sin_deshacer = true;
        e.confirmar = Some(Box::new(move |e: &mut Estado| {
            accion(e).map(|m| (m, Box::new(|_: &_| Ok(())) as Deshacer))
        }));
    }
    let c = ui.global::<Confirmar>();
    c.set_titulo(s(titulo));
    c.set_texto(s(texto));
    c.set_boton(s(boton));
    c.set_visible(true);
}

/// Los «Deshacer» pendientes cuentan con datos o archivos que ya no estarán.
fn olvidar_deshacer(ui: &Ventana, e: &mut Estado) {
    e.deshacer.clear();
    e.avisos.clear();
    ui.global::<App>().set_avisos(modelo(Vec::new()));
}

pub fn limpiar(ui: &Ventana, est: &Est) {
    let debil = ui.as_weak();
    confirmar(
        ui,
        est,
        (
            "¿Quitar los archivos sin uso?",
            "Son comprobantes que ya no están en ningún pago. No se pueden recuperar después.",
            "Quitar",
        ),
        move |e| {
            if let Some(ui) = debil.upgrade() {
                olvidar_deshacer(&ui, e);
            }
            let en_uso = repo::huellas_en_uso(&e.c).map_err(|x| x.to_string())?;
            let (rutas, total) = e.carpeta.sin_uso(&en_uso);
            for r in rutas {
                std::fs::remove_file(&r)
                    .map_err(|x| format!("No se pudo borrar {}: {x}", r.display()))?;
            }
            Ok(format!("Se liberaron {}.", texto_tamano(total)))
        },
    );
}

// ---------- Copia completa ----------

fn texto_archivos(r: &respaldo::Resumen) -> String {
    let n = match r.archivos {
        1 => "1 comprobante".to_string(),
        n => format!("{n} comprobantes"),
    };
    match r.faltan {
        0 => n,
        f => format!("{n}; {f} no se encontraron o están dañados"),
    }
}

pub fn guardar_respaldo(ui: &Ventana, est: &Est) {
    let Some(mut destino) = rfd::FileDialog::new()
        .set_title("Guardar copia completa")
        .add_filter("Copia de Sueldapp", &["zip"])
        .set_file_name(format!("sueldapp-copia-{}.zip", crate::estado::hoy_iso()))
        .save_file()
    else {
        return;
    };
    if destino.extension().is_none() {
        destino.set_extension("zip");
    }
    ui.global::<Comp>().set_ocupado(true);
    en_segundo_plano(ui.as_weak(), est.borrow().cola.clone(), move || {
        let r = respaldo::guardar(&sueldapp_almacen::ruta_por_defecto(), &destino);
        Resultado::Respaldo(r.map_err(|e| e.to_string()).map(|r| {
            format!(
                "Copia guardada en {} con {}.",
                destino.display(),
                texto_archivos(&r)
            )
        }))
    });
}

pub fn restaurar_respaldo(ui: &Ventana, est: &Est) {
    let Some(zip) = rfd::FileDialog::new()
        .set_title("Elige la copia completa")
        .add_filter("Copia de Sueldapp", &["zip"])
        .pick_file()
    else {
        return;
    };
    let debil = ui.as_weak();
    confirmar(
        ui,
        est,
        (
            "¿Restaurar esta copia?",
            "Reemplaza todos los datos actuales por los de la copia. Antes se guarda aparte la base \
             que tienes ahora.",
            "Restaurar",
        ),
        move |e| {
            if let Some(ui) = debil.upgrade() {
                ui.global::<Comp>().set_ocupado(true);
            }
            en_segundo_plano(debil, e.cola.clone(), move || {
                let r = respaldo::abrir(&zip, &sueldapp_almacen::ruta_por_defecto());
                Resultado::Restaurar(r.map_err(|e| e.to_string()))
            });
            Ok("Restaurando la copia…".into())
        },
    );
}

/// Segunda parte: guarda la base actual aparte y la reemplaza.
pub fn aplicar_restauracion(
    ui: &Ventana,
    est: &Est,
    base: &Path,
    r: &respaldo::Resumen,
) -> Result<String, String> {
    let ahora = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let anterior = sueldapp_almacen::ruta_por_defecto()
        .with_file_name(format!("sueldapp-antes-de-restaurar-{ahora}.sqlite3"));
    let hecho = {
        let e = &mut *est.borrow_mut();
        sueldapp_almacen::copiar_base(&e.c, &anterior)
            .and_then(|()| sueldapp_almacen::reemplazar_base(&mut e.c, base))
            .map_err(|x| x.to_string())
    };
    let _ = std::fs::remove_file(base);
    hecho?;
    acciones::cerrar_form(ui, est);
    let mut e = est.borrow_mut();
    olvidar_deshacer(ui, &mut e);
    e.visibles.clear();
    e.ingresos_visibles.clear();
    e.cursores.clear();
    e.inicios.clear();
    e.rango = None;
    e.meses_completos = None;
    e.miniaturas_pedidas.clear();
    Ok(format!(
        "Copia restaurada con {}. Tus datos anteriores están en {}",
        texto_archivos(r),
        anterior.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamanos_legibles() {
        assert_eq!(texto_tamano(0), "0 KB");
        assert_eq!(texto_tamano(1), "1 KB");
        assert_eq!(texto_tamano(820 * 1024), "820 KB");
        assert_eq!(texto_tamano(1024 * 1024 * 3 / 2), "1,5 MB");
    }

    #[test]
    fn miniatura_pequena_y_sin_error_si_la_imagen_esta_danada() {
        let base = std::env::temp_dir().join(format!("sueldapp-mini-{}.x", std::process::id()));
        let carpeta = Carpeta::de_base(&base);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(900, 1800)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let c = carpeta
            .guardar_lectura(&png.get_ref()[..], "a.png")
            .unwrap();
        crear_miniatura(&carpeta, &c);
        let m = image::image_dimensions(carpeta.miniatura(&c.huella)).unwrap();
        assert_eq!(m, (160, 320));
        let mala = carpeta
            .guardar_lectura(&png.get_ref()[..60], "b.png")
            .unwrap();
        crear_miniatura(&carpeta, &mala);
        assert!(!carpeta.miniatura(&mala.huella).exists());
        std::fs::remove_dir_all(base.with_extension("comprobantes")).unwrap();
    }
}
