# Oficina

Suite ofimática ligera para Linux, escrita en Rust: abre y edita Word y Excel, enseña PowerPoint y exporta a PDF. Arranca en décimas de segundo y, parada, no gasta CPU.

## Instalar
`./instalar.sh` la pone en `~/.local` sin root, y también la actualiza (`--quitar` la desinstala). No cambia los programas predeterminados: aparece en "Abrir con".

## Qué hace
| | Ver | Editar |
|---|---|---|
| Excel (`.xlsx`, `.xlsm`, `.csv`) | celdas, formatos, gráficos, imágenes, formato condicional con iconos y barras, minigráficos, comentarios, filtros, listas desplegables | valores, 149 funciones con recálculo, formato de celdas (números, alineación, fuente, bordes, relleno, protección), formato condicional, validación de datos, comentarios, hipervínculos, pegado especial, filas y columnas, hojas (ocultar, mover, copiar, color, proteger), combinar, inmovilizar, ordenar por varias columnas, filtrar, rellenar series, quitar duplicados, texto en columnas, área de impresión, crear, editar, mover y quitar gráficos, configurar página |
| Word (`.docx`, `.docm`) | páginas con encabezados, notas, tablas, imágenes, columnas, comentarios | texto, estilos, letra y párrafo, listas, tablas, imágenes, saltos de página, configurar página, encabezado y pie |
| PowerPoint (`.pptx`, `.ppsx`, `.potx`) | diapositivas, formas, tablas, gráficos, SmartArt, notas del orador, presentación a pantalla completa | no |

Todo lo anterior se exporta a PDF con texto buscable o se imprime desde el visor de PDF.

**Guardar no pierde nada.** Lo que Oficina no entiende se conserva tal cual. Antes de sustituir el archivo se comprueba la copia nueva volviéndola a leer, y se cambia de una vez. Si otro programa modificó el archivo mientras tanto, pregunta.

## Atajos
| Atajo | Acción |
|---|---|
| Ctrl+O, arrastrar o `oficina archivo...` | Abrir (siempre en la misma ventana) |
| Ctrl+S, Ctrl+Mayús+S, Ctrl+P | Guardar, guardar como, imprimir |
| Ctrl+Z, Ctrl+Y | Deshacer, rehacer |
| Ctrl+F, Ctrl+H | Buscar, reemplazar |
| Ctrl+N o B, Ctrl+K o I, Ctrl+U, Ctrl+5 | Negrita, cursiva, subrayado, tachado |
| Ctrl+rueda, Ctrl + / - / 0 | Zoom |
| F5 | Volver a leer el archivo; en PowerPoint, presentar (Mayús+F5 desde aquí, Esc sale) |
| Ctrl+Tab, Ctrl+W, Ctrl+Q | Cambiar pestaña, cerrarla, salir |
| F2, Alt+=, Ctrl+Mayús+L | Excel: editar celda, autosuma, filtro |
| Ctrl+1, Ctrl+Mayús+V | Excel: formato de celdas, pegado especial |
| Ctrl+Alt+C, Ctrl+Alt+K, Ctrl+clic | Excel: comentario, hipervínculo, abrir el enlace |
| Ctrl+AvPág / RePág, Ctrl+flechas | Excel: cambiar de hoja, saltar por los datos |

## Qué no hace
Lo que falta al abrir un archivo se avisa abajo a la derecha, en "Avisos". "Ver con LibreOffice" es la salida para eso y para `.doc`, `.xls`, `.ppt`, `.odt`, `.ods` y `.odp`.
- No abre archivos con contraseña ni ejecuta macros (las conserva).
- **Fuentes:** incluye equivalentes de Calibri y Cambria. Las demás que falten se sustituyen, y entonces los cortes de línea y de página no coinciden con Office.
- **Excel:** en las hojas protegidas solo se cambian las celdas no bloqueadas; no se quita una protección con contraseña. No se editan tablas dinámicas, cabeceras de tablas ni fórmulas matriciales de varias celdas. Los filtros de las tablas y los especiales (por color, por condición) se respetan, pero no se cambian. Los gráficos se crean y se editan (tipo, datos, títulos, leyenda y colores de las series) entre columnas, barras, líneas, áreas, circular o dispersión; los 3D salen en plano. Los minigráficos se ven, pero no se crean. Los comentarios con respuestas (modernos) se ven, pero no se cambian. Copiar una hoja no se lleva sus gráficos, imágenes, comentarios ni tablas.
- **Word:** los encabezados y pies solo se ponen de nuevo (texto y número de página), no se editan con formato; las notas se ven pero no se editan. Sin ecuaciones con formato ni SmartArt. El control de cambios se ve como aceptado.
- **PowerPoint:** sin animaciones, transiciones ni sombras.
- **Escritorio:** pensado para Wayland. En X11 copiar necesita `xclip` y no se puede pegar.

## Piezas
`ooxml` (ZIP, XML, temas, formatos) → `hoja`, `documento` y `presentacion` → `maquetacion` (páginas) → `dibujo` (CPU, sin GPU) y `pdf` → `app` (ventana).

## Comprobaciones
- `cargo test --workspace`
- `oficina --captura archivo salida.png [--guion …]` dibuja sin ventana y pulsa teclas; `oficina --pdf entrada salida.pdf` exporta.
- `herramientas/medir.sh` mide arranque, memoria y CPU en un compositor invisible (necesita weston).
- `herramientas/comparar_*.py` comparan con LibreOffice y solo enseñan recuentos.
- `herramientas/estropear.py` abre miles de archivos corruptos (`PDF=1` los exporta).
- `cargo run --release --example retocar -p maquetacion -- *.docx` comprueba que escribir recompone las páginas igual que desde cero.
