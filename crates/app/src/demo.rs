//! Datos ficticios para capturas de pantalla y la guía de usuario (`SUELDAPP_DEMO=1`).
//! Solo se crean si la base está vacía. Nunca usar con la base real.

use std::str::FromStr;
use sueldapp_almacen::archivos::Carpeta;
use sueldapp_almacen::repo::{self, Catalogo};
use sueldapp_almacen::{Connection, Resultado};
use sueldapp_dominio::comprobantes::{Ambito, Regla};
use sueldapp_dominio::{
    Cargo, Decimal, Deuda, Gasto, Ingreso, Mes, Recurrente, Tarjeta, TipoCargo,
};

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap_or_default()
}

/// Concepto, monto, estado, categoría, deuda, tarjeta.
type FilaDemo<'a> = (String, &'a str, i64, Option<i64>, Option<i64>, Option<i64>);

/// Un recibo inventado: papel blanco con renglones grises y un sello verde.
pub fn recibo() -> Vec<u8> {
    let imagen = image::RgbImage::from_fn(480, 640, |x, y| {
        let renglon = (48..432 - y % 7 * 20).contains(&x) && y > 150 && y < 520 && y % 44 < 12;
        image::Rgb(match (x, y) {
            (48..=300, 56..=92) => [15, 118, 110],
            (300..=432, 548..=596) => [34, 160, 90],
            _ if renglon => [188, 198, 202],
            _ => [250, 252, 252],
        })
    });
    let mut png = std::io::Cursor::new(Vec::new());
    // Escribir en memoria no falla con una imagen de este tamaño; vacío daría un error al guardarlo.
    let _ = imagen.write_to(&mut png, image::ImageFormat::Png);
    png.into_inner()
}

pub fn sembrar(c: &Connection, carpeta: &Carpeta) -> Resultado<()> {
    if !repo::listar_meses(c)?.is_empty() {
        return Ok(());
    }
    let pagado = repo::id_estado(c, "Pagado")?;
    let pendiente = repo::id_estado(c, "Pendiente")?;
    let aplazado = repo::id_estado(c, "Aplazado")?;
    let servicios = repo::id_item(c, Catalogo::Categorias, "Servicios")?;
    let tarjetas = repo::id_item(c, Catalogo::Categorias, "Tarjetas")?;
    let personal = repo::id_item(c, Catalogo::Categorias, "Personal")?;
    let sueldo = repo::id_item(c, Catalogo::Fuentes, "Sueldo")?;
    let prima = repo::id_item(c, Catalogo::Fuentes, "Prima")?;

    let deuda = |nombre: &str, total: &str| {
        repo::guardar_deuda(
            c,
            &Deuda {
                id: None,
                nombre: nombre.into(),
                total: Some(d(total)),
                ajuste: Decimal::ZERO,
                saldada: false,
                notas: String::new(),
                origen: None,
                cuotas: None,
                interes: None,
                interes_anual: false,
                primera: None,
                cargos: vec![],
            },
        )
        .map(|x| x.id)
    };
    let portatil = deuda("Portátil", "4200000")?;
    let bici = deuda("Bicicleta", "1800000")?;
    let tarjeta = repo::guardar_tarjeta(
        c,
        &Tarjeta {
            id: None,
            nombre: "Tarjeta Azul".into(),
            cupo: Some(d("6000000")),
            saldo: Some(d("2350000")),
            saldo_fecha: Some("2026-10-01".into()),
            dia_corte: Some(15),
            dia_pago: Some(30),
            origen: None,
            cargos: [
                (TipoCargo::Manejo, "Cuota de manejo", "25900", 1),
                (TipoCargo::Comision, "Avance en cajero", "6900", 0),
                (TipoCargo::Comision, "Reposición de plástico", "18000", 0),
                (TipoCargo::Seguro, "Seguro de vida", "7500", 1),
            ]
            .into_iter()
            .map(|(tipo, nombre, monto, cada)| Cargo {
                tipo,
                nombre: nombre.into(),
                monto: d(monto),
                cada,
            })
            .collect(),
        },
    )?
    .id;

    let recurrente = |nombre: &str, factura, monto: &str, dia, desde, generado| {
        repo::guardar_recurrente(
            c,
            &Recurrente {
                id: None,
                nombre: nombre.into(),
                factura,
                monto: d(monto),
                dia_pago: Some(dia),
                categoria_id: Some(servicios),
                desde,
                activa: true,
                notas: String::new(),
                generado,
            },
        )
        .map(|x| x.id)
    };
    let movil = recurrente(
        "Internet y móvil",
        true,
        "89900",
        10,
        (2026, 7),
        Some((2026, 12)),
    )?;
    recurrente("Música en línea", false, "16900", 28, (2026, 12), None)?;

    for (i, mes) in (7..=12).enumerate() {
        let m = repo::guardar_mes(
            c,
            &Mes {
                id: None,
                anio: 2026,
                mes,
                cerrado: mes < 10,
            },
        )?
        .id
        .unwrap_or_default();
        let estado = if mes < 10 { pagado } else { pendiente };
        let ingreso = |fuente, monto: &str| {
            repo::guardar_ingreso(
                c,
                &Ingreso {
                    id: None,
                    mes_id: m,
                    fuente_id: fuente,
                    monto: d(monto),
                    desglose: None,
                    nota: String::new(),
                    origen: None,
                },
            )
        };
        ingreso(sueldo, "3200000")?;
        if mes == 12 {
            ingreso(prima, "1500000")?;
        }
        let n = i as i64 + 1;
        let gastos: Vec<FilaDemo> = vec![
            (
                "Arriendo".into(),
                "950000",
                estado,
                Some(personal),
                None,
                None,
            ),
            (
                "Internet y móvil".into(),
                "89900",
                estado,
                Some(servicios),
                None,
                None,
            ),
            (
                "Mercado".into(),
                "520000",
                estado,
                Some(personal),
                None,
                None,
            ),
            (
                format!("Portátil – Cuota {n}"),
                "350000",
                estado,
                None,
                portatil,
                None,
            ),
            (
                format!("Bicicleta – Cuota {n}"),
                "150000",
                if mes == 10 { aplazado } else { estado },
                None,
                bici,
                None,
            ),
            (
                "Pago mínimo Tarjeta Azul".into(),
                "410000",
                estado,
                Some(tarjetas),
                None,
                tarjeta,
            ),
        ];
        for (orden, (concepto, monto, estado_id, categoria_id, deuda_id, tarjeta_id)) in
            gastos.into_iter().enumerate()
        {
            let periodo = repo::mes(c, m)?;
            let recurrente_id = movil.filter(|_| concepto == "Internet y móvil");
            // Un pago con su recibo y otro al que le falta.
            let de_tarjeta = tarjeta_id.is_some();
            let g = repo::guardar_gasto(
                c,
                &Gasto {
                    id: None,
                    mes_id: m,
                    concepto,
                    monto: d(monto),
                    estado_id,
                    categoria_id,
                    deuda_id,
                    tarjeta_id,
                    desglose: None,
                    nota: String::new(),
                    fuera_de_bloque: false,
                    orden: orden as i64,
                    origen: None,
                    fecha_pago: deuda_id
                        .map(|_| 23)
                        .or(recurrente_id.map(|_| 10))
                        .map(|dia| format!("{}-{:02}-{dia}", periodo.anio, periodo.mes)),
                    recurrente_id,
                    cargos: Decimal::ZERO,
                    comprobantes: vec![],
                    falta_comprobante: de_tarjeta && mes == 8,
                },
            )?;
            if let Some(id) = g.id.filter(|_| de_tarjeta && mes == 9) {
                let x = carpeta.guardar_lectura(&recibo()[..], "Recibo Tarjeta Azul.png")?;
                repo::poner_comprobantes(c, id, &[x])?;
            }
        }
    }
    if let Some(id) = tarjeta {
        // El saldo de la demo ya cuenta los pagos de arriba.
        repo::fijar_saldo(c, id)?;
        repo::poner_regla(c, Ambito::Tarjeta(id), Some(Regla::Obligatorio))?;
    }
    Ok(())
}
