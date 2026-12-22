//! Comprobantes de pago: qué archivos se aceptan y cuándo se piden.

use crate::Gasto;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TipoArchivo {
    Pdf,
    Png,
    Jpg,
    Webp,
}

impl TipoArchivo {
    pub const TODOS: [TipoArchivo; 4] = [
        TipoArchivo::Pdf,
        TipoArchivo::Png,
        TipoArchivo::Jpg,
        TipoArchivo::Webp,
    ];

    /// Como se guarda en la base, y la extensión del archivo.
    pub fn clave(self) -> &'static str {
        match self {
            TipoArchivo::Pdf => "pdf",
            TipoArchivo::Png => "png",
            TipoArchivo::Jpg => "jpg",
            TipoArchivo::Webp => "webp",
        }
    }

    pub fn de_clave(clave: &str) -> Option<TipoArchivo> {
        Self::TODOS.into_iter().find(|t| t.clave() == clave)
    }

    /// Por los primeros bytes (bastan 12): la extensión puede mentir.
    pub fn detectar(inicio: &[u8]) -> Option<TipoArchivo> {
        if inicio.starts_with(b"%PDF-") {
            Some(TipoArchivo::Pdf)
        } else if inicio.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(TipoArchivo::Png)
        } else if inicio.starts_with(b"\xff\xd8\xff") {
            Some(TipoArchivo::Jpg)
        } else if inicio.starts_with(b"RIFF") && inicio.get(8..12) == Some(b"WEBP") {
            Some(TipoArchivo::Webp)
        } else {
            None
        }
    }
}

/// Ficha de un comprobante; el archivo está en disco con el nombre de su huella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comprobante {
    /// SHA-256 en hexadecimal.
    pub huella: String,
    /// Nombre original, para reconocerlo y para guardar una copia.
    pub nombre: String,
    pub tipo: TipoArchivo,
    pub tamano: u64,
}

/// Una huella sirve como nombre de archivo: solo se aceptan 64 cifras hexadecimales.
pub fn huella_valida(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// De menos a más estricta.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Regla {
    #[default]
    NoPedir = 0,
    Opcional = 1,
    Obligatorio = 2,
}

impl Regla {
    pub const TODAS: [Regla; 3] = [Regla::NoPedir, Regla::Opcional, Regla::Obligatorio];

    pub fn de_numero(n: i64) -> Option<Regla> {
        Self::TODAS.into_iter().find(|r| *r as i64 == n)
    }
}

/// A qué pagos se aplica una regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ambito {
    General,
    Categoria(i64),
    Deuda(i64),
    Tarjeta(i64),
    Recurrente(i64),
}

/// Regla de un pago: la más estricta de sus excepciones o, sin ninguna, la general.
pub fn regla_de(g: &Gasto, reglas: &[(Ambito, Regla)]) -> Regla {
    let general = reglas
        .iter()
        .find(|(a, _)| *a == Ambito::General)
        .map_or(Regla::NoPedir, |x| x.1);
    reglas
        .iter()
        .filter(|(a, _)| match a {
            Ambito::General => false,
            Ambito::Categoria(id) => g.categoria_id == Some(*id),
            Ambito::Deuda(id) => g.deuda_id == Some(*id),
            Ambito::Tarjeta(id) => g.tarjeta_id == Some(*id),
            Ambito::Recurrente(id) => g.recurrente_id == Some(*id),
        })
        .map(|x| x.1)
        .max()
        .unwrap_or(general)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_el_tipo_por_el_contenido() {
        let t = TipoArchivo::detectar;
        assert_eq!(t(b"%PDF-1.7\n"), Some(TipoArchivo::Pdf));
        assert_eq!(t(b"\x89PNG\r\n\x1a\n...."), Some(TipoArchivo::Png));
        assert_eq!(t(b"\xff\xd8\xff\xe0"), Some(TipoArchivo::Jpg));
        assert_eq!(t(b"RIFF\0\0\0\0WEBPVP8 "), Some(TipoArchivo::Webp));
        assert_eq!(t(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(t(b"MZ\x90"), None);
        assert_eq!(t(b""), None);
    }

    #[test]
    fn solo_huellas_que_sirven_de_nombre() {
        assert!(huella_valida(&"a1".repeat(32)));
        assert!(!huella_valida(&"A1".repeat(32)));
        assert!(!huella_valida("../../etc/passwd"));
    }

    #[test]
    fn gana_la_excepcion_mas_estricta() {
        let mut g = crate::gasto_de_prueba("Cuota", crate::Dinero::ONE);
        g.categoria_id = Some(1);
        g.deuda_id = Some(7);
        let r = |v: &[(Ambito, Regla)]| regla_de(&g, v);
        assert_eq!(r(&[]), Regla::NoPedir);
        let general = (Ambito::General, Regla::Obligatorio);
        assert_eq!(r(&[general]), Regla::Obligatorio);
        // Una excepción puede relajar la general.
        let categoria = (Ambito::Categoria(1), Regla::NoPedir);
        assert_eq!(r(&[general, categoria]), Regla::NoPedir);
        let deuda = (Ambito::Deuda(7), Regla::Opcional);
        assert_eq!(r(&[general, categoria, deuda]), Regla::Opcional);
        // La de otra deuda, o una tarjeta con el mismo número, no cuenta.
        let ajenas = [
            (Ambito::Deuda(8), Regla::Obligatorio),
            (Ambito::Tarjeta(7), Regla::Obligatorio),
        ];
        assert_eq!(r(&ajenas), Regla::NoPedir);
    }
}
