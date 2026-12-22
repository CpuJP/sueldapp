# Spec: Cuota de manejo, comisiones y seguros

Pedido del usuario: en las deudas, préstamos y tarjetas, un apartado para anotar si tienen cuota de
manejo, comisiones y seguros. De comisiones y seguros puede haber varios.

## Requisitos

- FR-1401: Una deuda o tarjeta puede tener una cuota de manejo y tantas comisiones y seguros como haga
  falta. Cada comisión o seguro tiene nombre; todos tienen monto y cada cuánto se cobran: cada mes, cada
  3 meses, cada año, o por uso o una vez.
- FR-1402: La deuda o tarjeta muestra cada cargo y cuánto suman al mes y al año. Los que son por uso o de
  una vez se muestran, pero no se suman.
- FR-1403: Los cargos de cada mes se suman a las cuotas que crea la app desde el plan de la deuda
  (decisión del usuario). Sin plan (total y número de cuotas) no cambian ninguna cuota.
- FR-1404: Cada cuota guarda qué parte es cargo. Esa parte cuenta como gasto del mes, pero no baja la
  deuda: pagado, pendiente y progreso son exactos.
- FR-1405: Al cambiar los cargos se actualizan las cuotas pendientes desde el mes actual que siguen el
  plan. No cambian las pagadas, las de meses pasados ni las que la persona escribió con otro monto.
  Se puede deshacer.
- FR-1406: En las tarjetas los cargos son informativos: no crean ni cambian gastos, porque suelen venir
  en el extracto.
- FR-1407: Se conservan al exportar, restaurar, reimportar, borrar y deshacer. Las exportaciones
  anteriores se restauran sin cargos.

## Fuera de alcance

- Cargos en porcentaje (del avance o del saldo). Anotado en `docs/ideas.md`.
- Sumar a una cuota los cargos trimestrales, anuales o por uso.
