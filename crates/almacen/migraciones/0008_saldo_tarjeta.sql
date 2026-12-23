-- El saldo de una tarjeta es el que se anotó. `pagado_base`: lo que ya se había pagado al anotarlo; los
-- pagos posteriores se restan al leer. Vacío: se completa al abrir la base.
ALTER TABLE tarjetas ADD COLUMN pagado_base TEXT;
-- Día en que se anotó el saldo, `AAAA-MM-DD`.
ALTER TABLE tarjetas ADD COLUMN saldo_fecha TEXT;
