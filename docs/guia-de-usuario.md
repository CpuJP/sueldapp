# Guía de usuario de Sueldapp

Sueldapp reemplaza tu hoja de cálculo de ingresos y gastos. Todo se guarda solo en tu equipo y la
app nunca se conecta a internet.

> Las imágenes de esta guía usan **datos de demostración**, no tus datos.

## 1. Primer uso: traer tu hoja

1. Abre Sueldapp y ve a **Importar y exportar** (Alt + 9). Pulsa **Elegir archivo e importar**.
2. Elige tu archivo `Ingreso-Egreso.ods`. La app solo lo lee; tu archivo no cambia.
3. Lee el informe. Si dice **Importación correcta**, todos los totales coinciden con la hoja.
   Si hay diferencias, no se guarda nada y el informe muestra cuáles son.

![Importar y exportar](capturas/datos-claro.png)

## 2. Tablero

Es lo primero que ves al abrir la app. Resume todo tu dinero en el periodo que elijas arriba:

- **Botón del periodo (con el calendario):** elige un acceso rápido (hasta hoy, este mes, últimos 3,
  6 o 12 meses, este año, año pasado, todo) o marca en el calendario el mes inicial y el final, y
  pulsa **Aplicar**. Con las flechas cambias de año; los meses sin datos se ven más tenues.
- **Años:** un clic en un año muestra ese año completo.

- **Arriba:** cuánto te sobró o faltó, tus ingresos y gastos, y cuántos meses tuvieron sobrante o
  faltante.
- **Promedios y extremos:** tu ingreso y gasto promedio al mes, el mejor mes, el más ajustado, el
  mes con más gasto y lo que aún debes.
- **Gráficos:** ingresos y gastos por mes, lo que sobra o falta cada mes (azul si sobra, rojo si
  falta) y el saldo acumulado. Pasa el puntero sobre un mes para ver sus cifras.

![Cifras de un mes al pasar el puntero](capturas/tooltip-oscuro.png)
- **¿En qué se va el dinero?:** deudas, tarjetas y otros gastos; también por categoría, por estado,
  por concepto y los gastos más grandes.
- **Ver los datos de los gráficos en tabla:** todas las cifras en una tabla.
- **Personalizar:** edita el tablero directamente:
  - Arrastra un módulo para cambiarlo de lugar; una línea muestra dónde caerá.
  - Arrastra su borde derecho para cambiar el ancho y el inferior para cambiar el tamaño.
  - Pulsa **−** para quitarlo y **Añadir módulo** para recuperarlo.
  - **Editar** cambia título, ancho, tamaño, vista y lugar, también con teclado.
  - Arriba eliges el espacio entre módulos o **Restablecer**. Todo se guarda solo.

![Tablero](capturas/tablero-claro.png)
![Gráficos del tablero](capturas/tablero-2-claro.png)
![Tablero en modo oscuro](capturas/tablero-2-oscuro.png)

## 3. Resumen del mes

Muestra cuánto te queda este mes y qué falta por pagar.

- **Te queda este mes:** tus ingresos menos todos los gastos del mes. Si es negativo, sale en
  rojo y con signo menos.
- **Ingresos, Gastos del mes, Ya pagado y Por pagar:** las cifras del mes.
- **Próximos pagos:** los gastos que aún no has pagado. Pulsa **Marcar pagado** y listo. Si te
  equivocas, pulsa **Deshacer** en el aviso que aparece abajo a la derecha.
- **Mes hecho:** cuando pagas lo último de un mes, la app pregunta si quieres marcarlo como hecho.
  Si dices que no, el mes queda como **Todo pagado** con el botón **Marcar como hecho**. Con pagos
  pendientes no se puede marcar, y si un mes hecho vuelve a tener uno, deja de estar hecho y te
  avisa. Los gastos con estado **No** o **Aplazado** no cuentan como pendientes. Para corregir meses
  anteriores, ve a ese mes (o búscalo en la vista **Año**, que muestra el estado de cada uno) y usa
  **Editar mes**.
- Con las flechas, o con **Alt + ←/→**, cambias de mes. **Año** muestra el resumen de todo el año.

![Resumen](capturas/resumen-claro.png)
![Resumen en modo oscuro](capturas/resumen-oscuro.png)
![Resumen del año](capturas/resumen-anio-claro.png)

## 3.1. Meses

Reúne todos tus meses con un distintivo de estado: los **Hecho** y **Todo pagado** llevan un visto
verde, y los que tienen pagos pendientes, un reloj con cuántos faltan. Se agrupan en por confirmar,
con pagos pendientes y hechos, cada uno con lo pagado y lo que falta. **Ver mes** lo abre en Resumen.

- **Atrasado:** un mes ya pasado con pagos pendientes, salvo los que aún tienen fecha de pago futura.
- **Falta por pagar:** no cuenta los gastos **No** ni **Aplazado**, por eso puede ser menor que el
  **Por pagar** de Resumen.

El **Tablero** muestra estas mismas cifras para el periodo elegido, en **Estado de los meses**, y su
tabla mes a mes incluye el distintivo.

## 4. Movimientos

Aquí ves todos tus gastos de todos los meses.

- Escribe en **Buscar**. No importan las mayúsculas ni las tildes.
- Filtra por año, mes, estado, categoría, deuda, tarjeta o comprobante.
- Haz clic en una fila, o pulsa **Enter** sobre ella, para editarla.
- Los movimientos aparecen del mes más reciente al más antiguo, de 10 en 10. Abajo de cada lista
  están **Anterior**, **Siguiente** y **Por página** (10, 25 o 50); la elección vale para todas
  las listas.
- **Nuevo gasto** crea un gasto. Al escribir un monto, los puntos de miles se ponen solos (`4.200.000`); la coma separa los centavos (máximo 2). El punto del teclado numérico se convierte en coma.

![Movimientos](capturas/movimientos-claro.png)
![Editar un gasto](capturas/dialogo-gasto-oscuro.png)

## 4.1. Comprobantes de pago

Guarda la factura, el recibo o el pantallazo de cada pago: PDF, PNG, JPG o WebP, de hasta 25 MB. Un
pago puede tener varios.

- **Que la app los pida:** en **Ajustes → Comprobantes de pago** elige qué pasa al marcar un pago como
  pagado. Al principio está en *No pedir*.
  - *Opcional:* te ofrece adjuntarlo y puedes seguir sin él.
  - *Obligatorio:* también puedes pulsar **Pagar sin comprobante**, pero el pago queda con la etiqueta
    **Falta comprobante** hasta que lo adjuntes.
  - Con **Añadir una excepción** le das su propia regla a una categoría, deuda, tarjeta o suscripción. Si
    un pago cumple varias, gana la más estricta. Cambiar las reglas no señala pagos anteriores.
- **Adjuntar en cualquier momento:** abre el pago y usa **Elegir archivo**. Después pulsa **Guardar**.
- **Encontrarlo rápido:** en **Movimientos**, el filtro **Comprobante** muestra los que lo tienen o los que
  les falta, y **Buscar** también mira el nombre del archivo. El botón del clip en la fila lo abre.
- En el pago puedes **ver** el archivo, **guardar una copia** con su nombre original o **quitarlo**.

La app guarda su propia copia en tu equipo: puedes borrar el archivo original. Al quitar un comprobante o
borrar un pago, el archivo se conserva para poder deshacer. Para liberar ese espacio, usa **Quitar
archivos sin uso** en Ajustes; eso no se puede deshacer.

![Pedir el comprobante al pagar](capturas/comprobante-cargado.png)
![Pagos con comprobante](capturas/comprobantes-movimientos.png)
![Reglas de los comprobantes](capturas/comprobantes-ajustes.png)

## 5. Deudas

Cada deuda muestra cuánto has pagado, cuánto falta, el porcentaje, las cuotas pagadas y el mes en
que terminas.

- Para que una cuota sume al pagado, en el gasto elige **Cuota de la deuda**.
- Para anotar cuándo se paga una cuota, escribe la **Fecha de pago** del gasto (día/mes/año, por
  ejemplo 23/11/2026). Aparece junto a la cuota en la deuda. Crea cada cuota en su mes para
  programar pagos futuros.
- Si pagaste de más, la app lo muestra como "Pagado de más".
- **Número de cuotas:** si lo sabes, escríbelo al crear o editar la deuda. Así se muestra
  "Cuotas pagadas: 3 de 12" y el fin estimado se calcula contando desde la primera cuota, aunque
  aún no hayas registrado las demás. Déjalo vacío si no lo sabes.
- **Primera cuota e interés:** elige el mes y el año de la primera cuota y, si tiene, el interés en
  porcentaje, mensual o efectivo anual. El formulario muestra al momento la cuota, el total a pagar
  y los intereses (cuota fija, la última ajusta los centavos). Con **Crear las cuotas que faltan**,
  al guardar se crea una cuota pendiente por mes desde la primera hasta la última; los meses que ya
  tienen una cuota de esa deuda no se tocan, y el aviso permite **Deshacer**. Con interés, el
  pagado y lo pendiente se comparan con el total a pagar.
- **Cuota de manejo, comisiones y seguros:** abre ese apartado en el formulario y escribe los que
  tenga tu deuda o préstamo. Con **Añadir comisión** y **Añadir seguro** pones tantos como necesites, y
  en cada uno eliges si se cobra cada mes, cada 3 meses, cada año, o por uso o una vez.
  - Los de cada mes se suman a las cuotas que crea la app. Hace falta el total y el número de cuotas.
  - Si los cambias, se actualizan las cuotas pendientes desde este mes. No cambian las pagadas ni las
    que tienen un monto escrito por ti. El aviso permite **Deshacer**.
  - Esa parte de la cuota es un gasto del mes, pero no baja la deuda: por eso "Pagado" puede ser menor
    que la suma de tus cuotas. En **Cargos** ves cuánto suman y cuánto llevas pagado en ellos.
  - Una cuota que anotas a mano cuenta entera para la deuda.
- **Pagos cercanos:** los pagos pendientes con fecha de pago vencida o a 7 días o menos (se cambia en **Ajustes**) aparecen en
  un botón del menú lateral, con un aviso al abrir la app y cuando aparece uno nuevo. Desde ahí
  puedes marcarlos como pagados o editarlos. La app solo avisa mientras está abierta; los gastos con
  estado **No** o **Aplazado** no generan alertas.
- Marca **Deuda saldada** para pasarla a la lista de saldadas.

![Deudas](capturas/deudas-detalle-claro.png)

## 6. Suscripciones y facturas

Aquí va lo que pagas todos los meses: suscripciones, el plan del celular, internet… Lo anotas una vez
y la app crea el pago de cada mes por ti. Arriba ves cuánto suman al mes y al año.

1. Pulsa **Nueva** y escribe el nombre, el tipo y el monto al mes. Si el valor cambia cada mes, pon
   un aproximado.
2. Con el **día de pago**, el pago tiene fecha y entra en las alertas de pagos cercanos. Si el mes no
   tiene ese día (31 en febrero), se usa el último.
3. En **Primer mes** elige desde cuándo. Se crea un pago pendiente por mes desde ahí hasta el mes
   siguiente al actual; los que vienen se crean solos al abrir la app.

- Cada pago es un gasto normal: aparece en Resumen y Movimientos, y lo marcas como pagado igual que los
  demás. Si la factura llegó por otro valor, cámbialo en ese pago.
- Si ya habías anotado a mano un gasto con el mismo nombre en ese mes, se enlaza y no se repite.
- Si borras el pago de un mes, no vuelve a aparecer.
- Al cambiar el monto, el día o la categoría, se actualizan los pagos pendientes desde este mes, menos
  lo que hayas cambiado a mano. Lo pagado y los meses pasados quedan igual.
- **¿La cancelaste o la suspendiste?** Edítala y desmarca **Activa**: pasa a *En pausa*, se quitan los
  pagos pendientes de los meses siguientes y no se crean más. Al reactivarla no se cobran los meses en
  pausa.
- Al borrarla, sus pagos hasta este mes se conservan como gastos. Todo se puede **Deshacer** en el aviso.

![Suscripciones y facturas](capturas/suscripciones-claro.png)

## 7. Tarjetas de crédito

Anota el cupo, el saldo que debes, el día de corte y el día de pago. La app calcula el disponible
y lista los pagos de cada mes.

**El saldo baja solo con los pagos.** Al marcar como pagado un pago de la tarjeta, se resta del saldo y
sube el disponible; si lo desmarcas o lo borras, vuelve. La app no conoce tus compras, los intereses ni
las comisiones: cuando no coincida con tu banco, edita la tarjeta y escribe el saldo que ves allí. Debajo
aparece la fecha en que lo anotaste.

Si registras tarde un pago que el saldo ya contaba, también se resta: corrige el saldo después.

En **Cuota de manejo, comisiones y seguros** anotas lo que te cobra el banco, con tantas comisiones y
seguros como tengas. La tarjeta muestra cada uno y cuánto suman al mes y al año. No crean ni cambian
gastos, porque suelen venir en el extracto que ya pagas.

![Cargos de una tarjeta](capturas/dialogo-cargos.png)

![Tarjetas](capturas/tarjetas-claro.png)

## 8. Catálogos

Edita las listas que usas:

- **Estados:** puedes indicar cuáles cuentan como pagado.
- **Categorías.**
- **Fuentes de ingreso.**

Si borras un estado o una fuente que está en uso, la app te pide a cuál pasan sus movimientos.

![Catálogos](capturas/catalogos-claro.png)

## 9. Plantilla para llenar a mano

En **Importar y exportar → Descargar plantilla** obtienes un `.ods` con hojas listas: Gastos,
Ingresos, Deudas y Tarjetas, más las instrucciones y una hoja *Listas* con los estados, las fuentes
de ingreso y los meses. La plantilla es igual para todos: no lleva ningún dato tuyo, así que puedes
compartirla.

1. Llena una fila por registro. Año con 4 cifras; mes como número (10) o nombre (Octubre); montos
   como `150000`, `150.000` o `150000,50`.
2. Si escribes una categoría, deuda, tarjeta o fuente que no existe, la app la crea.
3. Guarda el archivo como **.ods** y cárgalo con *Elegir archivo e importar*.

Si alguna fila tiene un error, no se guarda nada y el informe te dice qué fila corregir. Importar el
mismo contenido dos veces no duplica datos.

## 10. Exportar

En **Importar y exportar** puedes guardar todo en `.ods` o en `.csv` para abrirlo en cualquier
hoja de cálculo. Si importas un `.ods` exportado por Sueldapp, se restauran todos tus datos tal
como estaban.
El `.ods` lleva la lista de comprobantes, pero no los archivos. Para guardarlos, usa la copia completa.

### Copia completa

**Guardar copia completa** crea un solo archivo `.zip` con todos tus datos y los comprobantes. Guárdalo en
una memoria o en otro disco: sirve si se daña el equipo o para pasarte a otro. No tiene contraseña, así que
cualquiera que lo abra ve tus datos.

**Restaurar una copia** reemplaza todos los datos actuales por los de ese archivo. Antes, la app guarda
aparte la base que tienes y te dice dónde quedó.

![Copia completa](capturas/comprobantes-datos.png)

## 11. Avisos

Cada acción muestra un aviso abajo a la derecha, con una franja de color y un ícono:

- **Verde:** algo se guardó, se creó o se marcó como pagado.
- **Naranja:** algo se borró o se deshizo.
- **Rojo:** un error; el texto explica qué pasó.

Si el aviso tiene **Deshacer**, tienes unos segundos para revertir el cambio. La **✕** lo cierra.

![Avisos](capturas/notificaciones-oscuro.png)

## 12. Ajustes y accesibilidad

- **Reducir transparencia:** cambia el vidrio por superficies sólidas.
- **Reducir movimiento:** quita las animaciones. La app no lee este ajuste del sistema: actívalo aquí.
- **Tema:** Sistema (sigue tu configuración), Claro u Oscuro.
- **Menú compacto:** el botón con la flecha junto al logo (o **Alt + M**) deja el menú solo con
  íconos y lo devuelve a su forma normal; el nombre de cada sección aparece al pasar el puntero.
  También se cambia en **Ajustes**. Con la ventana estrecha el menú se compacta solo y el botón lo
  abre encima del contenido.
- **Cualquier tamaño de ventana:** desde 360 × 420 puntos. Con poco ancho, los paneles se apilan,
  los filtros pasan a dos columnas, las tablas anchas se desplazan de lado y los formularios largos
  se desplazan por dentro. En el Tablero, los módulos de un tercio pasan a la mitad y, en ventanas
  pequeñas, a una sola columna, sin cambiar lo que elegiste.
- Atajos: **Alt + 1…9** y **Alt + 0** cambian de sección y **Escape** cierra un diálogo. Todo se puede usar con
  el teclado (Tab y Enter).

![Reducir transparencia](capturas/resumen-claro-solido.png)
![Ajustes](capturas/ajustes-oscuro.png)
