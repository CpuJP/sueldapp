-- Suscripciones y facturas que se repiten cada mes. `desde` y `generado` (último mes con su pago
-- ya creado) van como AAAA-MM. Cada pago es un gasto normal enlazado por `recurrente_id`.
CREATE TABLE recurrentes (
    id           INTEGER PRIMARY KEY,
    nombre       TEXT NOT NULL,
    factura      INTEGER NOT NULL DEFAULT 0,
    monto        TEXT NOT NULL,
    dia_pago     INTEGER CHECK (dia_pago BETWEEN 1 AND 31),
    categoria_id INTEGER REFERENCES categorias (id) ON DELETE SET NULL,
    desde        TEXT NOT NULL,
    activa       INTEGER NOT NULL DEFAULT 1,
    notas        TEXT NOT NULL DEFAULT '',
    generado     TEXT
);
ALTER TABLE gastos ADD COLUMN recurrente_id INTEGER REFERENCES recurrentes (id) ON DELETE SET NULL;
CREATE INDEX gastos_recurrente ON gastos (recurrente_id);
