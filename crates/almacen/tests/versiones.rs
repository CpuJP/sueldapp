//! Pruebas de cada versión publicada: abrir sin perder datos una base de la versión anterior.
//! El flujo Release exige una función `vX_Y_Z` para la versión que se publica.

use sueldapp_almacen::{abrir, repo};

/// Una base como la que dejó la 0.3.0: solo la primera migración, con datos inventados.
#[test]
fn v0_4_0_abre_una_base_de_la_0_3_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-versiones-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        c.execute_batch(include_str!("../migraciones/0001_inicial.sql"))
            .unwrap();
        c.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO meses (id, anio, mes, cerrado) VALUES (1, 2026, 10, 1);
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, origen)
             SELECT 1, 1, 'Internet', '12500.50', id, 'Hoja!A1' FROM estados LIMIT 1;",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let g = repo::gasto(&c, 1).unwrap();
    assert_eq!(g.concepto, "Internet");
    assert_eq!(g.monto.to_string(), "12500.50");
    assert_eq!(g.origen.as_deref(), Some("Hoja!A1"));
    assert_eq!(g.fecha_pago, None);
    assert!(repo::mes(&c, 1).unwrap().cerrado);

    // Se puede guardar una fecha, y volver a abrir no repite la migración.
    let mut g = g;
    g.fecha_pago = Some("2026-11-23".into());
    repo::guardar_gasto(&c, &g).unwrap();
    drop(c);
    let c = abrir(&ruta).unwrap();
    assert_eq!(
        repo::gasto(&c, 1).unwrap().fecha_pago.as_deref(),
        Some("2026-11-23")
    );
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Una base de la 0.4.0 ya tiene todas las migraciones: abrirla no cambia nada.
#[test]
fn v0_4_1_abre_una_base_de_la_0_4_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v041-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        c.execute_batch(include_str!("../migraciones/0001_inicial.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migraciones/0002_fecha_pago.sql"))
            .unwrap();
        c.execute_batch(
            "PRAGMA user_version = 2;
             INSERT INTO meses (id, anio, mes, cerrado) VALUES (1, 2026, 10, 0);
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, fecha_pago)
             SELECT 1, 1, 'Cuota', '100', id, '2026-11-23' FROM estados LIMIT 1;",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    assert_eq!(
        repo::gasto(&c, 1).unwrap().fecha_pago.as_deref(),
        Some("2026-11-23")
    );
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Crear una base nueva deja todas las migraciones aplicadas, y volver a abrirla no falla.
#[test]
fn v0_4_2_crea_y_reabre_una_base_nueva() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v042-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    for _ in 0..2 {
        let c = abrir(&ruta).unwrap();
        let version: i64 = c
            .query_row("PRAGMA user_version", [], |f| f.get(0))
            .unwrap();
        assert!(version >= 2);
        assert!(!repo::listar_estados(&c).unwrap().is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.5.0 solo cambia la interfaz: una base de la 0.4.2 abre sin migraciones nuevas ni cambios.
#[test]
fn v0_5_0_no_cambia_el_esquema_de_la_0_4_2() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v050-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    let esquema = |c: &rusqlite::Connection| -> Vec<String> {
        let mut s = c
            .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
            .unwrap();
        s.query_map([], |f| f.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let antes = {
        let c = abrir(&ruta).unwrap();
        esquema(&c)
    };
    let c = abrir(&ruta).unwrap();
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |f| f.get(0))
        .unwrap();
    assert!(version >= 2);
    assert_eq!(esquema(&c), antes);
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.5.1 añade el número de cuotas: una base de la 0.5.0 lo recibe vacío y conserva sus deudas.
#[test]
fn v0_5_1_agrega_el_numero_de_cuotas_a_una_base_de_la_0_5_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v051-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        c.execute_batch(include_str!("../migraciones/0001_inicial.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migraciones/0002_fecha_pago.sql"))
            .unwrap();
        c.execute_batch(
            "PRAGMA user_version = 2;
             INSERT INTO deudas (id, nombre, total) VALUES (1, 'Reloj', '1200');",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let mut d = repo::deuda(&c, 1).unwrap();
    assert_eq!((d.nombre.as_str(), d.cuotas), ("Reloj", None));
    d.cuotas = Some(12);
    repo::guardar_deuda(&c, &d).unwrap();
    drop(c);
    let c = abrir(&ruta).unwrap();
    assert_eq!(repo::deuda(&c, 1).unwrap().cuotas, Some(12));
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.6.0 añade el plan de la deuda: una base de la 0.5.1 lo recibe vacío y lo puede guardar.
#[test]
fn v0_6_0_agrega_el_plan_a_una_base_de_la_0_5_1() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v060-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 3;
             INSERT INTO deudas (id, nombre, total, cuotas) VALUES (1, 'Reloj', '1000000', 12);",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let mut d = repo::deuda(&c, 1).unwrap();
    assert_eq!(d.cuotas, Some(12));
    assert_eq!((d.interes, d.interes_anual, d.primera), (None, false, None));
    d.interes = Some(sueldapp_dominio::Decimal::from(2));
    d.primera = Some((2026, 11));
    repo::guardar_deuda(&c, &d).unwrap();
    drop(c);
    let c = abrir(&ruta).unwrap();
    let d = repo::deuda(&c, 1).unwrap();
    assert_eq!(d.primera, Some((2026, 11)));
    assert_eq!(d.plan().len(), 12);
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.7.0 añade las suscripciones: una base de la 0.6.0 conserva sus gastos, sin enlazar.
#[test]
fn v0_7_0_agrega_las_suscripciones_a_una_base_de_la_0_6_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v070-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 4;
             INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 11);
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id)
             SELECT 1, 1, 'Plan móvil', '45000', id FROM estados LIMIT 1;",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let mut g = repo::gasto(&c, 1).unwrap();
    assert_eq!((g.concepto.as_str(), g.recurrente_id), ("Plan móvil", None));
    assert!(repo::listar_recurrentes(&c).unwrap().is_empty());
    let r = repo::guardar_recurrente(
        &c,
        &sueldapp_dominio::Recurrente {
            id: None,
            nombre: "Plan móvil".into(),
            factura: true,
            monto: g.monto,
            dia_pago: Some(5),
            categoria_id: None,
            desde: (2026, 11),
            activa: true,
            notas: String::new(),
            generado: None,
        },
    )
    .unwrap();
    g.recurrente_id = r.id;
    repo::guardar_gasto(&c, &g).unwrap();
    drop(c);
    let c = abrir(&ruta).unwrap();
    assert_eq!(repo::gasto(&c, 1).unwrap().recurrente_id, r.id);
    assert_eq!(repo::listar_recurrentes(&c).unwrap(), [r]);
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.7.1 solo corrige el empaquetado: una base de la 0.7.0 abre sin cambios y con sus suscripciones.
#[test]
fn v0_7_1_no_cambia_el_esquema_de_la_0_7_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v071-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
            include_str!("../migraciones/0005_recurrentes.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 5;
             INSERT INTO recurrentes (id, nombre, monto, desde) VALUES (1, 'Plan móvil', '45000', '2026-11');",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |f| f.get(0))
        .unwrap();
    assert!(version >= 5);
    let r = repo::listar_recurrentes(&c).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(
        (r[0].nombre.as_str(), r[0].desde),
        ("Plan móvil", (2026, 11))
    );
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.8.0 añade los cargos: una base de la 0.7.1 conserva sus deudas, tarjetas y cuotas, sin cargos.
#[test]
fn v0_8_0_agrega_los_cargos_a_una_base_de_la_0_7_1() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v080-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
            include_str!("../migraciones/0005_recurrentes.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 5;
             INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
             INSERT INTO deudas (id, nombre, total) VALUES (1, 'Préstamo', '1200');
             INSERT INTO tarjetas (id, nombre) VALUES (1, 'Tarjeta Azul');
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, deuda_id)
             SELECT 1, 1, 'Cuota 1', '100', id, 1 FROM estados LIMIT 1;",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let g = repo::gasto(&c, 1).unwrap();
    assert!(g.cargos.is_zero() && g.deuda_id == Some(1));
    let mut d = repo::deuda(&c, 1).unwrap();
    assert!(d.cargos.is_empty() && repo::tarjeta(&c, 1).unwrap().cargos.is_empty());
    d.cargos.push(sueldapp_dominio::Cargo {
        tipo: sueldapp_dominio::TipoCargo::Seguro,
        nombre: "Vida".into(),
        monto: g.monto,
        cada: 1,
    });
    repo::guardar_deuda(&c, &d).unwrap();
    drop(c);
    let c = abrir(&ruta).unwrap();
    assert_eq!(repo::deuda(&c, 1).unwrap(), d);
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.9.0 añade los comprobantes: una base de la 0.8.0 conserva sus pagos, sin comprobantes ni reglas.
#[test]
fn v0_9_0_agrega_los_comprobantes_a_una_base_de_la_0_8_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v090-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
            include_str!("../migraciones/0005_recurrentes.sql"),
            include_str!("../migraciones/0006_cargos.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 6;
             INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, cargos)
             SELECT 1, 1, 'Cuota 1', '100', id, '5' FROM estados LIMIT 1;",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let g = repo::gasto(&c, 1).unwrap();
    assert_eq!(g.cargos.to_string(), "5");
    assert!(g.comprobantes.is_empty() && !g.falta_comprobante);
    assert!(repo::listar_reglas(&c).unwrap().is_empty());
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn v0_9_1_no_cambia_el_esquema_de_la_0_9_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v091-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
            include_str!("../migraciones/0005_recurrentes.sql"),
            include_str!("../migraciones/0006_cargos.sql"),
            include_str!("../migraciones/0007_comprobantes.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 7;
             INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, falta_comprobante)
             SELECT 1, 1, 'Arriendo', '100', id, 1 FROM estados LIMIT 1;
             INSERT INTO comprobantes (gasto_id, huella, nombre, tipo, tamano)
             VALUES (1, printf('%064d', 7), 'Recibo.pdf', 'pdf', 10);
             INSERT INTO reglas_comprobante (regla) VALUES (2);",
        )
        .unwrap();
    }

    let c = abrir(&ruta).unwrap();
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |f| f.get(0))
        .unwrap();
    assert!(version >= 7);
    let g = repo::gasto(&c, 1).unwrap();
    assert_eq!(g.comprobantes[0].nombre, "Recibo.pdf");
    assert!(g.falta_comprobante);
    assert_eq!(repo::listar_reglas(&c).unwrap().len(), 1);
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.9.2 solo cambia la interfaz: volver a abrir una base de la 0.9.1 no la toca.
#[test]
fn v0_9_2_no_cambia_una_base_de_la_0_9_1() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v092-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    let leer = |c: &rusqlite::Connection| {
        let version: i64 = c
            .query_row("PRAGMA user_version", [], |f| f.get(0))
            .unwrap();
        (version, repo::gasto(c, 1).unwrap())
    };
    let c = abrir(&ruta).unwrap();
    c.execute_batch(
        "INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
         INSERT INTO gastos (id, mes_id, concepto, monto, estado_id)
         SELECT 1, 1, 'Arriendo', '100', id FROM estados LIMIT 1;
         INSERT INTO comprobantes (gasto_id, huella, nombre, tipo, tamano)
         VALUES (1, printf('%064d', 7), 'Recibo.pdf', 'pdf', 10);",
    )
    .unwrap();
    let antes = leer(&c);
    drop(c);
    assert_eq!(leer(&abrir(&ruta).unwrap()), antes);
    assert_eq!(antes.1.comprobantes.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// El saldo ya anotado se queda como estaba; solo lo bajan los pagos que vengan después.
#[test]
fn v0_10_0_conserva_el_saldo_de_las_tarjetas_de_la_0_9_2() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v0100-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        for sql in [
            include_str!("../migraciones/0001_inicial.sql"),
            include_str!("../migraciones/0002_fecha_pago.sql"),
            include_str!("../migraciones/0003_cuotas_deuda.sql"),
            include_str!("../migraciones/0004_plan_deuda.sql"),
            include_str!("../migraciones/0005_recurrentes.sql"),
            include_str!("../migraciones/0006_cargos.sql"),
            include_str!("../migraciones/0007_comprobantes.sql"),
        ] {
            c.execute_batch(sql).unwrap();
        }
        c.execute_batch(
            "PRAGMA user_version = 7;
             INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
             INSERT INTO tarjetas (id, nombre, cupo, saldo) VALUES (1, 'Azul', '2000', '900.5');
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, tarjeta_id)
             SELECT 1, 1, 'Pago', '300.25', id, 1 FROM estados WHERE cuenta_pagado LIMIT 1;
             INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, tarjeta_id)
             SELECT 2, 1, 'Pago', '100.1', id, 1 FROM estados WHERE NOT cuenta_pagado LIMIT 1;",
        )
        .unwrap();
    }
    let saldo = |c: &rusqlite::Connection| {
        let t = repo::tarjeta(c, 1).unwrap();
        assert_eq!(t.saldo_fecha, None);
        t.saldo.unwrap().normalize().to_string()
    };
    let c = abrir(&ruta).unwrap();
    assert_eq!(saldo(&c), "900.5");
    c.execute_batch("UPDATE gastos SET estado_id = (SELECT estado_id FROM gastos WHERE id = 1)")
        .unwrap();
    assert_eq!(saldo(&c), "800.4");
    // Abrirla otra vez no vuelve a contar los pagos.
    drop(c);
    assert_eq!(saldo(&abrir(&ruta).unwrap()), "800.4");
    let _ = std::fs::remove_dir_all(&dir);
}

/// La 0.10.1 no toca la base: volver a abrir una de la 0.10.0 conserva el saldo y su fecha.
#[test]
fn v0_10_1_no_cambia_una_base_de_la_0_10_0() {
    let dir = std::env::temp_dir().join(format!("sueldapp-v0101-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("base.sqlite3");
    let _ = std::fs::remove_file(&ruta);
    let leer = |c: &rusqlite::Connection| {
        let version: i64 = c
            .query_row("PRAGMA user_version", [], |f| f.get(0))
            .unwrap();
        (version, repo::tarjeta(c, 1).unwrap())
    };
    let c = abrir(&ruta).unwrap();
    c.execute_batch(
        "INSERT INTO meses (id, anio, mes) VALUES (1, 2026, 12);
         INSERT INTO tarjetas (id, nombre, saldo, pagado_base, saldo_fecha)
         VALUES (1, 'Azul', '900', '0', '2026-12-01');
         INSERT INTO gastos (id, mes_id, concepto, monto, estado_id, tarjeta_id)
         SELECT 1, 1, 'Pago', '300', id, 1 FROM estados WHERE cuenta_pagado LIMIT 1;",
    )
    .unwrap();
    let antes = leer(&c);
    drop(c);
    assert_eq!(leer(&abrir(&ruta).unwrap()), antes);
    assert_eq!(antes.1.saldo.unwrap().to_string(), "600");
    let _ = std::fs::remove_dir_all(&dir);
}
