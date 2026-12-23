//! Persistencia SQLite: apertura, migraciones versionadas y repositorios.

pub mod archivos;
pub mod repo;

pub use rusqlite::Connection;
use std::path::Path;

/// Migraciones en orden. `PRAGMA user_version` guarda cuántas se aplicaron.
/// Nunca edites una migración ya publicada: añade una nueva al final.
const MIGRACIONES: &[&str] = &[
    include_str!("../migraciones/0001_inicial.sql"),
    include_str!("../migraciones/0002_fecha_pago.sql"),
    include_str!("../migraciones/0003_cuotas_deuda.sql"),
    include_str!("../migraciones/0004_plan_deuda.sql"),
    include_str!("../migraciones/0005_recurrentes.sql"),
    include_str!("../migraciones/0006_cargos.sql"),
    include_str!("../migraciones/0007_comprobantes.sql"),
    include_str!("../migraciones/0008_saldo_tarjeta.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Validacion(String),
    #[error("No se encontró el registro.")]
    NoEncontrado,
    #[error("Error de la base de datos: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

impl From<sueldapp_dominio::Invalido> for Error {
    fn from(e: sueldapp_dominio::Invalido) -> Self {
        Error::Validacion(e.0)
    }
}

pub type Resultado<T> = Result<T, Error>;

/// Ruta de la base: `SUELDAPP_DB`, o la carpeta de datos del usuario + `sueldapp/sueldapp.sqlite3`:
/// Linux `~/.local/share` (o `$XDG_DATA_HOME`), Windows `%APPDATA%`, macOS `~/Library/Application Support`.
pub fn ruta_por_defecto() -> std::path::PathBuf {
    if let Some(r) = std::env::var_os("SUELDAPP_DB") {
        return r.into();
    }
    let datos = if cfg!(windows) {
        // %APPDATA% (C:\Users\<usuario>\AppData\Roaming)
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(|h| std::path::Path::new(&h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share"))
            })
    }
    .unwrap_or_else(|| std::path::PathBuf::from("."));
    datos.join("sueldapp").join("sueldapp.sqlite3")
}

/// Abre (o crea) la base en `ruta` y aplica las migraciones pendientes.
pub fn abrir(ruta: &Path) -> Resultado<Connection> {
    if let Some(dir) = ruta.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::Validacion(format!("No se pudo crear {}: {e}", dir.display())))?;
    }
    let c = Connection::open(ruta)?;
    // WAL: un cierre inesperado no pierde transacciones confirmadas.
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    preparar(c)
}

/// Copia coherente de la base en un archivo nuevo, aunque la app esté abierta.
pub fn copiar_base(c: &Connection, destino: &Path) -> Resultado<()> {
    c.execute("VACUUM INTO ?1", [destino.to_string_lossy()])?;
    Ok(())
}

/// Abre una base traída de otro lado: comprueba que esté sana y que esta versión la entienda.
pub fn abrir_copia(ruta: &Path) -> Resultado<Connection> {
    let mal = || Error::Validacion("La copia está dañada: no se cambió nada.".into());
    let c = Connection::open(ruta)?;
    let estado: String = c
        .query_row("PRAGMA integrity_check", [], |f| f.get(0))
        .map_err(|_| mal())?;
    if estado != "ok" {
        return Err(mal());
    }
    let version: i64 = c.query_row("PRAGMA user_version", [], |f| f.get(0))?;
    if version > MIGRACIONES.len() as i64 {
        return Err(Error::Validacion(
            "La copia es de una versión más nueva de Sueldapp. Actualiza la app primero.".into(),
        ));
    }
    if version == 0 {
        return Err(mal());
    }
    preparar(c)
}

/// Reemplaza todos los datos de `c` por los de `origen` sin cerrar la conexión.
pub fn reemplazar_base(c: &mut Connection, origen: &Path) -> Resultado<()> {
    let nueva = abrir_copia(origen)?;
    let copia = rusqlite::backup::Backup::new(&nueva, c)?;
    copia.run_to_completion(1000, std::time::Duration::ZERO, None)?;
    Ok(())
}

/// Base en memoria (pruebas).
pub fn abrir_memoria() -> Resultado<Connection> {
    preparar(Connection::open_in_memory()?)
}

fn preparar(mut c: Connection) -> Resultado<Connection> {
    c.pragma_update(None, "foreign_keys", "ON")?;
    migrar(&mut c)?;
    repo::completar_saldos(&c)?;
    Ok(c)
}

fn migrar(c: &mut Connection) -> Resultado<()> {
    let aplicadas: i64 = c.query_row("PRAGMA user_version", [], |f| f.get(0))?;
    for (i, sql) in (0i64..).zip(MIGRACIONES).skip(aplicadas.max(0) as usize) {
        let tx = c.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migra_una_sola_vez() {
        let dir = std::env::temp_dir().join(format!("sueldapp-test-{}", std::process::id()));
        let ruta = dir.join("prueba.sqlite3");
        let _ = std::fs::remove_file(&ruta);
        drop(abrir(&ruta).unwrap());
        let c = abrir(&ruta).unwrap();
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM estados", [], |f| f.get(0))
            .unwrap();
        assert_eq!(n, 5);
        drop(c);
        let _ = std::fs::remove_dir_all(dir);
    }
}
