-- Ficha de cada comprobante. El archivo está en la carpeta de comprobantes con el nombre de su huella.
CREATE TABLE comprobantes (
    id       INTEGER PRIMARY KEY,
    gasto_id INTEGER NOT NULL REFERENCES gastos (id) ON DELETE CASCADE,
    huella   TEXT NOT NULL,
    nombre   TEXT NOT NULL,
    tipo     TEXT NOT NULL CHECK (tipo IN ('pdf', 'png', 'jpg', 'webp')),
    tamano   INTEGER NOT NULL,
    UNIQUE (gasto_id, huella)
);
-- Se pagó sin el comprobante que la regla exigía.
ALTER TABLE gastos ADD COLUMN falta_comprobante INTEGER NOT NULL DEFAULT 0;
-- Cuándo pedir comprobante: 0 no pedir, 1 opcional, 2 obligatorio. Sin ninguna referencia: la general.
CREATE TABLE reglas_comprobante (
    id            INTEGER PRIMARY KEY,
    categoria_id  INTEGER UNIQUE REFERENCES categorias (id) ON DELETE CASCADE,
    deuda_id      INTEGER UNIQUE REFERENCES deudas (id) ON DELETE CASCADE,
    tarjeta_id    INTEGER UNIQUE REFERENCES tarjetas (id) ON DELETE CASCADE,
    recurrente_id INTEGER UNIQUE REFERENCES recurrentes (id) ON DELETE CASCADE,
    regla         INTEGER NOT NULL CHECK (regla IN (0, 1, 2)),
    CHECK ((categoria_id IS NOT NULL) + (deuda_id IS NOT NULL) + (tarjeta_id IS NOT NULL)
         + (recurrente_id IS NOT NULL) <= 1)
);
