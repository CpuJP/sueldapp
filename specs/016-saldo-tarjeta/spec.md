# Spec: El saldo de la tarjeta baja con los pagos

Pedido del usuario: ya pagó la tarjeta y el saldo y el disponible siguieron iguales, porque el saldo se
escribía a mano y registrar un pago no lo cambiaba.

Amplía FR-001b de la spec 001: el saldo se sigue anotando a mano, pero los pagos lo bajan.

## Requisitos

- FR-1601: Saldo actual = saldo anotado − pagos de la tarjeta pagados después de anotarlo. El
  disponible y el porcentaje de uso salen de ese saldo.
- FR-1602: Desmarcar, borrar, cambiar el monto o deshacer un pago se refleja en el saldo sin otro paso.
- FR-1603: Anotar un saldo nuevo manda: ya cuenta todo lo pagado hasta ese momento. La tarjeta muestra
  la fecha en que se anotó.
- FR-1604: Cambiar otro dato de la tarjeta no altera el saldo ni su fecha.
- FR-1605: Al actualizar la app, el saldo que ya estaba anotado se queda igual.
- FR-1606: Exportar, restaurar, importar la plantilla o borrar la tarjeta y deshacer no restan un pago
  dos veces. Las exportaciones anteriores se restauran sin fecha.
- FR-1607: Pagar más de lo que se debe deja un saldo negativo: es a favor.

## Diseño

La base guarda el saldo anotado y cuánto se había pagado en ese momento (`pagado_base`). El saldo actual
se calcula al leer la tarjeta, así que ningún camino que cambie un pago tiene que tocarlo.

## Fuera de alcance

- Subir el saldo con las compras, los intereses o las comisiones: la app no los conoce. Se corrige
  anotando el saldo que muestra el banco.
- Distinguir un pago viejo que se registra tarde: si se marca como pagado después de anotar el saldo,
  también lo baja.
