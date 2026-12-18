# Oficina

Suite ofimática ligera para Linux, escrita en Rust: abre y edita Word y Excel, enseña PowerPoint y exporta a PDF. Arranca en décimas de segundo y, parada, no gasta CPU.

## Componentes
| | Para | Abre |
|---|---|---|
| **Folio** (`folio`) | textos | `.docx`, `.docm`, `.dotx`; `.odt`, `.ott`, `.doc` y `.rtf` van a "Ver con LibreOffice" |
| **Ábaco** (`abaco`) | hojas de cálculo | `.xlsx`, `.xlsm`, `.xltx`, `.csv`, `.tsv`; `.ods`, `.ots` y `.xls` van a "Ver con LibreOffice" |
| **Proyector** (`proyector`) | presentaciones | `.pptx`, `.ppsx`, `.potx`; `.odp`, `.otp` y `.ppt` van a "Ver con LibreOffice" |
| **RustyDraw** (`rustydraw`) | dibujos y diagramas | `.odg`; también `.otg` y `.fodg` |
| **Oficina** (`oficina`) | lanzador | documento nuevo, abrir y recientes |

Es un solo programa: `folio`, `abaco` y `proyector` son enlaces a `oficina` (o `oficina --componente folio`). Cada componente tiene su ventana, su icono y sus pestañas, solo de su tipo; lo que se abra de otro tipo pasa a su componente. `oficina archivo...` reparte los archivos sin abrir el lanzador. Los recientes (50 como mucho) son de todos y están en `~/.local/state/oficina/recientes`; en cada componente, en Archivo › Recientes. Los nombres viven en `crates/app/src/componente.rs`.

## Instalar
`./instalar.sh` la pone en `~/.local` sin root, y también la actualiza (`--quitar` la desinstala, recientes incluidos). No cambia los programas predeterminados: aparece en "Abrir con". Lo que antes se abría con Oficina pasa a su componente, que es el mismo programa.

## Qué hace
| | Ver | Editar |
|---|---|---|
| Excel (`.xlsx`, `.xlsm`, `.csv`) | celdas, formatos, gráficos, imágenes, formato condicional con iconos y barras, minigráficos, comentarios, filtros, listas desplegables | valores, 149 funciones con recálculo, formato de celdas (números, alineación, fuente, bordes, relleno, protección), formato condicional, validación de datos, comentarios, hipervínculos, pegado especial, filas y columnas, hojas (ocultar, mover, copiar, color, proteger), combinar, inmovilizar, ordenar por varias columnas, filtrar, rellenar series, quitar duplicados, texto en columnas, área de impresión, crear, editar, mover y quitar gráficos, configurar página, ortografía y autocorrección |
| Word (`.docx`, `.docm`) y texto de OpenDocument (`.odt`, `.ott`, `.fodt`) | páginas con encabezados, notas, tablas, imágenes, columnas, comentarios | texto, estilos (panel con F11: aplicar, crear, modificar, borrar), letra y párrafo, listas, tablas (filas y columnas, combinar y dividir, bordes, sombreado, cabecera repetida, ordenar, anchos arrastrando, texto en tabla y al revés), imágenes y formas (elegir, mover, tamaño, girar, ajuste del texto, borde, recorte, texto alternativo, cuadros de texto), navegador (Ctrl+F5) con títulos, tablas, imágenes, comentarios y marcadores, y capítulos que suben y bajan, columnas y color de página, saltos de página, configurar página, encabezado y pie, ortografía con los diccionarios del sistema (subrayado, sugerencias, F7), autocorrección (mayúsculas, tabla de reemplazo, comillas, guiones, `*negrita*`, enlaces, completar palabras opcional) y combinar correspondencia (datos de Excel, ODS o CSV; vista previa; documento nuevo, PDF o un PDF por registro) |
| PowerPoint (`.pptx`, `.ppsx`, `.potx`) | diapositivas, formas, tablas, gráficos, SmartArt, notas del orador, presentación a pantalla completa con transiciones y animaciones de entrada y salida (aparecer, desvanecer, volar, barrido, zoom), pantalla negra o blanca (B, W), puntero láser (L), número e Intro para saltar, menú del botón derecho y consola del presentador (diapositiva actual y siguiente, notas de tamaño ajustable, cronómetro con pausa, reloj y miniaturas; con dos monitores va en el otro, con uno se cambia con C) | formas (mover, girar, agrupar), texto, tablas (celdas, filas y columnas), diseño de la diapositiva, animaciones, transiciones, buscar y reemplazar, zoom, clasificador de diapositivas, patrón (solo lectura) y exportar la diapositiva a PNG |
| Dibujos de OpenDocument (`.odg`, `.otg`, `.fodg`) | páginas con formas, líneas, conectores, texto e imágenes | formas básicas, líneas y flechas, conectores que siguen a sus formas, mano alzada, texto e imágenes; grosor, trazo y puntas, relleno y contorno, giro y volteo, agrupar, alinear y distribuir, rejilla, zoom y páginas; guarda ODG y exporta PDF, y la página en PNG o SVG |

Todo lo anterior se imprime con su propio diálogo (impresora de CUPS, copias, intervalo como "1-3, 5", doble cara, papel, orientación, 1, 2 o 4 páginas por hoja y vista previa; en Excel la selección, la hoja o el libro; en PowerPoint con notas o 3 y 6 por página) o, sin impresoras, desde el visor de PDF. También se exporta a PDF con texto buscable, marcadores (títulos, hojas o diapositivas), enlaces activos también al índice, comentarios como notas, título, autor y asunto, e imágenes sin pérdidas o en JPEG a 300 o 150 ppp.

La interfaz sale en español si el sistema está en español y en inglés si no. Para elegir: `RUSTYOFFICE_LANG=es` o `en`, o `idioma_interfaz=es` o `en` en `~/.config/rustyoffice/ajustes` (el archivo de preferencias). El texto de los documentos nunca se traduce.

**Guardar no pierde nada.** Lo que Oficina no entiende se conserva tal cual. Antes de sustituir el archivo se comprueba la copia nueva volviéndola a leer, y se cambia de una vez. Si otro programa modificó el archivo mientras tanto, pregunta.

## Atajos
| Atajo | Acción |
|---|---|
| Ctrl+O, arrastrar o `oficina archivo...` | Abrir (en la ventana de su componente) |
| Ctrl+Mayús+N | Documento nuevo del componente (Ctrl+N es negrita) |
| Ctrl+S, Ctrl+Mayús+S, Ctrl+P | Guardar, guardar como, imprimir (en el diálogo: flechas, Tab, espacio, Intro y Esc) |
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
| F7 | Revisar la ortografía palabra por palabra (textos, celdas, diapositivas y notas) |
| F11, Ctrl+F5 | Word: panel de estilos, navegador |
| Supr, Esc | Word: borrar o soltar la imagen o forma elegida |

## Qué no hace
Lo que falta al abrir un archivo se avisa abajo a la derecha, en "Avisos". "Ver con LibreOffice" es la salida para eso y para `.doc`, `.xls`, `.ppt`, `.ods` y `.odp`.
- No abre archivos con contraseña ni ejecuta macros (las conserva).
- **Fuentes:** incluye equivalentes de Calibri y Cambria. Las demás que falten se sustituyen, y entonces los cortes de línea y de página no coinciden con Office.
- **Excel:** en las hojas protegidas solo se cambian las celdas no bloqueadas; no se quita una protección con contraseña. No se editan tablas dinámicas, cabeceras de tablas ni fórmulas matriciales de varias celdas. Los filtros de las tablas y los especiales (por color, por condición) se respetan, pero no se cambian. Los gráficos se crean y se editan (tipo, datos, títulos, leyenda y colores de las series) entre columnas, barras, líneas, áreas, circular o dispersión; los 3D salen en plano. Los minigráficos se ven, pero no se crean. Los comentarios con respuestas (modernos) se ven, pero no se cambian. Copiar una hoja no se lleva sus gráficos, imágenes, comentarios ni tablas.
- **Word:** los encabezados y pies solo se ponen de nuevo (texto y número de página), no se editan con formato; las notas se ven pero no se editan. Sin ecuaciones con formato ni SmartArt. El control de cambios se ve como aceptado.
- **ODT:** se traduce a Word al abrirlo y de vuelta al guardar, así que no se conserva tal cual: lo que no se traduce (formas de dibujo, objetos incrustados, formularios, campos poco comunes) se avisa al abrir y al guardar. Los índices se ven como texto. Un `.fodt` se abre, pero se guarda con Guardar como.
- **Ortografía:** en textos, celdas con texto y diapositivas con sus notas, y solo ortografía, sin gramática ni sinónimos. La autocorrección no toca las fórmulas de Excel. Usa los diccionarios Hunspell instalados (`hunspell-es_es`, `hunspell-en_us`…); un texto en un idioma sin diccionario no se marca. El idioma elegido para el documento no se guarda en el archivo.
- **PowerPoint:** sin sombras ni efectos de énfasis; el patrón se ve pero no se edita.
- **Componentes:** Proyector todavía no crea presentaciones nuevas (el botón lo avisa).
- **Escritorio:** pensado para Wayland. En X11 copiar necesita `xclip` y no se puede pegar.

## Piezas
`ooxml` (ZIP, XML, temas, formatos) → `hoja`, `documento` y `presentacion` → `maquetacion` (páginas) → `dibujo` (CPU, sin GPU) y `pdf` → `app` (ventana). `ortografia` busca los diccionarios Hunspell del sistema y revisa palabras con `spellbook`.

## Comprobaciones
- `cargo test --workspace`
- `oficina --captura archivo salida.png [--componente C] [--guion …]` dibuja sin ventana y pulsa teclas (`-` es sin archivo; `--componente oficina`, el lanzador); `oficina --pdf entrada salida.pdf` exporta.
- `ODF_MEDIR=carpeta cargo test --release -p odf -- --ignored --nocapture medir` mide cuánto cuesta pasar de ODP a PPTX y al revés (la carpeta, con lo que hace `crates/odf/pruebas/hacer_pptx.py --grande 50`).
- `herramientas/medir.sh BINARIO [--componente C] archivo...` mide arranque, memoria y CPU en un compositor invisible (necesita weston; `-` es sin archivo).
- **Antes de cada fusión**, `herramientas/banco.sh --compare`: compila, crea en `target/banco` archivos de prueba pequeños y grandes (Excel y CSV de 100.000 filas, Word de 300 páginas, PowerPoint de 50 diapositivas con fotos) y mide lectura, primer dibujo, pulsaciones en RustyWriter y RustyCalc (primer clic, letras e Intro por separado), PDF, memoria, CPU en reposo y tamaño del binario. Lo que empeore más de un 10 % respecto a `herramientas/linea_base.txt` sale en rojo y el script termina con 1. Con la máquina cargada, mejor `--against BINARIO_ANTERIOR`, que mide los dos por turnos. `--save` rehace la línea base; `--quick`, solo lo pequeño y sin ventana.
- `herramientas/comparar_*.py` comparan con LibreOffice y solo enseñan recuentos.
- `herramientas/estropear.py` abre miles de archivos corruptos (`PDF=1` los exporta).
- `cargo run --release --example retocar -p maquetacion -- *.docx` comprueba que escribir recompone las páginas igual que desde cero.

## Apoyar el proyecto
Si RustyOffice te ahorra tiempo, puedes apoyarlo en Ko-fi.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/mixtoko)
