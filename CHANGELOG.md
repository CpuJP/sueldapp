# Changelog

Todos los cambios notables de este proyecto se documentan aquí.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
[Versionado Semántico](https://semver.org/lang/es/).

## [Sin publicar]

## [0.10.1] - 2026-12-23

### Corregido

- En Linux, el dock y el selector de ventanas muestran el ícono y el nombre de Sueldapp en vez de «Desconocido».

## [0.10.0] - 2026-12-23

### Añadido

- El saldo de una tarjeta baja solo cuando marcas como pagado uno de sus pagos, y vuelve si lo desmarcas o lo borras. El disponible se actualiza con él, y la tarjeta muestra la fecha en que anotaste el saldo.

## [0.9.2] - 2026-12-22

### Corregido

- Los gastos de las listas se abren otra vez con un solo clic (desde la 0.9.0 pedían dos). También responden al primer clic el selector **Mes / Año** y el fondo del menú en ventanas estrechas.

## [0.9.1] - 2026-12-22

### Corregido

- **Falta comprobante** ya no aparece en pagos que volvieron a quedar pendientes al reimportar la hoja o borrar un estado.

## [0.9.0] - 2026-12-22

**Comprobantes de pago:** guarda la factura, el recibo o el pantallazo de cada pago y encuéntralo en
segundos si hay un problema.

### Añadido

- Comprobantes en PDF, PNG, JPG o WebP en cada pago, de hasta 25 MB. Se ven, se guarda una copia o se quitan desde el pago, y se abren con un clic desde las listas.
- Ajustes para pedirlos al marcar un pago como pagado: no pedir, opcional u obligatorio, con excepciones por categoría, deuda, tarjeta o suscripción. Si falta uno obligatorio, el pago queda señalado.
- Filtro **Comprobante** en Movimientos, y la búsqueda también mira el nombre de los archivos.
- Copia completa en un solo `.zip`, con los datos y los comprobantes, y su restauración.

## [0.8.0] - 2026-12-22

**Cuota de manejo, comisiones y seguros:** anota lo que te cobra el banco en cada deuda, préstamo o
tarjeta. La app te dice cuánto suma al mes y al año, y lo incluye en las cuotas que crea.

### Añadido

- Cuota de manejo, comisiones y seguros en deudas y tarjetas, con tantas comisiones y seguros como haga falta. Muestra cuánto suman al mes y al año.
- Los cargos de cada mes se suman a las cuotas que crea la app y a las pendientes, sin contar como pago de la deuda.

### Corregido

- En ventanas pequeñas, los formularios largos podían dejar **Guardar** fuera de alcance.

## [0.7.1] - 2026-12-17

**Suscripciones y facturas:** anota una vez lo que pagas cada mes (suscripciones, plan móvil,
internet) y la app crea sola el pago de cada mes, te avisa antes de la fecha y te dice cuánto suman
al mes y al año.

### Añadido

- Sección **Suscripciones y facturas**: se anotan una vez y la app crea sola el pago de cada mes, con su fecha, categoría y alertas. Muestra cuánto suman al mes y al año.
- Los gastos ya anotados con el mismo nombre se enlazan en vez de repetirse; se puede poner en pausa, reanudar, borrar y deshacer.

### Cambiado

- El menú tiene una sección más: Tarjetas, Catálogos e Importar y exportar pasan a Alt + 7, 8 y 9, y Ajustes a Alt + 0.
- Dependencias al día: rusqlite 0.44, zip 9.9, serde 1.0.230, serde_json 1.0.157 y sha2 0.11.3.

### Corregido

- El `.AppImage` de Linux x64 se vuelve a construir: la herramienta que lo arma ahora exige que `AppRun` sea ejecutable por cualquier usuario.

## [0.7.0] - 2026-12-17

No se publicó, porque falló la construcción del `.AppImage`. Sus cambios salen con la 0.7.1.

## [0.6.0] - 2026-11-17

**Mejor control de deudas:** cada deuda puede tener su plan completo de pagos. Indica el número
de cuotas, el mes de la primera y el interés (mensual o efectivo anual), mira al momento la cuota,
el total a pagar y los intereses, y crea de una vez las cuotas que faltan hasta terminarla.

### Añadido

- Primera cuota, interés mensual o efectivo anual y vista previa de la cuota y del total a pagar al crear o editar una deuda.
- Cálculo de cuota fija (sistema francés); el pagado, lo pendiente y el progreso se miden contra el total a pagar.
- Crear de una vez las cuotas que faltan, una por mes, sin tocar las ya registradas y con opción de deshacer.

### Cambiado

- Dependencias al día: rusqlite 0.42, zip 9.5 y rfd 0.18.

## [0.5.1] - 2026-11-17

### Añadido

- Número de cuotas opcional al crear o editar una deuda: cuenta las cuotas pagadas de cuántas y estima el fin.

### Corregido

- El botón de alertas del menú ya no se sale cuando hay pagos vencidos y próximos a la vez.
- La prueba de humo ya no depende de la fecha de hoy.
- Las casillas (deuda saldada, mes hecho, cuenta como pagado, no contar en los totales, volver a importar) se marcan y desmarcan pulsando la caja o su texto.

## [0.5.0] - 2026-11-02

### Añadido

- Interfaz adaptable a cualquier tamaño de ventana, desde 360 × 420 puntos.
- Menú lateral compacto, solo con íconos: botón, Alt + M y opción en Ajustes. Se compacta solo con la ventana estrecha.

## [0.4.2] - 2026-11-02

### Corregido

- La prueba de humo de GitHub instala las bibliotecas que necesita la ventana y explica por qué falla.

## [0.4.1] - 2026-11-02

Sin etiqueta propia: sus cambios se publican con la 0.4.2.

### Cambiado

- Las versiones se publican solas cuando pasan las pruebas, la prueba de humo y todas las compilaciones.

## [0.4.0] - 2026-11-02

### Añadido

- Fecha de pago opcional en gastos y cuotas de deudas; se conserva al exportar y restaurar.
- Tablero configurable por módulos con edición directa: arrastrar, cambiar tamaño con los bordes, quitar y añadir, y ajustes de vista, título y espaciado.
- Alertas configurables en Ajustes: activar, anticipación, vencidos, notificación y botón del menú.
- Módulo Meses: meses completos y pendientes con distintivo visual, atrasos y lo que falta por pagar.
- Estado de los meses en el Tablero. Los atajos Alt cambian: Meses es Alt + 3 y lo que seguía se corre uno.
- Alertas de pagos cercanos: pagos pendientes vencidos o a 7 días o menos de su fecha de pago.
- Estado de cada mes (faltan pagos, todo pagado, hecho), en Resumen y en la vista Año.
- Al pagar lo último de un mes, la app pregunta si quieres marcarlo como hecho.

### Cambiado

- «Mes cerrado» pasa a ser «Mes hecho»: no se puede marcar con pagos pendientes, y un mes hecho
  deja de estarlo si vuelve a tenerlos.

## [0.3.0] - 2026-10-28

### Añadido

- Al pasar el puntero sobre una barra o un mes de los gráficos se muestra qué contiene (antes solo
  aparecía al hacer clic y arrastrar).
- Notificaciones nuevas: píldora con franja de color y ícono según el tipo (verde: hecho;
  naranja: borrado, deshecho o atención; rojo: error), botón para cerrar y «Deshacer» bien alineado.

### Documentación

- Revisión completa tras el paso a Slint: nombres reales de los instaladores, política de
  seguridad sin CSP ni WebView2, guía de usuario (primer uso, avisos, tooltips), comando de capturas
  y notas en las specs históricas.

## [0.2.0] - 2026-10-28

Primera versión estable.

### Cambiado

- La interfaz ahora es nativa (Slint) en lugar de WebKit: mismo diseño, cuatro a cinco veces menos
  memoria (unos 40–50 MiB en lugar de ~210) y un solo proceso. Ver la ADR 0006.
- Los instaladores ya no dependen de WebKitGTK.
- Ajustes muestra la atribución «Hecho con Slint».

## [0.1.0-alpha.2] - 2026-10-28

### Cambiado

- Nuevo ícono de la app (tablero con moneda, estilo vidrio) en todos los tamaños y en la barra lateral.
- La plantilla para llenar a mano ya no incluye datos de la base (nombres de deudas, tarjetas,
  categorías o fuentes propias): es igual para todos y se puede compartir.

## [0.1.0-alpha.1] - 2026-10-28

Primera versión alpha.

### Añadido

- Importador de la hoja `Ingreso-Egreso.ods` con log por fila, idempotencia y conciliación exacta
  (si algo no cuadra no se guarda nada).
- Plantilla `.ods` para llenar a mano y cargar después; suma datos sin borrar nada.
- Exportación a `.ods` (restaurable) y `.csv`.
- Tablero de estadísticas con gráficos (ingresos y gastos, sobrante o faltante, saldo acumulado,
  desgloses por destino, categoría, estado, concepto y fuente) y selector de periodo con calendario.
- Resumen mensual y anual, movimientos con filtros y búsqueda, deudas a cuotas, tarjetas de crédito,
  catálogos editables.
- Paginación por cursor en todas las listas (10, 25 o 50 por página).
- Montos con separador de miles automático y coma decimal.
- Reglas de categorías genéricas y personales (`reglas.txt`, no versionado).
- Estilo de vidrio con modo claro, oscuro o del sistema, "reducir transparencia" y "reducir movimiento";
  navegación completa con teclado.
- Instaladores para Linux (x64 y ARM64) y Windows (x64 y ARM64).

[Sin publicar]: https://github.com/CpuJP/sueldapp/compare/v0.10.1...HEAD
[0.10.1]: https://github.com/CpuJP/sueldapp/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/CpuJP/sueldapp/compare/v0.9.2...v0.10.0
[0.9.2]: https://github.com/CpuJP/sueldapp/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/CpuJP/sueldapp/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/CpuJP/sueldapp/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/CpuJP/sueldapp/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/CpuJP/sueldapp/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/CpuJP/sueldapp/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/CpuJP/sueldapp/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/CpuJP/sueldapp/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/CpuJP/sueldapp/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/CpuJP/sueldapp/compare/v0.4.0...v0.4.2
[0.4.0]: https://github.com/CpuJP/sueldapp/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/CpuJP/sueldapp/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/CpuJP/sueldapp/compare/v0.1.0-alpha.2...v0.2.0
[0.1.0-alpha.2]: https://github.com/CpuJP/sueldapp/compare/v0.1.0-alpha.1...v0.1.0-alpha.2
[0.1.0-alpha.1]: https://github.com/CpuJP/sueldapp/releases/tag/v0.1.0-alpha.1
