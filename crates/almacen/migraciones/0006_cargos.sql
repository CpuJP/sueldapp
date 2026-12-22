-- Cargos del banco en una deuda o tarjeta. `cada`: cada cuántos meses se cobra; 0 = por uso o una vez.
CREATE TABLE cargos (
    id         INTEGER PRIMARY KEY,
    deuda_id   INTEGER REFERENCES deudas (id) ON DELETE CASCADE,
    tarjeta_id INTEGER REFERENCES tarjetas (id) ON DELETE CASCADE,
    tipo       TEXT NOT NULL CHECK (tipo IN ('manejo', 'comision', 'seguro')),
    nombre     TEXT NOT NULL,
    monto      TEXT NOT NULL,
    cada       INTEGER NOT NULL CHECK (cada IN (0, 1, 3, 12)),
    CHECK ((deuda_id IS NULL) <> (tarjeta_id IS NULL))
);
CREATE INDEX cargos_deuda ON cargos (deuda_id);
CREATE INDEX cargos_tarjeta ON cargos (tarjeta_id);
-- Parte del monto de una cuota que son cargos: se paga, pero no baja la deuda.
ALTER TABLE gastos ADD COLUMN cargos TEXT NOT NULL DEFAULT '0';
