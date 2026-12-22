//! Copia completa en un `.zip`: la base y los comprobantes en uso.

use crate::Error;
use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use sueldapp_almacen::archivos::Carpeta;
use sueldapp_almacen::{repo, Connection};
use sueldapp_dominio::comprobantes::Comprobante;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const BASE: &str = "sueldapp.sqlite3";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resumen {
    pub archivos: usize,
    /// Comprobantes anotados cuyo archivo no está o está dañado.
    pub faltan: usize,
}

fn entrada(c: &Comprobante) -> String {
    format!("comprobantes/{}.{}", c.huella, c.tipo.clave())
}

/// Un comprobante por huella: el mismo archivo puede estar en varios pagos.
fn en_uso(c: &Connection) -> Result<Vec<Comprobante>, Error> {
    let mut vistos = HashSet::new();
    Ok(repo::todos_gastos(c)?
        .into_iter()
        .flat_map(|g| g.comprobantes)
        .filter(|x| vistos.insert(x.huella.clone()))
        .collect())
}

/// Guarda la copia. Usa su propia conexión, así que puede ir en otro hilo.
pub fn guardar(ruta_base: &Path, destino: &Path) -> Result<Resumen, Error> {
    let parcial = destino.with_extension("zip.parcial");
    let base = destino.with_extension("base.parcial");
    let r = escribir(ruta_base, &parcial, &base);
    let _ = std::fs::remove_file(&base);
    match r {
        Ok(r) => {
            std::fs::rename(&parcial, destino)?;
            Ok(r)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&parcial);
            Err(e)
        }
    }
}

fn escribir(ruta_base: &Path, zip: &Path, base: &Path) -> Result<Resumen, Error> {
    let _ = std::fs::remove_file(base);
    sueldapp_almacen::copiar_base(&sueldapp_almacen::abrir(ruta_base)?, base)?;
    let carpeta = Carpeta::de_base(ruta_base);
    let mut z = ZipWriter::new(File::create(zip)?);
    z.start_file(BASE, SimpleFileOptions::default())?;
    std::io::copy(&mut File::open(base)?, &mut z)?;
    let mut r = Resumen::default();
    // PDF e imágenes ya vienen comprimidos: comprimir de nuevo solo gasta tiempo.
    let tal_cual = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for c in en_uso(&sueldapp_almacen::abrir(base)?)? {
        match File::open(carpeta.ruta(&c)) {
            Ok(mut f) => {
                z.start_file(entrada(&c), tal_cual)?;
                std::io::copy(&mut f, &mut z)?;
                r.archivos += 1;
            }
            Err(_) => r.faltan += 1,
        }
    }
    z.finish()?.sync_all()?;
    Ok(r)
}

/// Primera parte de restaurar, sin tocar los datos actuales: comprueba la copia y trae sus archivos.
/// Devuelve la base lista para `sueldapp_almacen::reemplazar_base`.
pub fn abrir(zip: &Path, ruta_base: &Path) -> Result<(PathBuf, Resumen), Error> {
    let base = ruta_base.with_extension("restaurar.sqlite3");
    let _ = std::fs::remove_file(&base);
    match extraer(zip, ruta_base, &base) {
        Ok(r) => Ok((base, r)),
        Err(e) => {
            let _ = std::fs::remove_file(&base);
            Err(e)
        }
    }
}

fn extraer(zip: &Path, ruta_base: &Path, base: &Path) -> Result<Resumen, Error> {
    let no_es = || Error::Formato("Este archivo no es una copia completa de Sueldapp.".into());
    let mut z = ZipArchive::new(File::open(zip)?).map_err(|_| no_es())?;
    std::io::copy(
        &mut z.by_name(BASE).map_err(|_| no_es())?,
        &mut File::create(base)?,
    )?;
    let c = sueldapp_almacen::abrir_copia(base)?;
    let carpeta = Carpeta::de_base(ruta_base);
    let mut r = Resumen::default();
    // Solo se buscan los nombres que la base espera: nada más del .zip llega al disco.
    for x in en_uso(&c)? {
        let traido = z
            .by_name(&entrada(&x))
            .ok()
            .and_then(|f| carpeta.guardar_lectura(f, &x.nombre).ok());
        if traido.is_some_and(|t| t.huella == x.huella) {
            r.archivos += 1;
        } else {
            r.faltan += 1;
        }
    }
    Ok(r)
}
