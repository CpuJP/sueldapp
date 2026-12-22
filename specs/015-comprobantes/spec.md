# Spec: Comprobantes de pago

Pedido del usuario: al poner un pago como finalizado, poder pedir (de forma configurable) un
comprobante, factura o pantallazo en PDF o imagen, y si hay un problema con ese pago encontrarlo y
recuperar el archivo rápido. La carga debe ser rápida, eficiente y no saturar el equipo.

## Decisiones del usuario

- Una regla general y excepciones por categoría, deuda, tarjeta o suscripción.
- Si falta un comprobante obligatorio, se avisa y se puede seguir: el pago queda señalado.
- Copia completa (datos y archivos) en un solo `.zip`, que también se restaura.

## Requisitos

- FR-1501: Cada gasto puede tener varios comprobantes PDF, PNG, JPG o WebP, de hasta 25 MB cada uno.
- FR-1502: Regla general en Ajustes: no pedir (por defecto), opcional u obligatorio. Se añaden
  excepciones por categoría, deuda, tarjeta o suscripción. Si varias se aplican, gana la más estricta.
- FR-1503: Al marcar un pago como pagado, desde cualquier pantalla, si la regla lo pide y no tiene
  comprobante, se ofrece adjuntarlo. Opcional: se puede seguir sin él. Obligatorio: también, pero el
  pago queda como «Falta comprobante» hasta adjuntarlo.
- FR-1504: Cambiar la regla no señala pagos anteriores.
- FR-1505: Movimientos filtra los pagos con comprobante y los que lo tienen pendiente, y la búsqueda
  también mira el nombre de los archivos. Desde la fila se abre el comprobante con un clic.
- FR-1506: De cada archivo se puede ver, guardar una copia con su nombre original y quitarlo.
- FR-1507: Borrar un gasto, mes, deuda o suscripción y deshacerlo devuelve sus comprobantes.
- FR-1508: La copia completa incluye la base y los comprobantes en uso. Restaurarla comprueba cada
  archivo, guarda antes una copia de la base actual y reemplaza los datos.
- FR-1509: La exportación `.ods` incluye la ficha de cada comprobante, no el archivo.

## Eficiencia y seguridad

- NFR-1501: La copia se hace fuera del hilo de la interfaz, por bloques de 64 KB: la memoria no depende
  del tamaño del archivo.
- NFR-1502: El archivo se guarda con el nombre de su SHA-256. El mismo archivo en dos pagos ocupa una vez
  y un archivo dañado se detecta.
- NFR-1503: Se escribe en un temporal y se renombra al final: un corte de luz no deja archivos a medias.
- NFR-1504: El tipo se reconoce por el contenido, no por la extensión.
- NFR-1505: Las listas solo leen la ficha. Las imágenes se muestran con una miniatura creada al cargar.
- NFR-1506: Nada se borra del disco sin que la persona lo pida (Ajustes, archivos sin uso).

## Fuera de alcance

- Leer el monto o la fecha del comprobante. Vista previa de PDF dentro de la app. Pegar desde el
  portapapeles y arrastrar archivos. HEIC. Comprobantes en ingresos.
