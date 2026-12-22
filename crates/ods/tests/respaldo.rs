//! Copia completa: guardar, restaurar y no perder nada si algo falla.

use std::path::Path;
use sueldapp_almacen::archivos::Carpeta;
use sueldapp_almacen::repo;
use sueldapp_dominio::Mes;
use sueldapp_ods::respaldo::{self, Resumen};

fn conceptos(c: &sueldapp_almacen::Connection) -> Vec<(String, usize)> {
    repo::todos_gastos(c)
        .unwrap()
        .into_iter()
        .map(|g| (g.concepto, g.comprobantes.len()))
        .collect()
}

fn base(ruta: &Path, concepto: &str, archivos: &[&[u8]]) -> sueldapp_almacen::Connection {
    let c = sueldapp_almacen::abrir(ruta).unwrap();
    let mes = Mes {
        id: None,
        anio: 2026,
        mes: 12,
        cerrado: false,
    };
    let mes = repo::guardar_mes(&c, &mes).unwrap().id.unwrap();
    c.execute(
        "INSERT INTO gastos (id, mes_id, concepto, monto, estado_id) SELECT 1, ?1, ?2, '100', id FROM estados LIMIT 1",
        rusqlite::params![mes, concepto],
    )
    .unwrap();
    let v: Vec<_> = archivos
        .iter()
        .map(|a| Carpeta::de_base(ruta).guardar_lectura(*a, "f.pdf").unwrap())
        .collect();
    repo::poner_comprobantes(&c, 1, &v).unwrap();
    c
}

#[test]
fn guardar_y_restaurar_en_otro_equipo() {
    let dir = std::env::temp_dir().join(format!("sueldapp-respaldo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (uno, dos, zip) = (
        dir.join("a.sqlite3"),
        dir.join("b.sqlite3"),
        dir.join("copia.zip"),
    );

    // La base de origen sigue abierta mientras se copia.
    let origen = base(&uno, "Arriendo", &[b"%PDF-uno", b"%PDF-dos"]);
    let perdido = repo::gasto(&origen, 1).unwrap().comprobantes[1].clone();
    std::fs::remove_file(Carpeta::de_base(&uno).ruta(&perdido)).unwrap();
    let r = respaldo::guardar(&uno, &zip).unwrap();
    assert_eq!(
        r,
        Resumen {
            archivos: 1,
            faltan: 1
        }
    );

    let mut destino = base(&dos, "Otro dato", &[]);
    let (lista, r) = respaldo::abrir(&zip, &dos).unwrap();
    assert_eq!(
        r,
        Resumen {
            archivos: 1,
            faltan: 1
        }
    );
    // Hasta aquí no se ha cambiado nada.
    assert_eq!(conceptos(&destino), [("Otro dato".to_string(), 0)]);
    sueldapp_almacen::reemplazar_base(&mut destino, &lista).unwrap();
    assert_eq!(conceptos(&destino), [("Arriendo".to_string(), 2)]);
    let traido = &repo::gasto(&destino, 1).unwrap().comprobantes[0];
    let ruta = Carpeta::de_base(&dos).ruta(traido);
    assert_eq!(std::fs::read(ruta).unwrap(), b"%PDF-uno");
    // Sigue sirviendo después de cerrar y volver a abrir.
    drop(destino);
    let destino = sueldapp_almacen::abrir(&dos).unwrap();
    assert_eq!(conceptos(&destino).len(), 1);

    // Un archivo cualquiera o una base más nueva se rechazan con un mensaje claro.
    let otro = dir.join("otro.zip");
    std::fs::write(&otro, "hola").unwrap();
    let mal = |z: &Path| respaldo::abrir(z, &dos).unwrap_err().to_string();
    assert_eq!(
        mal(&otro),
        "Este archivo no es una copia completa de Sueldapp."
    );
    origen.pragma_update(None, "user_version", 999).unwrap();
    // Guardar también abre la base, así que el .zip se arma a mano.
    let nueva = dir.join("nueva.sqlite3");
    sueldapp_almacen::copiar_base(&origen, &nueva).unwrap();
    let texto = sueldapp_almacen::abrir_copia(&nueva)
        .unwrap_err()
        .to_string();
    assert!(texto.contains("más nueva"), "{texto}");
    // No quedan temporales.
    let restos = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|x| x.file_name().to_string_lossy().contains("parcial"))
        .count();
    assert_eq!(restos, 0);
    drop((origen, destino));
    let _ = std::fs::remove_dir_all(&dir);
}
