# ADR 0007 — Comprobantes en una carpeta, no dentro de SQLite

- Estado: aceptada (2026-12-22)

## Contexto

Cada pago puede llevar archivos PDF o imágenes de hasta 25 MB. La carga debe ser rápida y no saturar
el equipo, y la base se copia y se migra con frecuencia.

## Decisión

Los archivos van en `<base>.comprobantes/<2 letras>/<sha256>.<ext>` y la base solo guarda la ficha:
huella, nombre original, tipo y tamaño.

- Se copian por bloques de 64 KB en otro hilo, uno tras otro, a un temporal que se renombra al final.
- El mismo contenido se guarda una sola vez, y la huella permite detectar un archivo dañado.
- Borrar un pago no borra el archivo: así deshacer funciona siempre. Los archivos sin uso se quitan
  desde Ajustes, con confirmación.
- La copia completa en `.zip` junta la base y los archivos en uso.

## Alternativas

- **BLOB en SQLite:** un solo archivo, pero la base crece con cada foto, y cada copia o `VACUUM` mueve
  todos los archivos.
- **Guardar solo la ruta original:** no ocupa espacio, pero el comprobante se pierde si la persona mueve
  o borra el archivo.

## Consecuencias

- Copiar solo el `.sqlite3` no incluye los comprobantes. Para eso está la copia completa.
- Dependencias nuevas, ninguna con red: `sha2` (huella) e `image` (miniaturas PNG, JPEG y WebP).
