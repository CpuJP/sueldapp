//! Exportar a .ods y volver a importar en una base vacía conserva todo (SC-007).

use std::io::Cursor;
use std::str::FromStr;
use sueldapp_almacen::repo;
use sueldapp_dominio::comprobantes::{Ambito, Comprobante, Regla, TipoArchivo};
use sueldapp_dominio::{
    Cargo, Decimal, Deuda, Gasto, Ingreso, Mes, Recurrente, Tarjeta, TipoCargo,
};
use sueldapp_ods::escritura::{escribir_ods, tablas};
use sueldapp_ods::importar::importar_bytes;

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn cargo(tipo: TipoCargo, nombre: &str, monto: &str, cada: u32) -> Cargo {
    Cargo {
        tipo,
        nombre: nombre.into(),
        monto: d(monto),
        cada,
    }
}

fn base_con_datos() -> sueldapp_almacen::Connection {
    let c = sueldapp_almacen::abrir_memoria().unwrap();
    let m = repo::guardar_mes(
        &c,
        &Mes {
            id: None,
            anio: 2026,
            mes: 10,
            cerrado: true,
        },
    )
    .unwrap()
    .id
    .unwrap();
    let deuda = repo::guardar_deuda(
        &c,
        &Deuda {
            id: None,
            nombre: "PC, \"gamer\" & <cosas>".into(),
            total: Some(d("4200000")),
            ajuste: d("0.68"),
            saldada: false,
            notas: "línea 1\nlínea 2".into(),
            origen: Some("Nómina!A8".into()),
            cuotas: Some(12),
            interes: Some(d("2.1")),
            interes_anual: false,
            primera: Some((2026, 11)),
            cargos: vec![cargo(TipoCargo::Seguro, "Vida & <hogar>", "8000.5", 1)],
        },
    )
    .unwrap()
    .id;
    let tarjeta = repo::guardar_tarjeta(
        &c,
        &Tarjeta {
            id: None,
            nombre: "Tarjeta Azul".into(),
            cupo: Some(d("5000000")),
            saldo: Some(d("900000")),
            saldo_fecha: Some("2026-10-01".into()),
            dia_corte: Some(15),
            dia_pago: None,
            origen: None,
            cargos: vec![
                cargo(TipoCargo::Manejo, "Cuota de manejo", "25000", 3),
                cargo(TipoCargo::Comision, "Avance", "6900", 0),
                cargo(TipoCargo::Comision, "Retiro", "7000", 0),
            ],
        },
    )
    .unwrap()
    .id;
    let plan = repo::guardar_recurrente(
        &c,
        &Recurrente {
            id: None,
            nombre: "Plan móvil".into(),
            factura: true,
            monto: d("45000.5"),
            dia_pago: Some(5),
            categoria_id: Some(3),
            desde: (2026, 10),
            activa: false,
            notas: "línea".into(),
            generado: Some((2026, 11)),
        },
    )
    .unwrap()
    .id;
    for (i, (concepto, monto, estado)) in [
        ("Cuota 1 - Portátil", "350000.84", 1),
        ("Internet", "12500", 2),
        ("Donde Ana's", "31750.5", 5),
    ]
    .into_iter()
    .enumerate()
    {
        repo::guardar_gasto(
            &c,
            &Gasto {
                id: None,
                mes_id: m,
                concepto: concepto.into(),
                monto: d(monto),
                estado_id: estado,
                categoria_id: Some(3),
                deuda_id: if i == 0 { deuda } else { None },
                tarjeta_id: if i == 1 { tarjeta } else { None },
                desglose: Some("=12500+0".into()),
                nota: String::new(),
                fuera_de_bloque: i == 2,
                orden: i as i64,
                origen: None,
                fecha_pago: (i == 0).then(|| "2026-11-23".to_string()),
                recurrente_id: if i == 1 { plan } else { None },
                cargos: if i == 1 { d("0.5") } else { d("0") },
                comprobantes: if i == 0 {
                    vec![Comprobante {
                        huella: "0f".repeat(32),
                        nombre: "Factura <1> & recibo.pdf".into(),
                        tipo: TipoArchivo::Pdf,
                        tamano: 20_480,
                    }]
                } else {
                    vec![]
                },
                falta_comprobante: i == 2,
            },
        )
        .unwrap();
    }
    repo::guardar_ingreso(
        &c,
        &Ingreso {
            id: None,
            mes_id: m,
            fuente_id: 1,
            monto: d("3200000"),
            desglose: None,
            nota: String::new(),
            origen: None,
        },
    )
    .unwrap();
    c
}

#[test]
fn exportar_e_importar_conserva_todo() {
    let original = base_con_datos();
    repo::poner_regla(&original, Ambito::General, Some(Regla::Opcional)).unwrap();
    repo::poner_regla(&original, Ambito::Categoria(3), Some(Regla::Obligatorio)).unwrap();
    let mut bytes = Cursor::new(Vec::new());
    escribir_ods(&tablas(&original).unwrap(), &mut bytes).unwrap();

    let mut nueva = sueldapp_almacen::abrir_memoria().unwrap();
    let inf = importar_bytes(&mut nueva, "export.ods", bytes.get_ref(), false).unwrap();
    assert!(inf.ok, "{}", inf.resumen());
    assert!(inf.conciliacion.comparados > 0);
    assert!(repo::todos_gastos(&nueva)
        .unwrap()
        .iter()
        .any(|g| g.fecha_pago.as_deref() == Some("2026-11-23")));
    assert!(repo::listar_deudas(&nueva)
        .unwrap()
        .iter()
        .any(|d| d.cuotas == Some(12)
            && d.interes == Some(rust_decimal::Decimal::new(21, 1))
            && d.primera == Some((2026, 11))));
    assert_eq!(
        repo::todos_gastos(&nueva).unwrap(),
        repo::todos_gastos(&original).unwrap()
    );
    assert_eq!(
        repo::todos_ingresos(&nueva).unwrap(),
        repo::todos_ingresos(&original).unwrap()
    );
    assert_eq!(
        repo::listar_deudas(&nueva).unwrap(),
        repo::listar_deudas(&original).unwrap()
    );
    assert!(repo::todos_gastos(&nueva)
        .unwrap()
        .iter()
        .any(|g| g.comprobantes.len() == 1));
    assert_eq!(repo::listar_reglas(&nueva).unwrap().len(), 2);
    assert_eq!(
        repo::listar_reglas(&nueva).unwrap(),
        repo::listar_reglas(&original).unwrap()
    );
    assert_eq!(repo::listar_recurrentes(&original).unwrap().len(), 1);
    assert_eq!(
        repo::listar_recurrentes(&nueva).unwrap(),
        repo::listar_recurrentes(&original).unwrap()
    );
    assert_eq!(
        repo::listar_tarjetas(&nueva).unwrap(),
        repo::listar_tarjetas(&original).unwrap()
    );
    assert_eq!(
        repo::listar_estados(&nueva).unwrap(),
        repo::listar_estados(&original).unwrap()
    );
    assert_eq!(
        repo::listar_meses(&nueva).unwrap(),
        repo::listar_meses(&original).unwrap()
    );
}

/// Una exportación de la 0.6.0 no trae las hojas de suscripciones, cargos y comprobantes ni sus
/// columnas en Gastos.
#[test]
fn restaura_una_exportacion_antigua() {
    let original = base_con_datos();
    let mut t = tablas(&original).unwrap();
    let nuevas = ["Recurrentes", "Cargos", "Comprobantes", "ReglasComprobante"];
    t.retain(|x| !nuevas.contains(&x.nombre));
    let tar = t.iter_mut().find(|x| x.nombre == "Tarjetas").unwrap();
    assert_eq!(tar.encabezados.pop(), Some("saldo_fecha"));
    for f in &mut tar.filas {
        f.pop();
    }
    let g = t.iter_mut().find(|x| x.nombre == "Gastos").unwrap();
    for columna in ["recurrente_id", "cargos", "falta_comprobante"] {
        let i = g.encabezados.iter().position(|e| *e == columna).unwrap();
        g.encabezados.remove(i);
        for f in &mut g.filas {
            f.remove(i);
        }
    }
    let mut bytes = Cursor::new(Vec::new());
    escribir_ods(&t, &mut bytes).unwrap();
    let mut nueva = sueldapp_almacen::abrir_memoria().unwrap();
    let inf = importar_bytes(&mut nueva, "export.ods", bytes.get_ref(), false).unwrap();
    assert!(inf.ok, "{}", inf.resumen());
    assert!(repo::listar_recurrentes(&nueva).unwrap().is_empty());
    assert!(repo::listar_deudas(&nueva).unwrap()[0].cargos.is_empty());
    let tarjeta = repo::listar_tarjetas(&nueva).unwrap().remove(0);
    assert!(tarjeta.cargos.is_empty());
    let antes = repo::listar_tarjetas(&original).unwrap().remove(0);
    assert_eq!((tarjeta.saldo, tarjeta.saldo_fecha), (antes.saldo, None));
    assert_eq!(repo::todos_gastos(&nueva).unwrap().len(), 3);
}

#[test]
fn csv_con_montos_exactos() {
    let c = base_con_datos();
    let dir = std::env::temp_dir().join(format!("sueldapp-csv-{}", std::process::id()));
    let rutas = sueldapp_ods::csv::exportar_csv(&c, &dir).unwrap();
    let gastos = std::fs::read_to_string(dir.join("gastos.csv")).unwrap();
    assert!(gastos.contains(",350000.84,"));
    assert!(gastos.contains("Donde Ana's"));
    assert!(rutas.len() >= 8);
    let _ = std::fs::remove_dir_all(dir);
}
