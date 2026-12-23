//! Tipos y reglas de negocio de Sueldapp. Sin IO: todo cálculo de dinero vive aquí.

pub mod calculos;
pub mod comprobantes;
pub mod estadisticas;
pub mod formato;
pub mod paginacion;
pub mod texto;

pub use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Monto exacto en COP. Nunca `f64`.
pub type Dinero = Decimal;

/// Año y mes (1–12).
pub type Periodo = (i32, u32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mes {
    pub id: Option<i64>,
    pub anio: i32,
    pub mes: u32,
    pub cerrado: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estado {
    pub id: Option<i64>,
    pub nombre: String,
    /// Si cuenta para el "pagado" (SubTotal) del mes y de las deudas.
    pub cuenta_pagado: bool,
    pub orden: i64,
}

/// Elemento de un catálogo simple (categorías, fuentes de ingreso).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: Option<i64>,
    pub nombre: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gasto {
    pub id: Option<i64>,
    pub mes_id: i64,
    pub concepto: String,
    pub monto: Dinero,
    pub estado_id: i64,
    pub categoria_id: Option<i64>,
    pub deuda_id: Option<i64>,
    pub tarjeta_id: Option<i64>,
    /// Fórmula original de la hoja, p. ej. `=49900*2`.
    pub desglose: Option<String>,
    pub nota: String,
    /// Fila de la hoja fuera de cualquier bloque mensual: no cuenta en los totales del mes.
    pub fuera_de_bloque: bool,
    pub orden: i64,
    /// Celda de origen en el `.ods` (`Nómina!L163`); `None` si se creó en la app.
    pub origen: Option<String>,
    /// Fecha de pago de la cuota o gasto, `AAAA-MM-DD`.
    pub fecha_pago: Option<String>,
    /// Suscripción o factura que creó este pago.
    pub recurrente_id: Option<i64>,
    /// Parte del monto que son cargos del banco (seguros, manejo…): se paga, pero no baja la deuda.
    pub cargos: Dinero,
    pub comprobantes: Vec<comprobantes::Comprobante>,
    /// Se pagó sin el comprobante que la regla exigía.
    pub falta_comprobante: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ingreso {
    pub id: Option<i64>,
    pub mes_id: i64,
    pub fuente_id: i64,
    pub monto: Dinero,
    pub desglose: Option<String>,
    pub nota: String,
    pub origen: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deuda {
    pub id: Option<i64>,
    pub nombre: String,
    pub total: Option<Dinero>,
    /// Monto que se suma al pagado sin cuota asociada (ajustes de la hoja).
    pub ajuste: Dinero,
    pub saldada: bool,
    pub notas: String,
    pub origen: Option<String>,
    /// Número total de cuotas, si se conoce.
    pub cuotas: Option<u32>,
    /// Interés en porcentaje (2,1 = 2,1 %); mensual o, con `interes_anual`, efectivo anual.
    pub interes: Option<Dinero>,
    pub interes_anual: bool,
    /// Mes de la primera cuota.
    pub primera: Option<Periodo>,
    pub cargos: Vec<Cargo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tarjeta {
    pub id: Option<i64>,
    pub nombre: String,
    pub cupo: Option<Dinero>,
    /// Lo que se debe hoy: el saldo anotado menos los pagos hechos desde entonces.
    pub saldo: Option<Dinero>,
    /// Día en que se anotó el saldo, `AAAA-MM-DD`.
    pub saldo_fecha: Option<String>,
    pub dia_corte: Option<u8>,
    pub dia_pago: Option<u8>,
    pub origen: Option<String>,
    pub cargos: Vec<Cargo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TipoCargo {
    Manejo,
    Comision,
    Seguro,
}

impl TipoCargo {
    pub const TODOS: [TipoCargo; 3] = [TipoCargo::Manejo, TipoCargo::Comision, TipoCargo::Seguro];

    /// Como se guarda en la base y en la exportación.
    pub fn clave(self) -> &'static str {
        match self {
            TipoCargo::Manejo => "manejo",
            TipoCargo::Comision => "comision",
            TipoCargo::Seguro => "seguro",
        }
    }

    pub fn de_clave(clave: &str) -> Option<TipoCargo> {
        Self::TODOS.into_iter().find(|t| t.clave() == clave)
    }
}

/// Lo que el banco cobra aparte en una deuda o tarjeta: cuota de manejo, comisión o seguro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cargo {
    pub tipo: TipoCargo,
    pub nombre: String,
    pub monto: Dinero,
    /// Cada cuántos meses se cobra (uno de `CADA`); 0 = por uso o una sola vez.
    pub cada: u32,
}

impl Cargo {
    pub const CADA: [u32; 4] = [1, 3, 12, 0];
}

/// Suscripción o factura que se repite cada mes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recurrente {
    pub id: Option<i64>,
    pub nombre: String,
    /// `true`: factura o contrato; `false`: suscripción.
    pub factura: bool,
    pub monto: Dinero,
    pub dia_pago: Option<u8>,
    pub categoria_id: Option<i64>,
    /// Primer mes que se paga.
    pub desde: Periodo,
    /// En pausa (`false`) no crea pagos.
    pub activa: bool,
    pub notas: String,
    /// Último mes cuyo pago ya se creó: así un pago borrado no vuelve a aparecer.
    pub generado: Option<Periodo>,
}

/// Error de validación con mensaje para el usuario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalido(pub String);

impl std::fmt::Display for Invalido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Invalido {}

fn no_vacio(texto: &str, campo: &str) -> Result<(), Invalido> {
    if texto.trim().is_empty() {
        return Err(Invalido(format!("Escribe {campo}.")));
    }
    Ok(())
}

fn no_negativo(monto: Dinero, campo: &str) -> Result<(), Invalido> {
    if monto.is_sign_negative() && !monto.is_zero() {
        return Err(Invalido(format!("{campo} no puede ser negativo.")));
    }
    Ok(())
}

fn dia_valido(dia: Option<u8>, campo: &str) -> Result<(), Invalido> {
    match dia {
        Some(d) if !(1..=31).contains(&d) => {
            Err(Invalido(format!("{campo} debe estar entre 1 y 31.")))
        }
        _ => Ok(()),
    }
}

impl Mes {
    pub fn validar(&self) -> Result<(), Invalido> {
        if !(2000..=2100).contains(&self.anio) {
            return Err(Invalido("El año debe estar entre 2000 y 2100.".into()));
        }
        if !(1..=12).contains(&self.mes) {
            return Err(Invalido("El mes debe estar entre 1 y 12.".into()));
        }
        Ok(())
    }
}

impl Gasto {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.concepto, "el concepto")?;
        no_negativo(self.monto, "El monto")?;
        match &self.fecha_pago {
            Some(f) if !formato::fecha_valida(f) => {
                return Err(Invalido("La fecha de pago no es válida.".into()))
            }
            _ => {}
        }
        if self.cargos < Dinero::ZERO || self.cargos > self.monto {
            return Err(Invalido(
                "Los cargos no pueden ser mayores que el monto.".into(),
            ));
        }
        Ok(())
    }
}

impl Ingreso {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_negativo(self.monto, "El monto")
    }
}

impl Deuda {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.nombre, "el nombre de la deuda")?;
        if let Some(t) = self.total {
            no_negativo(t, "El total")?;
        }
        if self.cuotas == Some(0) {
            return Err(Invalido("El número de cuotas debe ser 1 o más.".into()));
        }
        if let Some(i) = self.interes {
            if i < Dinero::ZERO || i > Dinero::ONE_HUNDRED {
                return Err(Invalido("El interés debe estar entre 0 y 100 %.".into()));
            }
        }
        if let Some((a, m)) = self.primera {
            if !(2000..=2100).contains(&a) || !(1..=12).contains(&m) {
                return Err(Invalido("El mes de la primera cuota no es válido.".into()));
            }
        }
        self.cargos.iter().try_for_each(Cargo::validar)
    }

    /// Cuotas del plan: hace falta el total y el número de cuotas. Sin interés, partes iguales.
    pub fn plan(&self) -> Vec<Dinero> {
        match (self.total, self.cuotas) {
            (Some(t), Some(n)) => calculos::plan_cuotas(
                t,
                n,
                calculos::tasa_mensual(self.interes.unwrap_or_default(), self.interes_anual),
            ),
            _ => Vec::new(),
        }
    }

    /// Lo que se paga al final: con interés, la suma del plan; sin él, el total.
    pub fn total_a_pagar(&self) -> Option<Dinero> {
        match self.interes {
            Some(i) if !i.is_zero() && !self.plan().is_empty() => Some(self.plan().iter().sum()),
            _ => self.total,
        }
    }
}

impl Tarjeta {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.nombre, "el nombre de la tarjeta")?;
        if let Some(c) = self.cupo {
            no_negativo(c, "El cupo")?;
        }
        dia_valido(self.dia_corte, "El día de corte")?;
        dia_valido(self.dia_pago, "El día de pago")?;
        self.cargos.iter().try_for_each(Cargo::validar)
    }
}

impl Cargo {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(
            &self.nombre,
            match self.tipo {
                TipoCargo::Manejo => "el nombre de la cuota de manejo",
                TipoCargo::Comision => "el nombre de la comisión",
                TipoCargo::Seguro => "el nombre del seguro",
            },
        )?;
        no_negativo(self.monto, "El monto")?;
        if !Self::CADA.contains(&self.cada) {
            return Err(Invalido("Elige cada cuánto se cobra.".into()));
        }
        Ok(())
    }
}

impl Recurrente {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.nombre, "el nombre de la suscripción o factura")?;
        no_negativo(self.monto, "El monto")?;
        dia_valido(self.dia_pago, "El día de pago")?;
        if !(2000..=2100).contains(&self.desde.0) || !(1..=12).contains(&self.desde.1) {
            return Err(Invalido("El primer mes no es válido.".into()));
        }
        Ok(())
    }

    /// Fecha de pago (`AAAA-MM-DD`) en un mes; si el mes no tiene ese día, su último día.
    pub fn fecha_pago(&self, (anio, mes): Periodo) -> Option<String> {
        (1..=self.dia_pago?)
            .rev()
            .map(|d| format!("{anio:04}-{mes:02}-{d:02}"))
            .find(|f| formato::fecha_valida(f))
    }
}

impl Item {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.nombre, "un nombre")
    }
}

impl Estado {
    pub fn validar(&self) -> Result<(), Invalido> {
        no_vacio(&self.nombre, "un nombre")
    }
}

pub const NOMBRES_MES: [&str; 12] = [
    "Enero",
    "Febrero",
    "Marzo",
    "Abril",
    "Mayo",
    "Junio",
    "Julio",
    "Agosto",
    "Septiembre",
    "Octubre",
    "Noviembre",
    "Diciembre",
];

#[cfg(test)]
pub(crate) use tests::gasto as gasto_de_prueba;

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    pub(crate) fn gasto(concepto: &str, monto: Dinero) -> Gasto {
        Gasto {
            id: None,
            mes_id: 1,
            concepto: concepto.into(),
            monto,
            estado_id: 1,
            categoria_id: None,
            deuda_id: None,
            tarjeta_id: None,
            desglose: None,
            nota: String::new(),
            fuera_de_bloque: false,
            orden: 0,
            origen: None,
            fecha_pago: None,
            recurrente_id: None,
            cargos: Dinero::ZERO,
            comprobantes: vec![],
            falta_comprobante: false,
        }
    }

    #[test]
    fn valida_gasto() {
        assert!(gasto("Internet", dec!(12500)).validar().is_ok());
        assert!(gasto("  ", dec!(1)).validar().is_err());
        assert!(gasto("Tigo", dec!(-1)).validar().is_err());
        let mut g = gasto("Cuota", dec!(1));
        g.fecha_pago = Some("2026-11-23".into());
        assert!(g.validar().is_ok());
        g.fecha_pago = Some("23/11/2026".into());
        assert!(g.validar().is_err());
        g.fecha_pago = None;
        g.cargos = dec!(2);
        assert!(g.validar().is_err());
    }

    #[test]
    fn recurrente_valida_y_da_su_fecha() {
        let mut r = Recurrente {
            id: None,
            nombre: "Plan móvil".into(),
            factura: true,
            monto: dec!(45000),
            dia_pago: Some(31),
            categoria_id: None,
            desde: (2026, 12),
            activa: true,
            notas: String::new(),
            generado: None,
        };
        assert!(r.validar().is_ok());
        assert_eq!(r.fecha_pago((2026, 12)).unwrap(), "2026-12-31");
        assert_eq!(r.fecha_pago((2027, 2)).unwrap(), "2027-02-28");
        assert_eq!(r.fecha_pago((2028, 2)).unwrap(), "2028-02-29");
        r.dia_pago = None;
        assert_eq!(r.fecha_pago((2027, 2)), None);
        r.dia_pago = Some(0);
        assert!(r.validar().is_err());
        r.dia_pago = None;
        r.desde = (26, 12);
        assert!(r.validar().is_err());
    }

    #[test]
    fn valida_mes_y_tarjeta() {
        let m = Mes {
            id: None,
            anio: 2026,
            mes: 13,
            cerrado: false,
        };
        assert!(m.validar().is_err());
        let t = Tarjeta {
            id: None,
            nombre: "Tarjeta Azul".into(),
            cupo: None,
            saldo: None,
            saldo_fecha: None,
            dia_corte: Some(32),
            dia_pago: None,
            origen: None,
            cargos: vec![],
        };
        assert!(t.validar().is_err());
    }
}
