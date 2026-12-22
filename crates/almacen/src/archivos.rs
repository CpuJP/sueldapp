//! Carpeta de comprobantes: cada archivo se guarda una sola vez, con el nombre de su SHA-256.

use crate::{Error, Resultado};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use sueldapp_dominio::comprobantes::{huella_valida, Comprobante, TipoArchivo};

/// Por archivo. Una factura o foto normal ocupa mucho menos.
pub const MAX_MB: u64 = 25;
const MAX: u64 = MAX_MB * 1024 * 1024;
const BLOQUE: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Carpeta(PathBuf);

fn io(que: &str, e: std::io::Error) -> Error {
    Error::Validacion(format!("{que}: {e}"))
}

impl Carpeta {
    /// La de una base: `sueldapp.sqlite3` usa `sueldapp.comprobantes`.
    pub fn de_base(ruta_base: &Path) -> Carpeta {
        Carpeta(ruta_base.with_extension("comprobantes"))
    }

    pub fn ruta(&self, c: &Comprobante) -> PathBuf {
        // Subcarpetas de dos letras: ningún directorio crece demasiado.
        let grupo = c.huella.get(..2).unwrap_or("00");
        self.0
            .join(grupo)
            .join(format!("{}.{}", c.huella, c.tipo.clave()))
    }

    pub fn miniatura(&self, huella: &str) -> PathBuf {
        self.0.join("miniaturas").join(format!("{huella}.png"))
    }

    /// Copia un archivo a la carpeta. El original no se toca.
    pub fn guardar(&self, origen: &Path) -> Resultado<Comprobante> {
        let nombre = origen
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "comprobante".into());
        let f = File::open(origen).map_err(|e| io(&format!("No se pudo abrir «{nombre}»"), e))?;
        // Avisar antes de copiar nada; el límite se vuelve a comprobar al leer.
        if f.metadata().is_ok_and(|m| m.len() > MAX) {
            return Err(muy_grande(&nombre));
        }
        self.guardar_lectura(f, &nombre)
    }

    /// Copia por bloques: la memoria no depende del tamaño. Escribe en un temporal y lo renombra al
    /// final, así que un archivo con su nombre definitivo siempre está completo.
    pub fn guardar_lectura(&self, mut r: impl Read, nombre: &str) -> Resultado<Comprobante> {
        static SIGUIENTE: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(&self.0)
            .map_err(|e| io("No se pudo crear la carpeta de comprobantes", e))?;
        let temporal = self.0.join(format!(
            "tmp-{}-{}",
            std::process::id(),
            SIGUIENTE.fetch_add(1, Ordering::Relaxed)
        ));
        let r = self.copiar(&mut r, nombre, &temporal);
        if r.is_err() {
            let _ = fs::remove_file(&temporal);
        }
        r
    }

    fn copiar(&self, r: &mut impl Read, nombre: &str, temporal: &Path) -> Resultado<Comprobante> {
        let fallo = |e| io(&format!("No se pudo guardar «{nombre}»"), e);
        let mut salida = File::create(temporal).map_err(fallo)?;
        let mut bloque = vec![0u8; BLOQUE];
        let (mut suma, mut tamano) = (Sha256::new(), 0u64);
        let mut inicio: Vec<u8> = Vec::with_capacity(12);
        loop {
            let n = match r.read(&mut bloque) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(io(&format!("No se pudo leer «{nombre}»"), e)),
            };
            let leido = &bloque[..n];
            inicio.extend(leido.iter().take(12 - inicio.len()));
            tamano += n as u64;
            if tamano > MAX {
                return Err(muy_grande(nombre));
            }
            suma.update(leido);
            salida.write_all(leido).map_err(fallo)?;
        }
        let tipo = TipoArchivo::detectar(&inicio).ok_or_else(|| {
            Error::Validacion(format!(
                "«{nombre}» no es un PDF ni una imagen PNG, JPG o WebP."
            ))
        })?;
        salida.sync_all().map_err(fallo)?;
        drop(salida);
        let c = Comprobante {
            huella: suma.finalize().iter().map(|b| format!("{b:02x}")).collect(),
            nombre: nombre.to_string(),
            tipo,
            tamano,
        };
        let destino = self.ruta(&c);
        if let Some(d) = destino.parent() {
            fs::create_dir_all(d).map_err(fallo)?;
        }
        // Si ya estaba, es el mismo contenido (y si estaba dañado, queda reparado).
        if let Err(e) = fs::rename(temporal, &destino) {
            // En Windows no se puede reemplazar un archivo abierto; si ya estaba, es el mismo.
            if !destino.exists() {
                return Err(fallo(e));
            }
            let _ = fs::remove_file(temporal);
        }
        Ok(c)
    }

    /// Archivos que ningún pago usa, con lo que ocupan. Incluye temporales de una carga interrumpida.
    pub fn sin_uso(&self, en_uso: &HashSet<String>) -> (Vec<PathBuf>, u64) {
        let (mut rutas, mut total) = (Vec::new(), 0);
        self.recorrer(|ruta, tamano| {
            let huella = ruta.file_stem().and_then(|x| x.to_str()).unwrap_or("");
            // Lo que no tiene nombre de comprobante no es nuestro: no se toca.
            let nuestro = huella_valida(huella) || huella.starts_with("tmp-");
            if nuestro && !en_uso.contains(huella) {
                rutas.push(ruta);
                total += tamano;
            }
        });
        (rutas, total)
    }

    /// Lo que ocupa toda la carpeta.
    pub fn ocupado(&self) -> u64 {
        let mut total = 0;
        self.recorrer(|_, tamano| total += tamano);
        total
    }

    fn recorrer(&self, mut f: impl FnMut(PathBuf, u64)) {
        let hijos = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten();
        for x in hijos(&self.0) {
            match x.metadata() {
                Ok(m) if m.is_file() => f(x.path(), m.len()),
                Ok(m) if m.is_dir() => {
                    for y in hijos(&x.path()) {
                        if let Ok(m) = y.metadata() {
                            if m.is_file() {
                                f(y.path(), m.len());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn muy_grande(nombre: &str) -> Error {
    Error::Validacion(format!("«{nombre}» pesa más de {MAX_MB} MB."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpeta(nombre: &str) -> Carpeta {
        let d = std::env::temp_dir().join(format!("sueldapp-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        Carpeta(d)
    }

    #[test]
    fn guarda_una_vez_y_reconoce_lo_que_sobra() {
        let c = carpeta("archivos");
        // Más de un bloque, para probar la copia por partes.
        let datos = [b"%PDF-1.7\n".to_vec(), vec![7; BLOQUE * 2 + 5]].concat();
        let a = c.guardar_lectura(&datos[..], "Factura.pdf").unwrap();
        let b = c.guardar_lectura(&datos[..], "otra.pdf").unwrap();
        assert_eq!((&a.huella, a.tamano), (&b.huella, datos.len() as u64));
        assert!(huella_valida(&a.huella));
        assert_eq!(fs::read(c.ruta(&a)).unwrap(), datos);
        assert_eq!(c.ocupado(), a.tamano);

        // Un archivo ajeno en la carpeta no se ofrece para borrar.
        fs::write(c.0.join("notas.txt"), "mío").unwrap();
        assert!(c.sin_uso(&HashSet::from([a.huella.clone()])).0.is_empty());
        assert_eq!(c.sin_uso(&HashSet::new()), (vec![c.ruta(&a)], a.tamano));
        fs::remove_dir_all(&c.0).unwrap();
    }

    #[test]
    fn rechaza_sin_dejar_restos() {
        let c = carpeta("rechazos");
        let mal = |r: Resultado<Comprobante>| r.unwrap_err().to_string();
        let texto = mal(c.guardar_lectura(&b"hola"[..], "foto.png"));
        assert_eq!(
            texto,
            "«foto.png» no es un PDF ni una imagen PNG, JPG o WebP."
        );
        // Un flujo sin fin se corta en el límite.
        let sin_fin = (&b"%PDF-"[..]).chain(std::io::repeat(0));
        assert_eq!(
            mal(c.guardar_lectura(sin_fin, "x.pdf")),
            "«x.pdf» pesa más de 25 MB."
        );
        assert!(mal(c.guardar(Path::new("/no/existe.pdf"))).starts_with("No se pudo abrir"));
        assert_eq!(c.ocupado(), 0);
        fs::remove_dir_all(&c.0).unwrap();
    }
}
