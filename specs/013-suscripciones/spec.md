# Spec: Suscripciones y facturas recurrentes

Pedido del usuario: un apartado exclusivo para suscripciones y facturas que se repiten cada mes, como
el plan móvil, para no tener que crear el gasto a mano todos los meses.

## Requisitos

- FR-1301: Una suscripción o factura tiene nombre, tipo, monto al mes, día de pago opcional, categoría,
  primer mes, notas y si está activa o en pausa.
- FR-1302: La app crea sola un pago pendiente por mes, desde el primero hasta el mes siguiente al
  actual, para que las alertas avisen antes de que cambie el mes. Si la app estuvo cerrada varios meses,
  se pone al día al abrirla.
- FR-1303: Cada pago es un gasto normal enlazado a su suscripción. Un pago borrado no se vuelve a crear.
- FR-1304: Si en el mes ya hay un gasto con el mismo nombre (sin distinguir tildes ni mayúsculas), se
  enlaza en vez de repetirlo.
- FR-1305: Editar cambia los pagos pendientes desde el mes actual, salvo los datos que la persona cambió
  a mano en cada pago. Lo pagado y los meses pasados no cambian.
- FR-1306: Poner en pausa o borrar quita los pagos pendientes de los meses siguientes; los demás se
  conservan. Al reanudar no se crean los meses en pausa.
- FR-1307: Guardar y borrar se pueden deshacer por completo.
- FR-1308: La sección muestra lo que cuestan las activas al mes y al año, separado por tipo.
- FR-1309: Si el mes no tiene el día de pago (31 en febrero), se usa su último día.
- FR-1310: Se conserva al exportar, restaurar y reimportar; las exportaciones anteriores se restauran
  sin suscripciones.

## Fuera de alcance

- Cobros que no son mensuales (anuales, semanales). Anotado en `docs/ideas.md`.
