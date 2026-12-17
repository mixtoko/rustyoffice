# Fases 2 a 4: edición, PowerPoint y PDF

El usuario pidió el 17-12-2026 terminar el producto sin más preguntas. Decisiones tomadas por quien construye.

## Regla principal
Guardar nunca pierde lo que no se entiende. Se parte siempre del archivo original: se reescriben solo las partes cambiadas y, dentro de ellas, solo lo editado. El resto del ZIP se copia byte a byte. Se escribe en un temporal de la misma carpeta, se vuelve a abrir para comprobarlo y se cambia por el original de forma atómica, conservando permisos. Si el archivo cambió fuera desde que se leyó, se avisa y no se pisa sin confirmar.

## Excel
- Editar valores y fórmulas (en español, con `;` y coma), borrar, pegar, deshacer y rehacer, autosuma.
- Negrita, cursiva, subrayado, color de fondo y de letra, alineación, formato de número, ancho de columna.
- Insertar y borrar filas y columnas, añadir y renombrar hojas.
- Recalcular lo que depende de lo editado. Lo que no se sepa calcular se guarda sin resultado y con recálculo al abrir, nunca con un valor viejo.
- Libro nuevo; guardar como xlsx o csv.

## Word
- Se edita el árbol XML original. Cada texto dibujado recuerda de qué nodo sale; tras cada cambio se vuelve a leer y maquetar.
- Escribir, borrar, partir y unir párrafos, pegar, negrita, cursiva, subrayado, tamaño, color, alineación, títulos, listas con viñeta y número si el documento las tiene, deshacer y rehacer.
- Se edita el cuerpo, las tablas y los cuadros de texto. Cabeceras y notas, solo lectura.
- Documento nuevo.

## PowerPoint
- Vista propia: herencia patrón, diseño y diapositiva; texto, formas, imágenes, tablas, gráficos y fondos. Sin edición ni animaciones.

## PDF e impresión
- Exportar a PDF desde las mismas órdenes de dibujo, con texto seleccionable y fuentes incrustadas. Imprimir abre ese PDF en el visor.
