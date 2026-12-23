//! Repositorios CRUD. Cada `guardar_*` crea (sin id) o actualiza (con id). Si el registro no
//! tiene id pero sí `origen`, se actualiza el que ya tenga ese origen: así la importación es
//! idempotente. `restaurar_*` vuelve a insertar un registro borrado con su id (deshacer).

use crate::{Error, Resultado};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use sueldapp_dominio::calculos::saldo_actual;
use sueldapp_dominio::comprobantes::{huella_valida, Ambito, Comprobante, Regla, TipoArchivo};
use sueldapp_dominio::{
    Cargo, Decimal, Deuda, Estado, Gasto, Ingreso, Item, Mes, Periodo, Recurrente, Tarjeta,
    TipoCargo,
};

fn dec(f: &Row, i: usize) -> rusqlite::Result<Decimal> {
    let s: String = f.get(i)?;
    Decimal::from_str(&s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn dec_opc(f: &Row, i: usize) -> rusqlite::Result<Option<Decimal>> {
    let s: Option<String> = f.get(i)?;
    s.map(|s| {
        Decimal::from_str(&s).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
        })
    })
    .transpose()
}

fn texto(d: Decimal) -> String {
    d.normalize().to_string()
}

fn texto_opc(d: Option<Decimal>) -> Option<String> {
    d.map(texto)
}

fn primera_texto(p: Option<(i32, u32)>) -> Option<String> {
    p.map(texto_periodo)
}

/// Un mes como `AAAA-MM`.
pub fn texto_periodo((a, m): Periodo) -> String {
    format!("{a:04}-{m:02}")
}

pub fn leer_periodo(t: &str) -> Option<Periodo> {
    let (a, m) = t.split_once('-')?;
    Some((a.parse().ok()?, m.parse().ok()?))
}

/// Id a actualizar: el propio, o el del registro con el mismo origen.
fn resolver_id(
    c: &Connection,
    tabla: &str,
    id: Option<i64>,
    origen: &Option<String>,
) -> Resultado<Option<i64>> {
    if id.is_some() {
        return Ok(id);
    }
    match origen {
        Some(o) => Ok(c
            .query_row(
                &format!("SELECT id FROM {tabla} WHERE origen = ?1"),
                [o],
                |f| f.get(0),
            )
            .optional()?),
        None => Ok(None),
    }
}

fn exigir_cambio(n: usize) -> Resultado<()> {
    if n == 0 {
        Err(Error::NoEncontrado)
    } else {
        Ok(())
    }
}

// ---------- Meses ----------

fn fila_mes(f: &Row) -> rusqlite::Result<Mes> {
    Ok(Mes {
        id: f.get(0)?,
        anio: f.get(1)?,
        mes: f.get(2)?,
        cerrado: f.get(3)?,
    })
}

pub fn listar_meses(c: &Connection) -> Resultado<Vec<Mes>> {
    let mut s = c.prepare("SELECT id, anio, mes, cerrado FROM meses ORDER BY anio, mes")?;
    let v = s.query_map([], fila_mes)?.collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn mes(c: &Connection, id: i64) -> Resultado<Mes> {
    c.query_row(
        "SELECT id, anio, mes, cerrado FROM meses WHERE id = ?1",
        [id],
        fila_mes,
    )
    .optional()?
    .ok_or(Error::NoEncontrado)
}

pub fn mes_por_periodo(c: &Connection, anio: i32, mes: u32) -> Resultado<Option<Mes>> {
    Ok(c.query_row(
        "SELECT id, anio, mes, cerrado FROM meses WHERE anio = ?1 AND mes = ?2",
        params![anio, mes],
        fila_mes,
    )
    .optional()?)
}

pub fn guardar_mes(c: &Connection, m: &Mes) -> Resultado<Mes> {
    m.validar()?;
    let id =
        m.id.or(mes_por_periodo(c, m.anio, m.mes)?.and_then(|x| x.id));
    let r = match id {
        Some(id) => c
            .execute(
                "UPDATE meses SET anio = ?1, mes = ?2, cerrado = ?3 WHERE id = ?4",
                params![m.anio, m.mes, m.cerrado, id],
            )
            .map(|n| (n, id)),
        None => c
            .execute(
                "INSERT INTO meses (anio, mes, cerrado) VALUES (?1, ?2, ?3)",
                params![m.anio, m.mes, m.cerrado],
            )
            .map(|n| (n, c.last_insert_rowid())),
    };
    match r {
        Ok((n, id)) => {
            exigir_cambio(n)?;
            mes(c, id)
        }
        Err(rusqlite::Error::SqliteFailure(e, _))
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err(Error::Validacion("Ya existe ese mes.".into()))
        }
        Err(e) => Err(e.into()),
    }
}

/// Un mes con todo su contenido, para poder deshacer su borrado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MesCompleto {
    pub mes: Mes,
    pub gastos: Vec<Gasto>,
    pub ingresos: Vec<Ingreso>,
}

pub fn borrar_mes(c: &Connection, id: i64) -> Resultado<MesCompleto> {
    let completo = MesCompleto {
        mes: mes(c, id)?,
        gastos: gastos_de_mes(c, id)?,
        ingresos: ingresos_de_mes(c, id)?,
    };
    c.execute("DELETE FROM meses WHERE id = ?1", [id])?;
    Ok(completo)
}

pub fn restaurar_mes(c: &Connection, m: &MesCompleto) -> Resultado<()> {
    c.execute(
        "INSERT INTO meses (id, anio, mes, cerrado) VALUES (?1, ?2, ?3, ?4)",
        params![m.mes.id, m.mes.anio, m.mes.mes, m.mes.cerrado],
    )?;
    for g in &m.gastos {
        insertar_gasto(c, g, g.id)?;
    }
    for i in &m.ingresos {
        insertar_ingreso(c, i, i.id)?;
    }
    Ok(())
}

// ---------- Gastos ----------

const COLS_GASTO: &str = "id, mes_id, concepto, monto, estado_id, categoria_id, deuda_id, \
    tarjeta_id, desglose, nota, fuera_de_bloque, orden, origen, fecha_pago, recurrente_id, \
    cargos, falta_comprobante";

fn fila_gasto(f: &Row) -> rusqlite::Result<Gasto> {
    Ok(Gasto {
        id: f.get(0)?,
        mes_id: f.get(1)?,
        concepto: f.get(2)?,
        monto: dec(f, 3)?,
        estado_id: f.get(4)?,
        categoria_id: f.get(5)?,
        deuda_id: f.get(6)?,
        tarjeta_id: f.get(7)?,
        desglose: f.get(8)?,
        nota: f.get(9)?,
        fuera_de_bloque: f.get(10)?,
        orden: f.get(11)?,
        origen: f.get(12)?,
        fecha_pago: f.get(13)?,
        recurrente_id: f.get(14)?,
        cargos: dec(f, 15)?,
        comprobantes: Vec::new(),
        falta_comprobante: f.get(16)?,
    })
}

fn consultar_gastos(
    c: &Connection,
    filtro: &str,
    p: &[&dyn rusqlite::ToSql],
) -> Resultado<Vec<Gasto>> {
    let mut s = c.prepare(&format!(
        "SELECT {COLS_GASTO} FROM gastos {filtro} ORDER BY mes_id, orden, id"
    ))?;
    let mut v: Vec<Gasto> = s.query_map(p, fila_gasto)?.collect::<Result<_, _>>()?;
    // Una sola consulta para todos los comprobantes, no una por gasto.
    let mut s = c.prepare(&format!(
        "SELECT gasto_id, huella, nombre, tipo, tamano FROM comprobantes \
         WHERE gasto_id IN (SELECT id FROM gastos {filtro}) ORDER BY id"
    ))?;
    let mut de: HashMap<i64, Vec<Comprobante>> = HashMap::new();
    for x in s.query_map(p, |f| Ok((f.get(0)?, fila_comprobante(f)?)))? {
        let (id, x) = x?;
        de.entry(id).or_default().push(x);
    }
    for g in &mut v {
        if let Some(x) = g.id.and_then(|id| de.remove(&id)) {
            g.comprobantes = x;
        }
    }
    Ok(v)
}

pub fn gastos_de_mes(c: &Connection, mes_id: i64) -> Resultado<Vec<Gasto>> {
    consultar_gastos(c, "WHERE mes_id = ?1", &[&mes_id])
}

pub fn todos_gastos(c: &Connection) -> Resultado<Vec<Gasto>> {
    consultar_gastos(c, "", &[])
}

pub fn gasto(c: &Connection, id: i64) -> Resultado<Gasto> {
    consultar_gastos(c, "WHERE id = ?1", &[&id])?
        .pop()
        .ok_or(Error::NoEncontrado)
}

fn fila_comprobante(f: &Row) -> rusqlite::Result<Comprobante> {
    let invalido = |col, que: String| {
        rusqlite::Error::FromSqlConversionFailure(col, rusqlite::types::Type::Text, que.into())
    };
    let tipo: String = f.get(3)?;
    let huella: String = f.get(1)?;
    // La huella forma la ruta del archivo, y la base puede venir de una copia ajena.
    if !huella_valida(&huella) {
        return Err(invalido(1, "huella de comprobante inválida".into()));
    }
    Ok(Comprobante {
        huella,
        nombre: f.get(2)?,
        tipo: TipoArchivo::de_clave(&tipo)
            .ok_or_else(|| invalido(3, format!("tipo de comprobante inválido: {tipo}")))?,
        tamano: f.get::<_, i64>(4)?.max(0) as u64,
    })
}

/// Deja exactamente estos comprobantes. `guardar_gasto` no los toca.
pub fn poner_comprobantes(c: &Connection, gasto: i64, v: &[Comprobante]) -> Resultado<()> {
    c.execute("DELETE FROM comprobantes WHERE gasto_id = ?1", [gasto])?;
    let mut s = c.prepare(
        "INSERT INTO comprobantes (gasto_id, huella, nombre, tipo, tamano) VALUES (?1,?2,?3,?4,?5)",
    )?;
    for x in v {
        s.execute(params![
            gasto,
            x.huella,
            x.nombre,
            x.tipo.clave(),
            x.tamano as i64
        ])?;
    }
    Ok(())
}

/// Huellas de los archivos que algún pago usa.
pub fn huellas_en_uso(c: &Connection) -> Resultado<HashSet<String>> {
    let mut s = c.prepare("SELECT DISTINCT huella FROM comprobantes")?;
    let v = s.query_map([], |f| f.get(0))?.collect::<Result<_, _>>()?;
    Ok(v)
}

fn columna_de(a: Ambito) -> Option<(&'static str, i64)> {
    match a {
        Ambito::General => None,
        Ambito::Categoria(id) => Some(("categoria_id", id)),
        Ambito::Deuda(id) => Some(("deuda_id", id)),
        Ambito::Tarjeta(id) => Some(("tarjeta_id", id)),
        Ambito::Recurrente(id) => Some(("recurrente_id", id)),
    }
}

/// Cuándo pedir comprobante, en el orden en que se añadieron.
pub fn listar_reglas(c: &Connection) -> Resultado<Vec<(Ambito, Regla)>> {
    let mut s = c.prepare(
        "SELECT categoria_id, deuda_id, tarjeta_id, recurrente_id, regla \
         FROM reglas_comprobante ORDER BY id",
    )?;
    let v = s
        .query_map([], |f| {
            let ambito = match (f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?) {
                (Some(id), _, _, _) => Ambito::Categoria(id),
                (_, Some(id), _, _) => Ambito::Deuda(id),
                (_, _, Some(id), _) => Ambito::Tarjeta(id),
                (_, _, _, Some(id)) => Ambito::Recurrente(id),
                _ => Ambito::General,
            };
            Ok((ambito, Regla::de_numero(f.get(4)?).unwrap_or_default()))
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Pone, cambia o (con `None`) quita una regla.
pub fn poner_regla(c: &Connection, a: Ambito, regla: Option<Regla>) -> Resultado<()> {
    let (columna, id) = columna_de(a).unwrap_or(("NULL", 0));
    let donde = match a {
        Ambito::General => {
            "coalesce(categoria_id, deuda_id, tarjeta_id, recurrente_id) IS NULL AND ?1 = 0".into()
        }
        _ => format!("{columna} = ?1"),
    };
    let Some(regla) = regla else {
        c.execute(
            &format!("DELETE FROM reglas_comprobante WHERE {donde}"),
            [id],
        )?;
        return Ok(());
    };
    let n = c.execute(
        &format!("UPDATE reglas_comprobante SET regla = ?2 WHERE {donde}"),
        params![id, regla as i64],
    )?;
    if n == 0 {
        match a {
            Ambito::General => c.execute(
                "INSERT INTO reglas_comprobante (regla) VALUES (?1)",
                [regla as i64],
            )?,
            _ => c.execute(
                &format!("INSERT INTO reglas_comprobante ({columna}, regla) VALUES (?1, ?2)"),
                params![id, regla as i64],
            )?,
        };
    }
    Ok(())
}

fn insertar_gasto(c: &Connection, g: &Gasto, id: Option<i64>) -> Resultado<i64> {
    c.execute(
        &format!(
            "INSERT INTO gastos ({COLS_GASTO}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)"
        ),
        params![
            id,
            g.mes_id,
            g.concepto.trim(),
            texto(g.monto),
            g.estado_id,
            g.categoria_id,
            g.deuda_id,
            g.tarjeta_id,
            g.desglose,
            g.nota,
            g.fuera_de_bloque,
            g.orden,
            g.origen,
            g.fecha_pago,
            g.recurrente_id,
            texto(g.cargos),
            g.falta_comprobante
        ],
    )?;
    let id = c.last_insert_rowid();
    if !g.comprobantes.is_empty() {
        poner_comprobantes(c, id, &g.comprobantes)?;
    }
    Ok(id)
}

pub fn guardar_gasto(c: &Connection, g: &Gasto) -> Resultado<Gasto> {
    g.validar()?;
    let id = match resolver_id(c, "gastos", g.id, &g.origen)? {
        Some(id) => {
            // Reimportar por `origen` no trae fecha, suscripción, cargos ni comprobantes: no debe
            // borrar los anotados.
            let previo = if g.id.is_none() {
                Some(gasto(c, id)?)
            } else {
                None
            };
            let fecha_pago = g
                .fecha_pago
                .clone()
                .or(previo.as_ref().and_then(|p| p.fecha_pago.clone()));
            let recurrente_id = g
                .recurrente_id
                .or(previo.as_ref().and_then(|p| p.recurrente_id));
            let falta = previo
                .as_ref()
                .map_or(g.falta_comprobante, |p| p.falta_comprobante);
            // Con otro monto, la hoja manda: ese monto no incluye los cargos.
            let cargos = previo
                .filter(|p| p.monto == g.monto)
                .map_or(g.cargos, |p| p.cargos);
            let n = c.execute(
                "UPDATE gastos SET mes_id=?1, concepto=?2, monto=?3, estado_id=?4, categoria_id=?5, \
                 deuda_id=?6, tarjeta_id=?7, desglose=?8, nota=?9, fuera_de_bloque=?10, orden=?11, \
                 origen=?12, fecha_pago=?13, recurrente_id=?15, \
                 cargos=?16, falta_comprobante=?17 WHERE id=?14",
                params![
                    g.mes_id,
                    g.concepto.trim(),
                    texto(g.monto),
                    g.estado_id,
                    g.categoria_id,
                    g.deuda_id,
                    g.tarjeta_id,
                    g.desglose,
                    g.nota,
                    g.fuera_de_bloque,
                    g.orden,
                    g.origen,
                    fecha_pago,
                    id,
                    recurrente_id,
                    texto(cargos),
                    falta
                ],
            )?;
            exigir_cambio(n)?;
            id
        }
        None => insertar_gasto(c, g, None)?,
    };
    gasto(c, id)
}

pub fn borrar_gasto(c: &Connection, id: i64) -> Resultado<Gasto> {
    let g = gasto(c, id)?;
    c.execute("DELETE FROM gastos WHERE id = ?1", [id])?;
    Ok(g)
}

pub fn restaurar_gasto(c: &Connection, g: &Gasto) -> Resultado<Gasto> {
    let id = insertar_gasto(c, g, g.id)?;
    gasto(c, id)
}

// ---------- Ingresos ----------

const COLS_INGRESO: &str = "id, mes_id, fuente_id, monto, desglose, nota, origen";

fn fila_ingreso(f: &Row) -> rusqlite::Result<Ingreso> {
    Ok(Ingreso {
        id: f.get(0)?,
        mes_id: f.get(1)?,
        fuente_id: f.get(2)?,
        monto: dec(f, 3)?,
        desglose: f.get(4)?,
        nota: f.get(5)?,
        origen: f.get(6)?,
    })
}

fn consultar_ingresos(
    c: &Connection,
    filtro: &str,
    p: &[&dyn rusqlite::ToSql],
) -> Resultado<Vec<Ingreso>> {
    let mut s = c.prepare(&format!(
        "SELECT {COLS_INGRESO} FROM ingresos {filtro} ORDER BY mes_id, fuente_id, id"
    ))?;
    let v = s.query_map(p, fila_ingreso)?.collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn ingresos_de_mes(c: &Connection, mes_id: i64) -> Resultado<Vec<Ingreso>> {
    consultar_ingresos(c, "WHERE mes_id = ?1", &[&mes_id])
}

pub fn todos_ingresos(c: &Connection) -> Resultado<Vec<Ingreso>> {
    consultar_ingresos(c, "", &[])
}

pub fn ingreso(c: &Connection, id: i64) -> Resultado<Ingreso> {
    consultar_ingresos(c, "WHERE id = ?1", &[&id])?
        .pop()
        .ok_or(Error::NoEncontrado)
}

fn insertar_ingreso(c: &Connection, i: &Ingreso, id: Option<i64>) -> Resultado<i64> {
    c.execute(
        &format!("INSERT INTO ingresos ({COLS_INGRESO}) VALUES (?1,?2,?3,?4,?5,?6,?7)"),
        params![
            id,
            i.mes_id,
            i.fuente_id,
            texto(i.monto),
            i.desglose,
            i.nota,
            i.origen
        ],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn guardar_ingreso(c: &Connection, i: &Ingreso) -> Resultado<Ingreso> {
    i.validar()?;
    let id = match resolver_id(c, "ingresos", i.id, &i.origen)? {
        Some(id) => {
            let n = c.execute(
                "UPDATE ingresos SET mes_id=?1, fuente_id=?2, monto=?3, desglose=?4, nota=?5, \
                 origen=?6 WHERE id=?7",
                params![
                    i.mes_id,
                    i.fuente_id,
                    texto(i.monto),
                    i.desglose,
                    i.nota,
                    i.origen,
                    id
                ],
            )?;
            exigir_cambio(n)?;
            id
        }
        None => insertar_ingreso(c, i, None)?,
    };
    ingreso(c, id)
}

pub fn borrar_ingreso(c: &Connection, id: i64) -> Resultado<Ingreso> {
    let i = ingreso(c, id)?;
    c.execute("DELETE FROM ingresos WHERE id = ?1", [id])?;
    Ok(i)
}

pub fn restaurar_ingreso(c: &Connection, i: &Ingreso) -> Resultado<Ingreso> {
    let id = insertar_ingreso(c, i, i.id)?;
    ingreso(c, id)
}

// ---------- Deudas ----------

const COLS_DEUDA: &str =
    "id, nombre, total, ajuste, saldada, notas, origen, cuotas, interes, interes_anual, primera";

fn fila_deuda(f: &Row) -> rusqlite::Result<Deuda> {
    Ok(Deuda {
        id: f.get(0)?,
        nombre: f.get(1)?,
        total: dec_opc(f, 2)?,
        ajuste: dec(f, 3)?,
        saldada: f.get(4)?,
        notas: f.get(5)?,
        origen: f.get(6)?,
        cuotas: f.get(7)?,
        interes: dec_opc(f, 8)?,
        interes_anual: f.get(9)?,
        primera: f
            .get::<_, Option<String>>(10)?
            .and_then(|p| leer_periodo(&p)),
        cargos: Vec::new(),
    })
}

pub fn listar_deudas(c: &Connection) -> Resultado<Vec<Deuda>> {
    let mut s = c.prepare(&format!("SELECT {COLS_DEUDA} FROM deudas ORDER BY id"))?;
    let mut v: Vec<Deuda> = s.query_map([], fila_deuda)?.collect::<Result<_, _>>()?;
    for d in &mut v {
        d.cargos = cargos(c, "deuda_id", d.id)?;
    }
    Ok(v)
}

pub fn deuda(c: &Connection, id: i64) -> Resultado<Deuda> {
    let mut d = c
        .query_row(
            &format!("SELECT {COLS_DEUDA} FROM deudas WHERE id = ?1"),
            [id],
            fila_deuda,
        )
        .optional()?
        .ok_or(Error::NoEncontrado)?;
    d.cargos = cargos(c, "deuda_id", d.id)?;
    Ok(d)
}

/// Cargos de una deuda (`deuda_id`) o de una tarjeta (`tarjeta_id`), en el orden en que se anotaron.
fn cargos(c: &Connection, columna: &str, id: Option<i64>) -> Resultado<Vec<Cargo>> {
    let mut s = c.prepare(&format!(
        "SELECT tipo, nombre, monto, cada FROM cargos WHERE {columna} = ?1 ORDER BY id"
    ))?;
    let v = s
        .query_map([id], |f| {
            let tipo: String = f.get(0)?;
            Ok(Cargo {
                tipo: TipoCargo::de_clave(&tipo).ok_or_else(|| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        format!("tipo de cargo inválido: {tipo}").into(),
                    )
                })?,
                nombre: f.get(1)?,
                monto: dec(f, 2)?,
                cada: f.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Deja exactamente estos cargos.
fn poner_cargos(c: &Connection, columna: &str, id: i64, cargos: &[Cargo]) -> Resultado<()> {
    c.execute(&format!("DELETE FROM cargos WHERE {columna} = ?1"), [id])?;
    for x in cargos {
        c.execute(
            &format!(
                "INSERT INTO cargos ({columna}, tipo, nombre, monto, cada) VALUES (?1,?2,?3,?4,?5)"
            ),
            params![id, x.tipo.clave(), x.nombre.trim(), texto(x.monto), x.cada],
        )?;
    }
    Ok(())
}

fn insertar_deuda(c: &Connection, d: &Deuda, id: Option<i64>) -> Resultado<i64> {
    c.execute(
        &format!("INSERT INTO deudas ({COLS_DEUDA}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"),
        params![
            id,
            d.nombre.trim(),
            texto_opc(d.total),
            texto(d.ajuste),
            d.saldada,
            d.notas,
            d.origen,
            d.cuotas,
            texto_opc(d.interes),
            d.interes_anual,
            primera_texto(d.primera)
        ],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn guardar_deuda(c: &Connection, d: &Deuda) -> Resultado<Deuda> {
    d.validar()?;
    let id = match resolver_id(c, "deudas", d.id, &d.origen)? {
        Some(id) => {
            // Reimportar por `origen` no trae el plan (cuotas, interés, primera): no debe borrar el anotado.
            let previa = if d.id.is_none() {
                Some(deuda(c, id)?)
            } else {
                None
            };
            let cuotas = match (&previa, d.cuotas) {
                (Some(p), None) => p.cuotas,
                (_, x) => x,
            };
            let interes = match (&previa, d.interes) {
                (Some(p), None) => (p.interes, p.interes_anual),
                (_, x) => (x, d.interes_anual),
            };
            let primera = match (&previa, d.primera) {
                (Some(p), None) => p.primera,
                (_, x) => x,
            };
            let n = c.execute(
                "UPDATE deudas SET nombre=?1, total=?2, ajuste=?3, saldada=?4, notas=?5, origen=?6, \
                 cuotas=?7, interes=?9, interes_anual=?10, primera=?11 WHERE id=?8",
                params![
                    d.nombre.trim(),
                    texto_opc(d.total),
                    texto(d.ajuste),
                    d.saldada,
                    d.notas,
                    d.origen,
                    cuotas,
                    id,
                    texto_opc(interes.0),
                    interes.1,
                    primera_texto(primera)
                ],
            )?;
            exigir_cambio(n)?;
            id
        }
        None => insertar_deuda(c, d, None)?,
    };
    // Reimportar no trae cargos: no debe borrar los anotados.
    if d.id.is_some() || !d.cargos.is_empty() {
        poner_cargos(c, "deuda_id", id, &d.cargos)?;
    }
    deuda(c, id)
}

/// Borra la deuda; sus cuotas quedan como gastos sin deuda. Devuelve la deuda y los ids de las
/// cuotas que tenía, para poder deshacer.
pub fn borrar_deuda(c: &Connection, id: i64) -> Resultado<(Deuda, Vec<i64>)> {
    let d = deuda(c, id)?;
    let cuotas = ids_vinculados(c, "deuda_id", id)?;
    c.execute("DELETE FROM deudas WHERE id = ?1", [id])?;
    Ok((d, cuotas))
}

pub fn restaurar_deuda(c: &Connection, d: &Deuda, cuotas: &[i64]) -> Resultado<Deuda> {
    let id = insertar_deuda(c, d, d.id)?;
    poner_cargos(c, "deuda_id", id, &d.cargos)?;
    revincular(c, "deuda_id", id, cuotas)?;
    deuda(c, id)
}

fn ids_vinculados(c: &Connection, columna: &str, id: i64) -> Resultado<Vec<i64>> {
    let mut s = c.prepare(&format!("SELECT id FROM gastos WHERE {columna} = ?1"))?;
    let v = s.query_map([id], |f| f.get(0))?.collect::<Result<_, _>>()?;
    Ok(v)
}

fn revincular(c: &Connection, columna: &str, id: i64, gastos: &[i64]) -> Resultado<()> {
    for g in gastos {
        c.execute(
            &format!("UPDATE gastos SET {columna} = ?1 WHERE id = ?2"),
            [id, *g],
        )?;
    }
    Ok(())
}

// ---------- Tarjetas ----------

const COLS_TARJETA: &str = "id, nombre, cupo, saldo, dia_corte, dia_pago, origen, saldo_fecha";

/// Suma de los pagos pagados de una tarjeta.
fn pagado_de_tarjeta(c: &Connection, id: i64) -> Resultado<Decimal> {
    let mut s = c.prepare_cached(
        "SELECT g.monto FROM gastos g JOIN estados e ON e.id = g.estado_id \
         WHERE g.tarjeta_id = ?1 AND e.cuenta_pagado",
    )?;
    let v = s
        .query_map([id], |f| dec(f, 0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v.into_iter().sum())
}

/// El saldo guardado ya cuenta todo lo pagado hasta ahora: solo lo bajarán los pagos siguientes.
pub fn fijar_saldo(c: &Connection, id: i64) -> Resultado<()> {
    c.execute(
        "UPDATE tarjetas SET pagado_base = ?1 WHERE id = ?2",
        params![texto(pagado_de_tarjeta(c, id)?), id],
    )?;
    Ok(())
}

/// Tarjetas de antes de la migración 0008: su saldo se queda como estaba.
pub(crate) fn completar_saldos(c: &Connection) -> Resultado<()> {
    let mut s = c.prepare("SELECT id FROM tarjetas WHERE pagado_base IS NULL")?;
    let ids = s
        .query_map([], |f| f.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    ids.into_iter().try_for_each(|id| fijar_saldo(c, id))
}

/// Lo que no está en la fila: los cargos y los pagos que bajan el saldo.
fn completar_tarjeta(c: &Connection, t: &mut Tarjeta) -> Resultado<()> {
    t.cargos = cargos(c, "tarjeta_id", t.id)?;
    if let Some((id, saldo)) = t.id.zip(t.saldo) {
        let base = c.query_row(
            "SELECT pagado_base FROM tarjetas WHERE id = ?1",
            [id],
            |f| dec_opc(f, 0),
        )?;
        if let Some(base) = base {
            t.saldo = Some(saldo_actual(saldo, base, pagado_de_tarjeta(c, id)?));
        }
    }
    Ok(())
}

fn fila_tarjeta(f: &Row) -> rusqlite::Result<Tarjeta> {
    Ok(Tarjeta {
        id: f.get(0)?,
        nombre: f.get(1)?,
        cupo: dec_opc(f, 2)?,
        saldo: dec_opc(f, 3)?,
        dia_corte: f.get(4)?,
        dia_pago: f.get(5)?,
        origen: f.get(6)?,
        saldo_fecha: f.get(7)?,
        cargos: Vec::new(),
    })
}

pub fn listar_tarjetas(c: &Connection) -> Resultado<Vec<Tarjeta>> {
    let mut s = c.prepare(&format!(
        "SELECT {COLS_TARJETA} FROM tarjetas ORDER BY nombre"
    ))?;
    let mut v: Vec<Tarjeta> = s.query_map([], fila_tarjeta)?.collect::<Result<_, _>>()?;
    for t in &mut v {
        completar_tarjeta(c, t)?;
    }
    Ok(v)
}

pub fn tarjeta(c: &Connection, id: i64) -> Resultado<Tarjeta> {
    let mut t = c
        .query_row(
            &format!("SELECT {COLS_TARJETA} FROM tarjetas WHERE id = ?1"),
            [id],
            fila_tarjeta,
        )
        .optional()?
        .ok_or(Error::NoEncontrado)?;
    completar_tarjeta(c, &mut t)?;
    Ok(t)
}

fn insertar_tarjeta(c: &Connection, t: &Tarjeta, id: Option<i64>) -> Resultado<i64> {
    c.execute(
        &format!("INSERT INTO tarjetas ({COLS_TARJETA}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)"),
        params![
            id,
            t.nombre.trim(),
            texto_opc(t.cupo),
            texto_opc(t.saldo),
            t.dia_corte,
            t.dia_pago,
            t.origen,
            t.saldo_fecha
        ],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn guardar_tarjeta(c: &Connection, t: &Tarjeta) -> Resultado<Tarjeta> {
    t.validar()?;
    let id = match resolver_id(c, "tarjetas", t.id, &t.origen)? {
        Some(id) => {
            let n = c.execute(
                "UPDATE tarjetas SET nombre=?1, cupo=?2, saldo=?3, dia_corte=?4, dia_pago=?5, \
                 origen=?6, saldo_fecha=?8 WHERE id=?7",
                params![
                    t.nombre.trim(),
                    texto_opc(t.cupo),
                    texto_opc(t.saldo),
                    t.dia_corte,
                    t.dia_pago,
                    t.origen,
                    id,
                    t.saldo_fecha
                ],
            )?;
            exigir_cambio(n)?;
            id
        }
        None => insertar_tarjeta(c, t, None)?,
    };
    fijar_saldo(c, id)?;
    if t.id.is_some() || !t.cargos.is_empty() {
        poner_cargos(c, "tarjeta_id", id, &t.cargos)?;
    }
    tarjeta(c, id)
}

pub fn borrar_tarjeta(c: &Connection, id: i64) -> Resultado<(Tarjeta, Vec<i64>)> {
    let t = tarjeta(c, id)?;
    let pagos = ids_vinculados(c, "tarjeta_id", id)?;
    c.execute("DELETE FROM tarjetas WHERE id = ?1", [id])?;
    Ok((t, pagos))
}

pub fn restaurar_tarjeta(c: &Connection, t: &Tarjeta, pagos: &[i64]) -> Resultado<Tarjeta> {
    let id = insertar_tarjeta(c, t, t.id)?;
    poner_cargos(c, "tarjeta_id", id, &t.cargos)?;
    revincular(c, "tarjeta_id", id, pagos)?;
    fijar_saldo(c, id)?;
    tarjeta(c, id)
}

// ---------- Suscripciones y facturas ----------

const COLS_RECURRENTE: &str =
    "id, nombre, factura, monto, dia_pago, categoria_id, desde, activa, notas, generado";

fn fila_recurrente(f: &Row) -> rusqlite::Result<Recurrente> {
    let desde: String = f.get(6)?;
    Ok(Recurrente {
        id: f.get(0)?,
        nombre: f.get(1)?,
        factura: f.get(2)?,
        monto: dec(f, 3)?,
        dia_pago: f.get(4)?,
        categoria_id: f.get(5)?,
        desde: leer_periodo(&desde).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                6,
                rusqlite::types::Type::Text,
                format!("mes inválido: {desde}").into(),
            )
        })?,
        activa: f.get(7)?,
        notas: f.get(8)?,
        generado: f
            .get::<_, Option<String>>(9)?
            .and_then(|p| leer_periodo(&p)),
    })
}

pub fn listar_recurrentes(c: &Connection) -> Resultado<Vec<Recurrente>> {
    let mut s = c.prepare(&format!(
        "SELECT {COLS_RECURRENTE} FROM recurrentes ORDER BY nombre COLLATE NOCASE, id"
    ))?;
    let v = s
        .query_map([], fila_recurrente)?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn recurrente(c: &Connection, id: i64) -> Resultado<Recurrente> {
    c.query_row(
        &format!("SELECT {COLS_RECURRENTE} FROM recurrentes WHERE id = ?1"),
        [id],
        fila_recurrente,
    )
    .optional()?
    .ok_or(Error::NoEncontrado)
}

fn insertar_recurrente(c: &Connection, r: &Recurrente) -> Resultado<i64> {
    c.execute(
        &format!(
            "INSERT INTO recurrentes ({COLS_RECURRENTE}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)"
        ),
        params![
            r.id,
            r.nombre.trim(),
            r.factura,
            texto(r.monto),
            r.dia_pago,
            r.categoria_id,
            texto_periodo(r.desde),
            r.activa,
            r.notas,
            primera_texto(r.generado)
        ],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn guardar_recurrente(c: &Connection, r: &Recurrente) -> Resultado<Recurrente> {
    r.validar()?;
    let id = match r.id {
        Some(id) => {
            let n = c.execute(
                "UPDATE recurrentes SET nombre=?1, factura=?2, monto=?3, dia_pago=?4, \
                 categoria_id=?5, desde=?6, activa=?7, notas=?8, generado=?9 WHERE id=?10",
                params![
                    r.nombre.trim(),
                    r.factura,
                    texto(r.monto),
                    r.dia_pago,
                    r.categoria_id,
                    texto_periodo(r.desde),
                    r.activa,
                    r.notas,
                    primera_texto(r.generado),
                    id
                ],
            )?;
            exigir_cambio(n)?;
            id
        }
        None => insertar_recurrente(c, r)?,
    };
    recurrente(c, id)
}

/// Borra la suscripción; sus pagos quedan como gastos. Devuelve los ids que tenía enlazados.
pub fn borrar_recurrente(c: &Connection, id: i64) -> Resultado<(Recurrente, Vec<i64>)> {
    let r = recurrente(c, id)?;
    let pagos = ids_vinculados(c, "recurrente_id", id)?;
    c.execute("DELETE FROM recurrentes WHERE id = ?1", [id])?;
    Ok((r, pagos))
}

pub fn restaurar_recurrente(
    c: &Connection,
    r: &Recurrente,
    pagos: &[i64],
) -> Resultado<Recurrente> {
    r.validar()?;
    let id = insertar_recurrente(c, r)?;
    revincular(c, "recurrente_id", id, pagos)?;
    recurrente(c, id)
}

// ---------- Catálogos ----------

pub fn listar_estados(c: &Connection) -> Resultado<Vec<Estado>> {
    let mut s =
        c.prepare("SELECT id, nombre, cuenta_pagado, orden FROM estados ORDER BY orden, id")?;
    let v = s
        .query_map([], |f| {
            Ok(Estado {
                id: f.get(0)?,
                nombre: f.get(1)?,
                cuenta_pagado: f.get(2)?,
                orden: f.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn duplicado(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Error::Validacion("Ya existe un elemento con ese nombre.".into())
        }
        e => e.into(),
    }
}

pub fn guardar_estado(c: &Connection, e: &Estado) -> Resultado<Estado> {
    e.validar()?;
    let id = match e.id {
        Some(id) => {
            let n = c
                .execute(
                    "UPDATE estados SET nombre=?1, cuenta_pagado=?2, orden=?3 WHERE id=?4",
                    params![e.nombre.trim(), e.cuenta_pagado, e.orden, id],
                )
                .map_err(duplicado)?;
            exigir_cambio(n)?;
            id
        }
        None => {
            c.execute(
                "INSERT INTO estados (nombre, cuenta_pagado, orden) VALUES (?1, ?2, ?3)",
                params![e.nombre.trim(), e.cuenta_pagado, e.orden],
            )
            .map_err(duplicado)?;
            c.last_insert_rowid()
        }
    };
    listar_estados(c)?
        .into_iter()
        .find(|x| x.id == Some(id))
        .ok_or(Error::NoEncontrado)
}

/// Borra un estado. Si hay gastos con ese estado, exige `reasignar_a`.
pub fn borrar_estado(c: &Connection, id: i64, reasignar_a: Option<i64>) -> Resultado<()> {
    let en_uso: i64 = c.query_row(
        "SELECT COUNT(*) FROM gastos WHERE estado_id = ?1",
        [id],
        |f| f.get(0),
    )?;
    if en_uso > 0 {
        let destino = reasignar_a.filter(|d| *d != id).ok_or_else(|| {
            Error::Validacion(format!(
                "Hay {en_uso} movimientos con este estado. Elige a qué estado pasan."
            ))
        })?;
        c.execute(
            "UPDATE gastos SET estado_id = ?1 WHERE estado_id = ?2",
            [destino, id],
        )?;
    }
    exigir_cambio(c.execute("DELETE FROM estados WHERE id = ?1", [id])?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Catalogo {
    Categorias,
    Fuentes,
}

impl Catalogo {
    fn tabla(self) -> &'static str {
        match self {
            Catalogo::Categorias => "categorias",
            Catalogo::Fuentes => "fuentes_ingreso",
        }
    }
}

pub fn listar_items(c: &Connection, cat: Catalogo) -> Resultado<Vec<Item>> {
    let mut s = c.prepare(&format!(
        "SELECT id, nombre FROM {} ORDER BY id",
        cat.tabla()
    ))?;
    let v = s
        .query_map([], |f| {
            Ok(Item {
                id: f.get(0)?,
                nombre: f.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn guardar_item(c: &Connection, cat: Catalogo, i: &Item) -> Resultado<Item> {
    i.validar()?;
    let t = cat.tabla();
    let id = match i.id {
        Some(id) => {
            let n = c
                .execute(
                    &format!("UPDATE {t} SET nombre = ?1 WHERE id = ?2"),
                    params![i.nombre.trim(), id],
                )
                .map_err(duplicado)?;
            exigir_cambio(n)?;
            id
        }
        None => {
            c.execute(
                &format!("INSERT INTO {t} (nombre) VALUES (?1)"),
                [i.nombre.trim()],
            )
            .map_err(duplicado)?;
            c.last_insert_rowid()
        }
    };
    Ok(Item {
        id: Some(id),
        nombre: i.nombre.trim().to_string(),
    })
}

/// Borra un elemento. Categorías: los gastos quedan sin categoría o pasan a `reasignar_a`.
/// Fuentes: si hay ingresos, exige `reasignar_a`.
pub fn borrar_item(
    c: &Connection,
    cat: Catalogo,
    id: i64,
    reasignar_a: Option<i64>,
) -> Resultado<()> {
    let destino = reasignar_a.filter(|d| *d != id);
    match cat {
        Catalogo::Categorias => {
            c.execute(
                "UPDATE gastos SET categoria_id = ?1 WHERE categoria_id = ?2",
                params![destino, id],
            )?;
            c.execute(
                "UPDATE recurrentes SET categoria_id = ?1 WHERE categoria_id = ?2",
                params![destino, id],
            )?;
        }
        Catalogo::Fuentes => {
            let en_uso: i64 = c.query_row(
                "SELECT COUNT(*) FROM ingresos WHERE fuente_id = ?1",
                [id],
                |f| f.get(0),
            )?;
            if en_uso > 0 {
                let d = destino.ok_or_else(|| {
                    Error::Validacion(format!(
                        "Hay {en_uso} ingresos con esta fuente. Elige a qué fuente pasan."
                    ))
                })?;
                c.execute(
                    "UPDATE ingresos SET fuente_id = ?1 WHERE fuente_id = ?2",
                    [d, id],
                )?;
            }
        }
    }
    exigir_cambio(c.execute(&format!("DELETE FROM {} WHERE id = ?1", cat.tabla()), [id])?)
}

/// Id de un elemento por nombre exacto; lo crea si no existe.
pub fn id_item(c: &Connection, cat: Catalogo, nombre: &str) -> Resultado<i64> {
    let t = cat.tabla();
    if let Some(id) = c
        .query_row(
            &format!("SELECT id FROM {t} WHERE nombre = ?1"),
            [nombre],
            |f| f.get(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    c.execute(&format!("INSERT INTO {t} (nombre) VALUES (?1)"), [nombre])?;
    Ok(c.last_insert_rowid())
}

/// Id de un estado por nombre exacto; lo crea (no pagado) si no existe.
pub fn id_estado(c: &Connection, nombre: &str) -> Resultado<i64> {
    if let Some(id) = c
        .query_row("SELECT id FROM estados WHERE nombre = ?1", [nombre], |f| {
            f.get(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    c.execute(
        "INSERT INTO estados (nombre, cuenta_pagado, orden) VALUES (?1, 0, 99)",
        [nombre],
    )?;
    Ok(c.last_insert_rowid())
}

// ---------- Importaciones ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Importacion {
    pub id: i64,
    pub fecha: String,
    pub archivo: String,
    pub huella: String,
    pub ok: bool,
    pub resumen: String,
}

pub fn registrar_importacion(
    c: &Connection,
    archivo: &str,
    huella: &str,
    ok: bool,
    resumen: &str,
    log: &str,
) -> Resultado<i64> {
    c.execute(
        "INSERT INTO importaciones (archivo, huella, ok, resumen, log) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![archivo, huella, ok, resumen, log],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn listar_importaciones(c: &Connection) -> Resultado<Vec<Importacion>> {
    let mut s = c.prepare(
        "SELECT id, fecha, archivo, huella, ok, resumen FROM importaciones ORDER BY id DESC",
    )?;
    let v = s
        .query_map([], |f| {
            Ok(Importacion {
                id: f.get(0)?,
                fecha: f.get(1)?,
                archivo: f.get(2)?,
                huella: f.get(3)?,
                ok: f.get(4)?,
                resumen: f.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Borra todos los datos (no los catálogos de estados/categorías/fuentes, que se reemplazan
/// aparte). Se usa al restaurar una exportación propia, siempre dentro de una transacción.
pub fn vaciar_todo(c: &Connection) -> Resultado<()> {
    c.execute_batch(
        "DELETE FROM gastos; DELETE FROM ingresos; DELETE FROM meses; DELETE FROM deudas;
         DELETE FROM recurrentes; DELETE FROM tarjetas; DELETE FROM estados; DELETE FROM categorias;
         DELETE FROM fuentes_ingreso; DELETE FROM reglas_comprobante;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abrir_memoria;
    use sueldapp_dominio::Decimal;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    fn nuevo_gasto(mes_id: i64, origen: Option<&str>) -> Gasto {
        Gasto {
            id: None,
            mes_id,
            concepto: "Internet".into(),
            monto: d("12500.50"),
            estado_id: 1,
            categoria_id: None,
            deuda_id: None,
            tarjeta_id: None,
            desglose: Some("=12500+0.5".into()),
            nota: String::new(),
            fuera_de_bloque: false,
            orden: 0,
            origen: origen.map(String::from),
            fecha_pago: None,
            recurrente_id: None,
            cargos: Decimal::ZERO,
            comprobantes: vec![],
            falta_comprobante: false,
        }
    }

    #[test]
    fn plan_de_deuda_se_guarda_y_sobrevive_a_reimportar() {
        let c = crate::abrir_memoria().unwrap();
        let base = Deuda {
            id: None,
            nombre: "Reloj".into(),
            total: Some(d("1019800")),
            ajuste: d("0"),
            saldada: false,
            notas: String::new(),
            origen: Some("Hoja!C3".into()),
            cuotas: Some(12),
            interes: Some(d("26.82")),
            interes_anual: true,
            primera: Some((2026, 11)),
            cargos: vec![],
        };
        let g = guardar_deuda(&c, &base).unwrap();
        assert_eq!(
            (g.interes, g.interes_anual, g.primera),
            (Some(d("26.82")), true, Some((2026, 11)))
        );
        let r = guardar_deuda(
            &c,
            &Deuda {
                cuotas: None,
                interes: None,
                interes_anual: false,
                primera: None,
                ..base.clone()
            },
        )
        .unwrap();
        assert_eq!(
            (r.cuotas, r.interes, r.interes_anual, r.primera),
            (g.cuotas, g.interes, true, g.primera)
        );
        let mut e = r;
        e.interes = Some(d("101"));
        assert!(guardar_deuda(&c, &e).is_err());
    }

    #[test]
    fn numero_de_cuotas_se_guarda_y_sobrevive_a_reimportar() {
        let c = crate::abrir_memoria().unwrap();
        let base = Deuda {
            id: None,
            nombre: "PC".into(),
            total: None,
            ajuste: d("0"),
            saldada: false,
            notas: String::new(),
            origen: Some("Hoja!B2".into()),
            cuotas: Some(12),
            interes: None,
            interes_anual: false,
            primera: None,
            cargos: vec![],
        };
        let g = guardar_deuda(&c, &base).unwrap();
        assert_eq!(g.cuotas, Some(12));
        // Reimportación: mismo origen, sin id ni número.
        let r = guardar_deuda(
            &c,
            &Deuda {
                cuotas: None,
                ..base.clone()
            },
        )
        .unwrap();
        assert_eq!((r.id, r.cuotas), (g.id, Some(12)));
        // Editar en la app sí puede quitarlo; cero no es válido.
        let mut e = r;
        e.cuotas = None;
        assert_eq!(guardar_deuda(&c, &e).unwrap().cuotas, None);
        e.cuotas = Some(0);
        assert!(guardar_deuda(&c, &e).is_err());
    }

    #[test]
    fn fecha_de_pago_se_guarda_y_sobrevive_a_reimportar() {
        let c = crate::abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        let mut g = nuevo_gasto(m, Some("Hoja!A1"));
        g.fecha_pago = Some("2026-11-23".into());
        let plan = guardar_recurrente(
            &c,
            &Recurrente {
                id: None,
                nombre: "Plan móvil".into(),
                factura: true,
                monto: d("45000"),
                dia_pago: Some(5),
                categoria_id: None,
                desde: (2026, 10),
                activa: true,
                notas: String::new(),
                generado: None,
            },
        )
        .unwrap();
        g.recurrente_id = plan.id;
        let guardado = guardar_gasto(&c, &g).unwrap();
        assert_eq!(guardado.fecha_pago.as_deref(), Some("2026-11-23"));
        // Reimportación: mismo origen, sin id ni fecha.
        let r = guardar_gasto(&c, &nuevo_gasto(m, Some("Hoja!A1"))).unwrap();
        assert_eq!(r.id, guardado.id);
        assert_eq!(r.fecha_pago.as_deref(), Some("2026-11-23"));
        assert_eq!(r.recurrente_id, plan.id);
        // Borrar la suscripción conserva el pago; restaurarla lo vuelve a enlazar.
        let (b, pagos) = borrar_recurrente(&c, plan.id.unwrap()).unwrap();
        assert_eq!(gasto(&c, r.id.unwrap()).unwrap().recurrente_id, None);
        assert_eq!(restaurar_recurrente(&c, &b, &pagos).unwrap(), plan);
        assert_eq!(gasto(&c, r.id.unwrap()).unwrap().recurrente_id, plan.id);
        // Editar en la app sí puede quitarla.
        let mut e = r;
        e.fecha_pago = None;
        assert_eq!(guardar_gasto(&c, &e).unwrap().fecha_pago, None);
    }

    #[test]
    fn cargos_se_guardan_se_restauran_y_sobreviven_a_reimportar() {
        let c = abrir_memoria().unwrap();
        let cargo = |tipo, nombre: &str, monto, cada| Cargo {
            tipo,
            nombre: nombre.into(),
            monto: d(monto),
            cada,
        };
        let base = Tarjeta {
            id: None,
            nombre: "Tarjeta Azul".into(),
            cupo: None,
            saldo: None,
            saldo_fecha: None,
            dia_corte: None,
            dia_pago: None,
            origen: Some("Hoja!A1".into()),
            cargos: vec![
                cargo(TipoCargo::Manejo, "Cuota de manejo", "25000", 3),
                cargo(TipoCargo::Seguro, "Vida", "8000.5", 1),
                cargo(TipoCargo::Seguro, "Robo", "2000", 1),
                cargo(TipoCargo::Comision, "Avance", "6900", 0),
            ],
        };
        let t = guardar_tarjeta(&c, &base).unwrap();
        assert_eq!(t.cargos, base.cargos);
        // Reimportación: mismo origen, sin id ni cargos.
        let sin = Tarjeta {
            cargos: vec![],
            ..base.clone()
        };
        assert_eq!(guardar_tarjeta(&c, &sin).unwrap().cargos, base.cargos);
        // Borrar se los lleva y restaurar los devuelve; editar en la app sí puede quitarlos.
        let (b, _) = borrar_tarjeta(&c, t.id.unwrap()).unwrap();
        let quedan = |c: &Connection| -> i64 {
            c.query_row("SELECT count(*) FROM cargos", [], |f| f.get(0))
                .unwrap()
        };
        assert_eq!(quedan(&c), 0);
        assert_eq!(restaurar_tarjeta(&c, &b, &[]).unwrap(), t);
        let mut e = t;
        e.cargos.truncate(1);
        assert_eq!(guardar_tarjeta(&c, &e).unwrap().cargos.len(), 1);
        assert_eq!(quedan(&c), 1);
        e.cargos[0].cada = 5;
        assert!(guardar_tarjeta(&c, &e).is_err());

        // En una cuota, la parte de cargos se conserva mientras la hoja traiga el mismo monto.
        let m = mes_nuevo(&c);
        let mut g = nuevo_gasto(m, Some("Hoja!B1"));
        g.cargos = d("500.50");
        guardar_gasto(&c, &g).unwrap();
        let mut hoja = nuevo_gasto(m, Some("Hoja!B1"));
        assert_eq!(guardar_gasto(&c, &hoja).unwrap().cargos, d("500.50"));
        hoja.monto = d("12000");
        assert_eq!(guardar_gasto(&c, &hoja).unwrap().cargos, Decimal::ZERO);
    }

    #[test]
    fn comprobantes_y_reglas() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        let comprobante = |x: &str| Comprobante {
            huella: x.repeat(64),
            nombre: format!("{x}.pdf"),
            tipo: TipoArchivo::Pdf,
            tamano: 10,
        };
        let mut g = nuevo_gasto(m, Some("Hoja!A1"));
        g.falta_comprobante = true;
        let id = guardar_gasto(&c, &g).unwrap().id.unwrap();
        let otro = guardar_gasto(&c, &nuevo_gasto(m, None)).unwrap();
        let v = vec![comprobante("b"), comprobante("a")];
        poner_comprobantes(&c, id, &v).unwrap();
        poner_comprobantes(&c, otro.id.unwrap(), &v[..1]).unwrap();
        // Cada gasto con los suyos, en su orden; reimportar no los toca.
        let r = guardar_gasto(&c, &nuevo_gasto(m, Some("Hoja!A1"))).unwrap();
        assert_eq!((&r.comprobantes, r.falta_comprobante), (&v, true));
        let todos = todos_gastos(&c).unwrap();
        assert_eq!(todos[1].comprobantes, v[..1]);
        assert_eq!(huellas_en_uso(&c).unwrap().len(), 2);
        // Borrar el gasto o el mes y deshacer los devuelve.
        let b = borrar_gasto(&c, id).unwrap();
        assert_eq!(huellas_en_uso(&c).unwrap().len(), 1);
        assert_eq!(restaurar_gasto(&c, &b).unwrap(), b);
        let mes = borrar_mes(&c, m).unwrap();
        assert!(huellas_en_uso(&c).unwrap().is_empty());
        restaurar_mes(&c, &mes).unwrap();
        assert_eq!(todos_gastos(&c).unwrap(), todos);

        let cat = listar_items(&c, Catalogo::Categorias).unwrap()[0]
            .id
            .unwrap();
        let (gral, de_cat) = (Ambito::General, Ambito::Categoria(cat));
        assert!(listar_reglas(&c).unwrap().is_empty());
        poner_regla(&c, gral, Some(Regla::Opcional)).unwrap();
        poner_regla(&c, de_cat, Some(Regla::Obligatorio)).unwrap();
        poner_regla(&c, gral, Some(Regla::Obligatorio)).unwrap();
        poner_regla(&c, de_cat, Some(Regla::NoPedir)).unwrap();
        assert_eq!(
            listar_reglas(&c).unwrap(),
            [(gral, Regla::Obligatorio), (de_cat, Regla::NoPedir)]
        );
        // Quitar una no quita la otra, y una referencia que no existe se rechaza.
        poner_regla(&c, de_cat, None).unwrap();
        assert_eq!(listar_reglas(&c).unwrap(), [(gral, Regla::Obligatorio)]);
        poner_regla(&c, gral, None).unwrap();
        assert!(listar_reglas(&c).unwrap().is_empty());
        assert!(poner_regla(&c, Ambito::Deuda(99), Some(Regla::Opcional)).is_err());
        // Una huella que no lo es no puede volverse una ruta.
        c.execute("UPDATE comprobantes SET huella = '../' || id", [])
            .unwrap();
        assert!(todos_gastos(&c).is_err());
    }

    fn mes_nuevo(c: &Connection) -> i64 {
        guardar_mes(
            c,
            &Mes {
                id: None,
                anio: 2026,
                mes: 10,
                cerrado: false,
            },
        )
        .unwrap()
        .id
        .unwrap()
    }

    #[test]
    fn crud_gasto_y_deshacer() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        let g = guardar_gasto(&c, &nuevo_gasto(m, None)).unwrap();
        assert_eq!(g.monto, d("12500.5"));
        let mut e = g.clone();
        e.monto = d("100");
        assert_eq!(guardar_gasto(&c, &e).unwrap().monto, d("100"));
        let borrado = borrar_gasto(&c, g.id.unwrap()).unwrap();
        assert!(gastos_de_mes(&c, m).unwrap().is_empty());
        restaurar_gasto(&c, &borrado).unwrap();
        assert_eq!(gastos_de_mes(&c, m).unwrap(), vec![borrado]);
    }

    #[test]
    fn upsert_por_origen() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        guardar_gasto(&c, &nuevo_gasto(m, Some("Nómina!L9"))).unwrap();
        guardar_gasto(&c, &nuevo_gasto(m, Some("Nómina!L9"))).unwrap();
        assert_eq!(todos_gastos(&c).unwrap().len(), 1);
    }

    #[test]
    fn mes_duplicado_se_reutiliza() {
        let c = abrir_memoria().unwrap();
        let a = mes_nuevo(&c);
        let b = mes_nuevo(&c);
        assert_eq!(a, b);
        assert_eq!(listar_meses(&c).unwrap().len(), 1);
    }

    #[test]
    fn borrar_mes_y_restaurar() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        guardar_gasto(&c, &nuevo_gasto(m, None)).unwrap();
        let completo = borrar_mes(&c, m).unwrap();
        assert!(todos_gastos(&c).unwrap().is_empty());
        restaurar_mes(&c, &completo).unwrap();
        assert_eq!(todos_gastos(&c).unwrap().len(), 1);
    }

    #[test]
    fn borrar_deuda_conserva_cuotas() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        let deu = guardar_deuda(
            &c,
            &Deuda {
                id: None,
                nombre: "PC".into(),
                total: Some(d("1000")),
                ajuste: d("0.68"),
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
        .unwrap();
        let mut g = nuevo_gasto(m, None);
        g.deuda_id = deu.id;
        let g = guardar_gasto(&c, &g).unwrap();
        let (borrada, cuotas) = borrar_deuda(&c, deu.id.unwrap()).unwrap();
        assert_eq!(gasto(&c, g.id.unwrap()).unwrap().deuda_id, None);
        restaurar_deuda(&c, &borrada, &cuotas).unwrap();
        assert_eq!(gasto(&c, g.id.unwrap()).unwrap().deuda_id, deu.id);
        assert_eq!(deuda(&c, deu.id.unwrap()).unwrap().ajuste, d("0.68"));
    }

    #[test]
    fn borrar_estado_en_uso_exige_reasignar() {
        let c = abrir_memoria().unwrap();
        let m = mes_nuevo(&c);
        let mut g = nuevo_gasto(m, None);
        g.estado_id = 2;
        guardar_gasto(&c, &g).unwrap();
        assert!(matches!(
            borrar_estado(&c, 2, None),
            Err(Error::Validacion(_))
        ));
        borrar_estado(&c, 2, Some(1)).unwrap();
        assert_eq!(todos_gastos(&c).unwrap()[0].estado_id, 1);
    }

    #[test]
    fn catalogo_duplicado() {
        let c = abrir_memoria().unwrap();
        let r = guardar_item(
            &c,
            Catalogo::Categorias,
            &Item {
                id: None,
                nombre: "Tarjetas".into(),
            },
        );
        assert!(matches!(r, Err(Error::Validacion(_))));
        borrar_item(&c, Catalogo::Fuentes, 3, None).unwrap();
        assert_eq!(listar_items(&c, Catalogo::Fuentes).unwrap().len(), 2);
    }
}
