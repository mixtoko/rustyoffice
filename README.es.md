<p align="center">
  <img src="install/rustyoffice.svg" width="96" alt="Logotipo de RustyOffice">
</p>

<h1 align="center">RustyOffice</h1>

<p align="center">
  <b>Una suite ofimática rápida y ligera, escrita en Rust.</b><br>
  Abre y edita archivos de Word, Excel y PowerPoint, los enseña en unas pocas decenas de milisegundos y, parada, no gasta CPU.
</p>

<p align="center">
  <a href="https://github.com/mixtoko/rustyoffice/actions/workflows/ci.yml?query=branch%3Adevelop"><img src="https://github.com/mixtoko/rustyoffice/actions/workflows/ci.yml/badge.svg?branch=develop" alt="CI (develop)"></a>
  <a href="https://github.com/mixtoko/rustyoffice/releases"><img src="https://img.shields.io/github/v/release/mixtoko/rustyoffice?include_prereleases&label=release" alt="Última versión, preliminares incluidas"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="Licencia: MPL-2.0"></a>
  <a href="https://ko-fi.com/mixtoko"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white" alt="Apoyar en Ko-fi"></a>
</p>

<p align="center">
  <a href="#descargar">Descargar</a> · <a href="#qué-hace">Qué hace</a> · <a href="#por-qué-rustyoffice">Medidas</a> · <a href="#compilar">Compilar</a> · <a href="README.md">Read in English</a>
</p>

![RustyWriter, RustyCalc, RustyImpress y RustyDraw](docs/images/hero.png)

> **Estado: alfa.** La v0.3.0-alpha es la última versión. RustyOffice sirve para los documentos de cada día, pero es joven y cambia deprisa: guarda copia de lo importante y, por favor, [avisa de lo que falle](https://github.com/mixtoko/rustyoffice/issues).

Las capturas están en inglés; la interfaz sale en español si el sistema está en español.

## La suite
| Programa | Para | Abre y guarda |
|---|---|---|
| **RustyWriter** | textos | `.docx`, `.docm`, `.dotx`, `.txt`, `.md`, `.html` |
| **RustyCalc** | hojas de cálculo | `.xlsx`, `.xlsm`, `.xltx`, `.csv`, `.tsv`, `.tab` |
| **RustyImpress** | presentaciones | `.pptx`, `.pptm`, `.ppsx`, `.potx`, `.odp` |
| **RustyDraw** | dibujos y diagramas | `.odg` (también abre `.otg`, `.fodg` y `.pdf`) |
| **RustyOffice** | lanzador | documento nuevo, abrir y recientes |

Los archivos antiguos de Office (`.doc`, `.xls`, `.ppt` y sus plantillas) y los `.rtf` se abren en su programa con una traducción en memoria y se pueden editar; al guardar se ofrece el formato moderno en vez de sobrescribirlos. Los archivos OpenDocument (`.odt`, `.ods`, `.odp`, `.odg`) se abren y se guardan con la misma traducción en memoria; lo que no se pueda traducir se abre con LibreOffice, si está instalado. Las formas, los gráficos y las tablas dinámicas pasan de una familia a otra, y los `.xls` antiguos traen sus imágenes, formas, gráficos, formato condicional y validación.

<p align="center"><img src="docs/images/launcher.png" width="640" alt="El lanzador de RustyOffice con los archivos recientes"></p>

## Por qué RustyOffice
- **Rápida.** Un documento sale en pantalla en decenas de milisegundos, y una hoja de 100.000 filas en unos 0,3 segundos. Solo se dibuja lo que se ve, y no se hace nada mientras no haces nada.
- **Ligera.** Un solo programa de 29 MB para toda la suite, una descarga de 15 MB y unas decenas de megas de memoria con un documento abierto.
- **Guardar sin perder nada.** Los cambios se aplican sobre el archivo original: lo que RustyOffice no entiende se copia byte a byte, el archivo nuevo se vuelve a leer para comprobarlo antes de sustituir al anterior, y el cambio es atómico. Si otro programa lo modificó mientras tanto, pregunta antes.
- **Tus archivos, tal cual.** Los formatos de Word, Excel y PowerPoint son los propios, no una importación.

### RustyOffice y LibreOffice en la misma máquina

![Tiempo hasta ver el documento y memoria, RustyOffice frente a LibreOffice](docs/images/performance.png)

| Archivo | | Ventana en pantalla | Documento listo | Memoria (PSS) | CPU en reposo |
|---|---|---:|---:|---:|---:|
| Informe, 2 páginas (docx) | **RustyOffice** | **0,01 s** | **0,04 s** | **19 MB** | 0 |
| | LibreOffice | 2,24 s | 2,45 s | 589 MB | 0 |
| 300 páginas (docx) | **RustyOffice** | **0,01 s** | **0,08 s** | **37 MB** | 0 |
| | LibreOffice | 2,20 s | 3,76 s | 600 MB | 0 |
| 100.000 filas (xlsx) | **RustyOffice** | **0,01 s** | **0,27 s** | **47 MB** | 0 |
| | LibreOffice | 2,09 s | 2,28 s | 608 MB | 0 |
| Presentación, 4 diapositivas (pptx) | **RustyOffice** | **0,01 s** | **0,03 s** | **20 MB** | 0 |
| | LibreOffice | 1,04 s | 1,24 s | 507 MB | 0 |
| 50 diapositivas con fotos (pptx) | **RustyOffice** | **0,01 s** | **0,07 s** | **45 MB** | 0 |
| | LibreOffice | 1,08 s | 1,30 s | 554 MB | 1 |

| Tamaño | RustyOffice (22 de diciembre de 2026) | LibreOffice 26.8.3 (paquete de Arch) |
|---|---:|---:|
| Descarga | 14,9 MiB (`.tar.gz`) | 148,6 MiB |
| Instalado | 31,4 MiB | 424,5 MiB, más las bibliotecas del sistema que necesita |

<details>
<summary>Cómo se ha medido</summary>

El 22 de diciembre de 2026, en un Intel Core i9-12900K (24 hilos) con 94 GB de RAM y un SSD SATA, EndeavourOS con Linux 7.2.15; LibreOffice 26.8.3 del paquete de Arch y RustyOffice compilado en modo release. La máquina no hacía nada más (carga media por debajo de 0,5). Antes de medir se saca el binario de RustyOffice de la caché de páginas, para que se lea como uno instalado.

[`tools/compare_libreoffice.py`](tools/compare_libreoffice.py) lanza los dos programas igual: cada archivo se abre en un compositor Weston invisible (headless, 1600×1000) con una sesión de D-Bus propia y carpetas XDG vacías; LibreOffice, con un perfil nuevo de usar y tirar (`-env:UserInstallation`) y su ventana GTK 3. Una pasada de calentamiento y después la mediana de 7. *Ventana en pantalla* es el primer fotograma de la ventana cuyo título lleva el nombre del archivo, según el registro del protocolo de Weston. Los dos programas enseñan esa ventana antes de tener el documento listo, así que *Documento listo* llega hasta que el proceso deja de usar la CPU (como mucho un tic de 10 ms en 300 ms); en RustyOffice es lo último entre eso y su propia marca de «documento dibujado». *Memoria* es el tamaño proporcional (PSS) de `soffice.bin` o de `rustyoffice` 3 s después; *CPU en reposo*, la CPU que gasta en los 2 s siguientes, en tics de 10 ms. Los dos archivos grandes son los que genera `tools/bench.sh`; los otros salen de `tools/samples.py`.
</details>

## Qué hace

### RustyWriter
![RustyWriter con un informe: control de cambios, un comentario en el margen, una forma flotante y una imagen](docs/images/writer.png)

Páginas con encabezados, pies, notas al pie, tablas, imágenes, formas y columnas; estilos, control de cambios y comentarios en el margen, ecuaciones, combinar correspondencia y un navegador.

<details>
<summary>Todo lo que hace hoy RustyWriter</summary>

- Páginas con encabezados, pies, notas al pie, tablas, imágenes, columnas y comentarios.
- Edición del texto, estilos (panel con F11: aplicar, crear, modificar, borrar), formato de letra y de párrafo (diálogo de párrafo con sangrías, espaciado, bordes y sombreado) y listas.
- Diálogo Carácter y menú x²: superíndice y subíndice (o elevado en puntos), versalitas y mayúsculas, espacio entre letras, subrayado simple, doble, grueso, de puntos, de rayas u ondulado con su propio color, tachado simple o doble y texto oculto. Cambiar mayúsculas y minúsculas (Mayús+F3 las va alternando) y copiar formato con la brocha (doble clic para usarla varias veces).
- Listas a elegir de una biblioteca de viñetas y números o a medida nivel por nivel, y títulos numerados (1, 1.1, 1.1.1, «Capítulo 1»...) ligados a los estilos de título; se guardan en DOCX y en ODT.
- Marcas de formato (Ctrl+F10): fin de párrafo, espacios, tabuladores, saltos de línea y de página, solo en pantalla.
- Tablas: filas y columnas, combinar y dividir, columnas que se añaden y se quitan aunque haya celdas combinadas, ancho y alto exactos, columnas y filas repartidas por igual, bordes por lado con su línea, grosor y color, sombreado, filas de cabecera, ordenar, anchos arrastrando, texto en tabla y al revés.
- Imágenes y formas: elegir, mover, cambiar el tamaño, girar, ajuste del texto, borde, recorte, texto alternativo, cuadros de texto. Con Mayús+clic se eligen varias flotantes, para borrarlas o agruparlas (clic derecho > Agrupar); un grupo se mueve y se escala entero, y se puede desagrupar.
- Secciones con nombre (Insertar > Secciones con nombre): meter párrafos en una, cambiarle el nombre, protegerla, ocultarla o quitarla; se guardan en ODT como secciones y en DOCX como controles de contenido que Word respeta. El texto oculto no se pierde nunca al guardar.
- Saltos de página, de columna y de sección; configurar página, columnas y color de página incluidos.
- Diálogo Formato de página por sección: papel (o a medida), orientación, márgenes, distancia de encabezado y pie, formato y número inicial de página, alineación vertical; «Girar la página de la selección», en el menú de la página, pone unos párrafos en apaisado de una vez. Hasta 12 columnas, iguales o cada una con su ancho. Insertar > Documento trae entero un DOCX, ODT, DOC o RTF.
- Encabezados y pies distintos en pares e impares, «Página X de Y» de una vez, bordes de página, línea entre columnas y marca de agua de texto (guardada como lo hacen Word y LibreOffice).
- Interlineado (múltiple, exacto, mínimo), no dividir el párrafo y salto de página antes, diálogo de Tabulaciones con relleno, y reiniciar, seguir o empezar la numeración en N.
- Leyendas (Ilustración, Tabla, Ecuación, Dibujo) numeradas con campos SEQ e índice de ilustraciones con números de página y enlaces.
- Un navegador (Ctrl+F5) con títulos, tablas, imágenes, comentarios, marcadores y secciones con nombre, que también mueve capítulos enteros.
- Gráficos (Insertar > Gráfico) con una cuadrícula pequeña para escribir o pegar los datos, que luego se editan con doble clic; los datos viajan en un libro dentro del DOCX, como hace Word.
- Encabezados y pies editados en su sitio (doble clic) con número de página, total de páginas y fecha.
- Control de cambios (se ve como en LibreOffice, se graba con Ctrl+Mayús+C, aceptar o rechazar uno o todos, y una lista de ellos en un panel, filtrada por autor o tipo), comparar dos versiones de un documento, combinar copias revisadas y comentarios en el margen (añadir, responder, editar, resolver, borrar).
- Notas al pie y al final con su numeración, que puede empezar de nuevo en cada página o sección, y las del pie al pie de la página, debajo del texto o al final del documento; hipervínculos (Ctrl+clic abre los enlaces web y de correo), marcadores, caracteres especiales.
- Referencias cruzadas a títulos, leyendas, notas y párrafos numerados, por su texto, su número o su página; índice con título, niveles, relleno y enlaces; citas y bibliografía (APA o IEEE) con fuentes que comparten Word y LibreOffice. F9 lo actualiza todo, también lo que hicieron otros programas.
- Arrastrar el texto elegido para moverlo, con Ctrl para copiarlo. Texto automático (Ctrl+F3): guarda una selección con un nombre y la escribe donde sea con solo ese nombre.
- Recuento de palabras en la barra de estado; buscar y reemplazar distinguiendo mayúsculas y palabras completas.
- Pegar con formato desde otros programas (HTML) y copiar como HTML, con las tablas como tablas de verdad en ambos sentidos; una imagen elegida se copia como imagen; Guardar como texto sin formato o HTML.
- Letra capital; separación silábica automática y sinónimos (Ctrl+F7) con los diccionarios de guiones y MyThes de LibreOffice; numeración de líneas; columnas de distinto ancho; marca de agua con imagen.
- Campos: fecha, hora, autor, título, asunto, nombre de archivo, página y total de páginas, al día al abrir, imprimir y exportar a PDF.
- Combinar correspondencia con datos de Excel, ODS o CSV, con vista previa, en un documento nuevo, un PDF o un PDF por registro.
- Sobres (DL, C6, C6/C5, C5, C4, #10 o a medida) en el documento o aparte; hojas de etiquetas y tarjetas de visita con las medidas de las hojas Avery habituales o a medida, todas iguales, una sola o con un registro distinto de la combinación en cada una.
- Ecuaciones de Word (OMML) y de OpenDocument (MathML), en línea o en su propio párrafo, en pantalla, en PDF y al imprimir. Insertar > Ecuación y el doble clic abren un editor con la sintaxis de LibreOffice Math, vista previa al momento y una paleta.
</details>

![El editor de ecuaciones, con la sintaxis de LibreOffice Math y vista previa](docs/images/writer-equation.png)

### RustyCalc
![RustyCalc con un libro de ventas: barras de datos, iconos, escala de colores, autofiltros y dos gráficos](docs/images/calc.png)

523 funciones con recálculo, formato de celdas, formato condicional, gráficos, tablas dinámicas, filtros, ordenar e inmovilizar paneles.

<details>
<summary>Todo lo que hace hoy RustyCalc</summary>

- 523 funciones con recálculo: casi todas las de LibreOffice y Excel (no las que leen cubos o la red, `GROUPBY`, `PIVOTBY`, `OPERACIONES.MÚLTIPLES` ni las de opciones financieras `OPT_*`). Hay `LAMBDA` (también en un nombre definido que se llama a sí mismo), `IMPORTARDATOSDINAMICOS`, expresiones regulares, estadística, bonos, ingeniería y números complejos.
- Matrices dinámicas: `FILTRAR`, `ORDENAR`, `UNICOS`, `SECUENCIA`, `=A1:A5*2`… se extienden por las celdas vecinas y crecen o encogen con sus datos, `#¡DESBORDAMIENTO!` si hay algo en medio, `A1#` para todo el resultado y `@` para un solo valor; fórmulas matriciales clásicas `{=…}` con Ctrl+Mayús+Intro, y constantes matriciales. Se guardan en XLSX como las de Excel y en ODS como fórmulas de matriz.
- Sigue una configuración regional (es-ES, es-MX, en-US, en-GB, en-AU, en-CA, en-IN, fr-FR, de-DE, it-IT, pt-PT, pt-BR, ca-ES): nombres de función como los muestra LibreOffice en ese idioma (SOMME, SUMME, SOMMA, SOMA, SUMA…), separador de argumentos, decimales y millares, fechas, nombres de meses y días, moneda, valores lógicos y nombres de error se escriben y se ven con sus convenciones; los nombres en inglés se aceptan siempre. La ayuda y los nombres de los argumentos, al autocompletar y en el Asistente, salen en el idioma de la interfaz, en los ocho. en-IN agrupa los millares en lakhs y crores (`12,34,567`), igual que los formatos `#,##,##0` y `[$-4009]#,##0` en cualquier configuración, que se conservan en XLSX y ODS. Los archivos no cambian: `=SOMME(A1;A2)` escrita en francés se guarda como `SUM(A1,A2)` y se abre como `=SUMME(A1;A2)` en alemán. Se elige en Herramientas > Preferencias > Configuración regional; por defecto sigue el idioma de la interfaz y el del sistema.
- Las tablas dinámicas, los subtotales y las hojas nuevas llevan rótulos en el idioma de esa configuración («Suma de», «Total general», «Hoja1»); CSV usa su separador y su coma o punto decimal.
- Formato de celdas: números, alineación, fuente, bordes, relleno, protección.
- Formato condicional con escalas de color, conjuntos de iconos y barras de datos.
- Minigráficos (línea, columna, ganancia o pérdida) y formas con texto, flechas y bocadillos: insertar, mover y editar; se guardan en XLSX y ODS.
- Validación de datos con listas desplegables.
- Gráficos: columnas, barras, líneas, áreas, circulares, anillos, dispersión, burbujas, radiales, cotización y combinados, apilados o al 100 %. Un solo diálogo con vista previa cambia los datos (por columnas, por filas o serie a serie), títulos, leyenda, etiquetas, ejes (límites, logarítmico, inverso, cuadrícula, eje secundario), colores por serie o por punto, marcadores, líneas de tendencia con su ecuación y barras de error. Se conservan como gráficos de verdad en XLSX y ODS, y se deshacen en un paso.
- Comentarios, hipervínculos y pegado especial (sumar, restar, multiplicar, dividir, transponer, omitir vacías, enlazar, desplazar celdas; solo fórmulas, valores, formatos, comentarios o validación).
- Elegir varios rangos, filas o columnas con Ctrl, para darles formato, borrarlos, copiarlos (cuando están alineados) o ver su suma en la barra de estado. Arrastrar lo elegido lo mueve; con Ctrl, lo copia.
- Insertar y eliminar celdas desplazando el resto hacia abajo, la derecha, arriba o la izquierda; las fórmulas, celdas combinadas, formato condicional, validación, gráficos y nombres se corrigen.
- Alto de fila y ancho de columna con un número u óptimo; ocultar y mostrar; rellenar en las cuatro direcciones y series (lineal, geométrica, fecha, autorrelleno, con días y meses en siete idiomas).
- Brocha de formato, mostrar las fórmulas, inmovilizar la primera fila o columna.
- Atajos: Ctrl+Mayús+1…6 formatos de número, Ctrl+; fecha y Ctrl+Mayús+; hora, Ctrl+Mayús++ y Ctrl+Mayús+- insertar y eliminar celdas, Ctrl+D y Ctrl+J rellenar abajo y a la derecha, Ctrl+Espacio columna, Mayús+Espacio fila, Ctrl+* datos de alrededor, Ctrl+` fórmulas, Ctrl+Mayús+Intro fórmula matricial, F9 volver a calcular.
- Copiar un rango a LibreOffice Calc, Excel, Google Sheets, un correo o RustyWriter como tabla (valores y formato básico) o como texto separado por tabuladores; las tablas pegadas desde otras hojas de cálculo y páginas web se convierten en celdas con números, negrita, cursiva y colores. Los gráficos y las imágenes se copian como imagen.
- Asistente de funciones (Ctrl+F2 o el botón fx): categorías, búsqueda, un campo por argumento con su valor al momento y la ayuda en tu idioma. La entrada automática completa el texto con lo ya escrito en la columna.
- Dividir la ventana en dos o cuatro paneles con barras que se arrastran; estilos de celda con nombre (Bueno, Malo, Título, Énfasis, Nota…) para aplicar, crear, actualizar y borrar; ambos se guardan en XLSX y ODS.
- El controlador de relleno continúa días de la semana y meses (Ctrl al arrastrar alterna entre serie y copia); opciones de ordenar por mayúsculas, orden natural, orden de días o meses y de izquierda a derecha.
- Filtros (autofiltro, filtro estándar con una o dos condiciones unidas por Y u O, los N mayores o menores o el N %), por color de celda o de letra, filtro avanzado con criterios en celdas y copia a otro sitio, ordenar por varias columnas, rellenar series, quitar duplicados, texto en columnas.
- Cuadro de nombres y Gestionar nombres (Ctrl+F3) para rangos con nombre de ámbito de libro o de hoja.
- Combinar celdas, inmovilizar paneles; insertar, ocultar, mover y copiar filas, columnas y hojas, color de pestaña. Proteger la hoja o la estructura del libro con contraseña opcional y eligiendo qué se sigue permitiendo; se entienden y conservan las contraseñas de Excel y LibreOffice, nunca guardadas en claro.
- Área de impresión, configurar página, tamaño real, escala o ajustar a N × M páginas, filas y columnas que se repiten. Encabezados y pies con tres zonas, campos (página, páginas, fecha, hora, archivo, hoja) y primera página y pares diferentes; vista de saltos de página, que se arrastran. Insertar imagen anclada a una celda.
- Menú Datos: tablas dinámicas (crear, cambiar campos, actualizar, plegar), agrupar con botones de esquema y subtotales, importar CSV con vista previa y opciones al guardar CSV, buscar objetivo, consolidar, escenarios, operaciones múltiples (tablas de datos) y un solver: símplex con números enteros y problemas no lineales sencillos.
- Tablas como las de Excel (Datos > Tabla; Ctrl+T donde el idioma de la interfaz la deja libre y, si no, Ctrl+Alt+T): 60 estilos de tabla con vista previa, filas y columnas con bandas, botones de filtro, fila de totales con una función por columna, referencias estructuradas (`Tabla1[Columna]`, `[@Columna]`) que siguen los cambios de nombre, y crecen al escribir junto a ellas; se guardan como tablas en XLSX y como rangos de base de datos en ODS. La fila de encabezado se puede quitar y volver a poner, y se pueden insertar y borrar columnas atravesando una tabla. Segmentaciones de datos de tablas y tablas dinámicas (Datos > Segmentación de datos): se filtra con un clic, con Ctrl varias a la vez, y se guardan en XLSX; en ODS no existen y solo queda el filtro. Gráficos dinámicos de ocho tipos que se redibujan con su tabla dinámica y tienen botones de campo que la filtran.
- Estadística en una hoja nueva: descriptiva, correlación, covarianza, regresión, ANOVA, pruebas t y F, media móvil e histograma. Formato de tabla en cualquier color.
- Rastrear precedentes, dependientes y errores con flechas, y una lista de los errores de la hoja.
</details>

| Formato condicional | Tablas dinámicas |
|---|---|
| ![El diálogo de formato condicional con una barra de datos, iconos y una escala de colores](docs/images/calc-conditional.png) | ![El diálogo de tabla dinámica: Producto en filas, Región en columnas, suma de Ingresos](docs/images/calc-pivot.png) |

### RustyImpress
![RustyImpress editando una presentación, con el panel de diapositivas y las notas](docs/images/impress.png)

Diapositivas con formas, tablas, gráficos, SmartArt, degradados e imágenes; transiciones y animaciones, clasificador de diapositivas y consola del presentador.

<details>
<summary>Todo lo que hace hoy RustyImpress</summary>

- Diapositivas con formas, tablas, gráficos, SmartArt, degradados e imágenes. Los gráficos se insertan y editan con el mismo diálogo que en RustyWriter y RustyCalc, con sus datos en un libro dentro del PPTX.
- Panel de miniaturas: diapositiva nueva desde un diseño del patrón, cambiar el diseño de una diapositiva, duplicar, borrar, ocultar, reordenar arrastrando. Clasificador de diapositivas (cuadrícula de miniaturas, arrastrar para reordenar).
- Ver > Patrón edita los patrones y sus diseños en el lienzo, con deshacer. Diseño > Fondo (color, imagen o ninguno, para una diapositiva o todas) y Diseño > Colores y fuentes (ocho diseños de serie que se escriben en el tema).
- Varios patrones: añadir, duplicar, renombrar y borrar patrones y diseños (botón derecho en el panel de patrones).
- Importar diapositivas de otra presentación (todas o algunas, con su diseño o con el tuyo), copiar diapositivas entre ventanas con Ctrl+C y Ctrl+V, un álbum de fotos a partir de varias imágenes y una diapositiva resumen con los títulos.
- Insertar > Encabezado y pie: fecha automática o fija, número de diapositiva y texto del pie, si se quiere sin la portada.
- Fecha, hora y número de diapositiva como campos en cualquier punto de un texto.
- Formas: elegir, mover, cambiar el tamaño, girar con el tirador o de 90 en 90°, agrupar y desagrupar, copiar y pegar entre diapositivas y entre ventanas de RustyImpress y RustyDraw (siguen siendo editables), traer al frente y enviar al fondo, relleno y contorno. Las formas copiadas también llegan a otros programas como PNG transparente y, sin nada elegido, la diapositiva se copia como imagen.
- Posición, tamaño y efectos (F4): posición, tamaño y giro exactos, con proporción fija si se quiere; márgenes del texto, ajuste automático, columnas, ajuste de línea y anclaje vertical; sombra, transparencia y esquinas redondeadas. Las imágenes se recortan con el ratón o con números.
- Adelante y atrás un puesto, la brocha de formato en formas y textos, duplicar con desplazamiento (Ctrl+D repite el último) o varias copias de una vez.
- Curvas Bézier, polígonos y polilíneas, que se dibujan pulsando y arrastrando. Editar puntos (F8) mueve, añade y borra puntos, los hace de esquina, suaves o simétricos, y abre o cierra la curva; cualquier forma se convierte en curva. Unir, restar, intersecar o combinar formas.
- Alinear, distribuir e igualar anchos y altos; ajuste a la rejilla, a otras formas y a guías fijas, que se arrastran con el ratón y se guardan en PPTX, ODP y ODG.
- Texto en su sitio con formato, viñetas y numeración a elegir, niveles, interlineado y espacio entre párrafos, sangrías y todos los formatos de carácter de los documentos (superíndice, versalitas, espaciado, tipos de subrayado, resaltado, mayúsculas y minúsculas); cuadros de texto, imágenes (que se pueden cambiar por otra en el mismo sitio) y una biblioteca de unas 120 formas con búsqueda por nombre.
- Tablas: escribir en las celdas, Tab a la siguiente, insertar y borrar filas y columnas, combinar y dividir celdas, igualar filas y columnas, estilos de tabla con sus opciones, y bordes, relleno y márgenes de las celdas elegidas (arrastrando o con Mayús+clic).
- Enlaces a páginas web, a otras diapositivas y a movimientos del pase (siguiente, última vista, terminar…) en el texto y en objetos enteros, que se siguen al presentar.
- Comentarios de diapositiva: añadir, cambiar, borrar e ir de uno a otro.
- Panel de animación: reordenar, quitar y cambiar tiempos de los efectos, cambiar efecto, inicio y dirección, con vista previa; repeticiones (un número de veces, hasta el clic o hasta el final de la diapositiva), ida y vuelta, rebobinado y comienzo y final suaves; texto que entra de una vez, por párrafos, por palabras o por letras; un sonido WAV por efecto; efectos que empiezan al hacer clic en otra forma; las animaciones de objeto se conservan en PPTX y ODP.
- Configuración de la presentación: repetir hasta Esc, empezar en cualquier diapositiva, usar o no los tiempos; presentaciones personalizadas; ensayar intervalos.
- Vista Esquema (editar títulos y viñetas de todas las diapositivas, niveles con Tab y Mayús+Tab) y vista Página de notas.
- Vídeo y sonido conservados en PPTX y ODP y reproducidos en el pase con el reproductor del sistema; cualquier transición puede llevar un sonido WAV incrustado.
- Buscar y reemplazar en todas las diapositivas, zoom, notas del orador, deshacer y rehacer, exportar a PNG la diapositiva a la vista o todas y presentaciones nuevas desde una plantilla 16:9 incluida.
- Presentación a pantalla completa con 21 tipos de transición (desvanecer, empujar, barrido, cubrir, dividir, persianas, peine, rueda, noticias…), los efectos de entrada, salida y énfasis más usados de PowerPoint con sus direcciones, y trayectorias de movimiento: rectas, arcos, curvas, formas o dibujadas a mano. Los efectos empiezan al hacer clic, con el anterior o después de él. Las diapositivas pasan al hacer clic o solas a los 2 a 60 segundos.
- Durante la presentación: un número e Intro salta a esa diapositiva, Inicio/Fin, la rueda del ratón, B o W para pantalla negra o blanca, L para el puntero láser, menú del botón derecho (siguiente, anterior, ir a la diapositiva, terminar); el cursor se esconde a los 3 s; Esc termina.
- Consola del presentador con la diapositiva actual y la siguiente, notas de tamaño ajustable, cronómetro con pausa y puesta a cero, reloj, contador de diapositivas y una tira de miniaturas para saltar. Con dos monitores, la presentación va a pantalla completa en uno y la consola en el otro (se pueden intercambiar); con uno, la C cambia entre las dos.
- Atajos: Ctrl+M diapositiva nueva, Ctrl+D duplicar, flechas para mover (con Ctrl, en pasos finos), Tab y Mayús+Tab cambian el nivel de la lista, F2 o Intro editan el texto de la forma elegida, Ctrl+rueda o Ctrl+más/menos para el zoom (Ctrl+0 ajusta), F4 posición y tamaño, F8 edita los puntos, Ctrl+Mayús+RePág/AvPág un puesto adelante o atrás, Mayús+F3 duplica con opciones (al escribir, cambia mayúsculas y minúsculas), Ctrl+Alt+K enlace, Ctrl+Alt+C comentario, F5 presenta.
</details>

![La consola del presentador: diapositiva actual y siguiente, notas, cronómetro y miniaturas](docs/images/impress-presenter.png)

### RustyDraw
![RustyDraw con un diagrama de flujo: formas de proceso, decisión y datos unidas con conectores](docs/images/draw.png)

Diagramas y dibujos sobre el motor de RustyImpress, con conectores que siguen pegados a sus formas.

<details>
<summary>Todo lo que hace hoy RustyDraw</summary>

- Páginas con panel de miniaturas (añadir, duplicar, borrar, reordenar); Archivo > Página para nombre, tamaño (A3, A4, A5, Carta, Legal, 16:9 o a medida) y orientación.
- Herramientas de líneas, flechas, conectores (estándar en codo, rectos y curvos) que siguen pegados a sus formas cuando se mueven, mano alzada (que se cierra si termina donde empezó), líneas de cota, cuadros de texto e imágenes.
- Curvas, polígonos, edición de puntos y combinación de formas, como en RustyImpress; puntos de adhesión propios en cualquier forma para los conectores (botón derecho).
- Una galería con unas 120 formas: básicas, símbolos, flechas, diagrama de flujo, llamadas y estrellas.
- Rellenos: color liso, degradados lineales y radiales, tramas y transparencia.
- Capas: mostrar u ocultar, bloquear, añadir y mover formas entre ellas (se guardan en ODG).
- Reglas en centímetros, ajuste a otras formas y a la página con líneas guía; guías fijas, que se sacan de las reglas.
- Grosor, trazo y puntas de línea, color de relleno y de contorno, giro con el tirador o de 90 en 90°, volteos, agrupar, alinear y distribuir, ajustar a la rejilla (también el giro, de 15 en 15°).
- Zoom con Ctrl+rueda y desplazamiento, deshacer y rehacer para todo.
- Guarda ODG; exporta a PDF (todas las páginas) y la página actual o la selección a PNG o SVG; Insertar > Imagen también acepta SVG como formas editables.
- **Abre archivos PDF para editarlos**, como LibreOffice Draw: cada página pasa a ser una página de dibujo, con el texto en cuadros editables (las líneas de un párrafo unidas en un cuadro, las fuentes buscadas entre las instaladas por su nombre, negrita, cursiva y color), los trazados vectoriales como formas y las imágenes como imágenes. Los PDF cifrados piden su contraseña. El PDF nunca se sobrescribe: al guardar se ofrece ODG, y se puede volver a exportar a PDF. Nunca es el programa predeterminado para PDF.
</details>

### En todos los programas
- **Ortografía y autocorrección:** subrayado ondulado rojo con los diccionarios Hunspell del sistema (texto, celdas visibles, la celda que se edita, diapositivas y notas), sugerencias con el botón derecho, F7 para revisar palabra por palabra y el idioma del documento en Herramientas. Autocorrección al escribir, como en LibreOffice: mayúscula al empezar la frase, dos mayúsculas iniciales, una tabla de reemplazos por idioma (editable), comillas tipográficas, rayas y, en RustyWriter, `*negrita*`, `_subrayado_`, enlaces web y de correo y completar palabras (opcional). Ctrl+Z justo después de una corrección deshace solo la corrección; dentro de las fórmulas de RustyCalc no se corrige nada.
- **Exportar a PDF:** texto buscable, con opciones de intervalo de páginas, imágenes sin pérdidas o en JPEG a 300 o 150 ppp, marcadores a partir de títulos, hojas o diapositivas, enlaces activos (web y saltos del índice), comentarios como notas del PDF, PDF/A-2b, PDF etiquetado para lectores de pantalla (Accesibilidad universal, PDF/UA: títulos, párrafos, listas, tablas, figuras con su texto alternativo, enlaces y notas, dejando fuera de la lectura cabeceras, pies y números de página), formularios PDF rellenables a partir de los campos de formulario de RustyWriter (texto, casillas y listas desplegables), y título, autor y asunto.
- **Imprimir (Ctrl+P):** un diálogo propio con las impresoras del sistema (CUPS en Linux y macOS, la cola de Windows) y su estado, copias y intercalar, intervalo de páginas (todas, la actual, la selección o "1-3, 5"), doble cara por el borde largo o el corto, orientación, tamaño de papel y bandeja, 1, 2 o 4 páginas por hoja y vista previa al momento. RustyCalc imprime la selección, la hoja activa o el libro entero, respetando el área de impresión y las filas de títulos repetidas; RustyImpress imprime diapositivas, páginas de notas o documentos con 3 o 6 diapositivas por página. Sin impresoras, o si en Windows o macOS no se admite el trabajo, abre el PDF en tu visor.
- **Recuperación y plantillas:** copias de recuperación de lo no guardado (se ofrecen tras un cierre inesperado) y guardado automático opcional; Archivo > Nuevo desde plantilla, con carta, currículum, informe, fax, factura, presupuesto, presupuesto mensual, horario semanal y presentaciones en blanco incluidos, más las tuyas de la carpeta de plantillas XDG; Archivo > Guardar como plantilla.
- **Buscar y reemplazar** distinguiendo mayúsculas, palabras completas y con expresiones regulares (Alt+C, Alt+W, Alt+R), y **Buscar todo** con la lista de coincidencias y dónde están.
- **Contraseñas:** abre docx, xlsx y pptx con contraseña (cifrado Agile y Standard) y odt, ods, odp y odg (AES con PBKDF2 o Argon2id, y el antiguo Blowfish), y los `.doc`, `.xls` y `.ppt` antiguos (XOR, RC4 y RC4 CryptoAPI; se guardan como docx, xlsx o pptx con la misma contraseña); los mantiene cifrados con la misma contraseña al guardar, y ofrece Archivo > Guardar con contraseña… y Archivo > Quitar la contraseña. Las contraseñas nunca se guardan y los documentos protegidos nunca dejan copias en claro (copias de recuperación, vistas previas de impresión y copias a formatos sin cifrado se rechazan o se preguntan antes).
- **Firmas digitales:** los documentos firmados con XML-DSig o XAdES (odt, ods, odp, odg y docx, xlsx, pptx, como los firman LibreOffice y Microsoft Office) se comprueban al abrirlos, sin retrasarlo: la barra dice si la firma es válida, si el documento se modificó después de firmarlo o si el certificado no se ha podido comprobar, y Archivo > Firmas digitales… muestra quién firmó, cuándo, el emisor, la validez del certificado y si llega a una raíz de confianza del sistema. Archivo > Firmar digitalmente… firma (XAdES-BES, RSA-SHA256 o ECDSA) con un certificado personal en un archivo `.p12` o `.pfx`, como el de la FNMT; su contraseña nunca se guarda, solo dónde está el archivo. Guardar un documento firmado con cambios pregunta antes y quita las firmas. Los PDF firmados (PAdES y adbe.pkcs7, como los firman poppler u OpenSSL) se comprueban igual al abrirlos en RustyDraw, distinguiendo las firmas añadidas después y los añadidos inocuos de los cambios en lo firmado; Archivo > Exportar como PDF firmado… firma cualquier documento al exportarlo, y Firmar PDF existente… añade otra firma a un PDF tal como está en el disco (con una actualización incremental, así que las firmas anteriores y PDF/A siguen valiendo; PDF/UA también con la primera firma, pero el campo invisible de las siguientes queda fuera de las etiquetas para no tocar lo firmado), avisando antes si el PDF tiene anotaciones, capas, un formulario XFA, acciones u objetos ocultos que RustyDraw no dibuja. Lo que se añada después de una firma, salvo otra firma invisible, metadatos o datos que nada muestra, como una anotación, cuenta como un cambio, igual que lo que otros programas pudieran leer de otra manera; un PDF con restos de una firma que se le quitó lo dice.
- **Archivo > Propiedades:** título, asunto, autor, palabras clave, comentarios, categoría, fechas y estadísticas, guardados en los metadatos del archivo.
- **Portapapeles:** al copiar se ofrecen todos los formatos que otro programa pueda querer (texto, HTML, PNG, formas editables) y cada uno se prepara solo cuando se pega; las imágenes de otros programas se pegan en documentos, celdas y diapositivas. Funciona en Wayland, X11, Windows y macOS; la selección del botón central (PRIMARY) funciona en X11 y en los compositores Wayland que la tienen, en documentos, cuadros de texto y campos de texto.
- **Caracteres especiales** con búsqueda por nombre o código y los últimos usados primero; **hipervínculos** con Ctrl+Alt+K en todos los programas.
- **Letras, tamaños y colores:** la lista tiene todas las letras instaladas, cada una dibujada con ella misma, con búsqueda al escribir y las recientes arriba; cualquier tamaño y cualquier color (paleta, espectro o `#RRGGBB`).
- **Atajos de teclado:** los de LibreOffice en cada idioma de la interfaz. En español se quedan los de siempre (Ctrl+N o Ctrl+B negrita, Ctrl+K o Ctrl+I cursiva, Ctrl+U subrayado, Ctrl+S o Ctrl+G guardar) y se añaden Ctrl+E o Ctrl+T centrar, Ctrl+R derecha, Ctrl+J justificar, Ctrl+Mayús+L izquierda y Ctrl+1 a 4 para los títulos; Herramientas > Preferencias los cambia por los exactos de LibreOffice. Ayuda > Atajos de teclado enseña los que funcionan en el documento abierto.
- **Archivos de texto:** los `.txt` conservan su codificación y sus saltos de línea, los `.html` su cabecera y sus scripts, y los `.md` el código de lo que no tiene otro sitio (imágenes, HTML, notas); después de guardar, un aviso dice lo que el formato no puede contener.
- **Imágenes desde archivo:** PNG, JPEG, GIF, BMP, WebP, TIFF y SVG (que se conserva en el documento con un PNG para los programas antiguos; formas editables en RustyImpress y RustyDraw).
- **Exportar** a RTF y a libros electrónicos EPUB 3 desde RustyWriter (Archivo > Exportar a EPUB, o `--convert doc.docx libro.epub`: un capítulo por título principal o salto de página, índice, estilos, imágenes con su texto alternativo, notas al final de cada capítulo y portada opcional), y a SVG la diapositiva actual desde RustyImpress, además de PDF, PNG, HTML, Markdown, texto y CSV.
- **Fontwork (WordArt):** Insertar > Fontwork en RustyWriter, RustyImpress y RustyDraw, con una galería de estilos; el texto se curva por los 40 trazados de texto de OOXML, conserva relleno, contorno y sombra, se escribe como texto normal y se deforma con sus tiradores amarillos (en diapositivas y dibujos). Se guarda en PPTX, DOCX, ODP, ODG y ODT de modo que PowerPoint, Word y LibreOffice lo abren como suyo, y sale en PDF como contornos vectoriales.
- **Texto de derecha a izquierda** (árabe, hebreo, persa, urdu), con el algoritmo bidireccional de Unicode: texto mezclado, números y paréntesis en su orden, línea a línea. En RustyWriter, Formato > Párrafo > Dirección del texto, Formato > De izquierda a derecha (Ctrl+Mayús+A) y De derecha a izquierda (Ctrl+Mayús+D) y dos botones en la barra; la alineación, las sangrías y los números de lista pasan al otro lado, las tablas de derecha a izquierda empiezan por la derecha, y el cursor, los clics y las flechas siguen al texto. RustyCalc alinea a la derecha el texto de derecha a izquierda y da la vuelta a hojas enteras (la columna A a la derecha, desde el menú de celdas o la pestaña de la hoja); RustyImpress y RustyDraw tienen párrafos de derecha a izquierda en los cuadros de texto. Se guarda en DOCX (`w:bidi`, `w:rtl`, `w:bidiVisual` y la fuente, tamaño, negrita, cursiva e idioma de escritura compleja), ODT, ODS, ODP y ODG (`writing-mode`), XLSX (`rightToLeft`) y PPTX (`rtl`); en los PDF exportados se busca y se copia en orden de lectura. Las letras que no tiene una fuente salen de otra instalada que sí las tiene.
- **Teclado y accesibilidad:** funciona con lectores de pantalla (Orca en Linux, NVDA y Narrador en Windows, VoiceOver en macOS, mediante AccessKit): menús, barras de herramientas, pestañas, diálogos y sus campos, la página de RustyWriter como texto con niveles de título, la celda activa de RustyCalc con su fórmula, y la diapositiva y la forma elegida en RustyImpress y RustyDraw; nada de ello se construye ni se conecta si ningún lector lo pide. F10 y Alt+letra abren los menús, F6 recorre las barras como en LibreOffice, Mayús+F10 o la tecla Menú abren el menú contextual, la opción elegida con el teclado se recuadra, y hay temas de alto contraste (claro y oscuro).
- **Preferencias:** tu nombre, cada cuánto se hace la copia de recuperación, tema, idioma del corrector, unidades, fuente por defecto, idioma de la interfaz y configuración regional de las hojas.
- **Como en casa en Windows y macOS:** métodos de entrada para chino, japonés y coreano, el tema claro u oscuro del sistema según cambia, y los documentos recientes en la Jump List y en el Dock; en macOS, barra de menús con Abrir reciente, Opción para escribir símbolos y Control con clic para los menús contextuales.
- **Temas claro y oscuro**, e **interfaz en español, inglés, francés, alemán, italiano, portugués (Portugal y Brasil) y catalán** (también para el valenciano), con la terminología de LibreOffice en cada uno: sigue los idiomas del sistema por orden (LANGUAGE y LANG en Linux, el idioma de pantalla de Windows, la lista de idiomas de macOS) e inglés para cualquier otro. Se elige en Herramientas > Preferencias > Idioma de la interfaz, o con `RUSTYOFFICE_LANG=fr` (`es`, `en`, `fr`, `de`, `it`, `pt`, `pt-BR`, `ca`). El texto de los documentos nunca se traduce.

| Tema oscuro | |
|---|---|
| ![RustyWriter con el tema oscuro](docs/images/writer-dark.png) | ![RustyCalc con el tema oscuro](docs/images/calc-dark.png) |
| ![RustyImpress con el tema oscuro](docs/images/impress-dark.png) | ![RustyDraw con el tema oscuro](docs/images/draw-dark.png) |

## Descargar
Los paquetes preliminares están en la [página de versiones](https://github.com/mixtoko/rustyoffice/releases). `SHA256SUMS` lleva la suma de comprobación de cada archivo. Ningún paquete cambia tus programas predeterminados: los programas solo aparecen en "Abrir con".

| Sistema | x86_64 / x64 | aarch64 / Arm64 |
|---|---|---|
| **Windows 10 y 11** | [instalador `…-windows-x64-setup.exe`, paquete `…-windows-x64.msi`, portátil `…-windows-x64.zip`](https://github.com/mixtoko/rustyoffice/releases) | [instalador `…-windows-arm64-setup.exe`, paquete `…-windows-arm64.msi`, portátil `…-windows-arm64.zip`](https://github.com/mixtoko/rustyoffice/releases) |
| **macOS 11 o posterior** | [universal `…-macos-universal.dmg`](https://github.com/mixtoko/rustyoffice/releases) (Intel y Apple silicon) | el mismo `.dmg` |
| **Debian, Ubuntu, Mint** | [`rustyoffice_…_amd64.deb`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice_…_arm64.deb`](https://github.com/mixtoko/rustyoffice/releases) |
| **Fedora, openSUSE, RHEL 10** | [`rustyoffice-….x86_64.rpm`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-….aarch64.rpm`](https://github.com/mixtoko/rustyoffice/releases) |
| **Arch Linux, Manjaro** | [`rustyoffice-bin-…-x86_64.pkg.tar.zst`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-bin-…-aarch64.pkg.tar.zst`](https://github.com/mixtoko/rustyoffice/releases) |
| **Alpine Linux** | [`rustyoffice-…-alpine-x86_64.apk`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-…-alpine-aarch64.apk`](https://github.com/mixtoko/rustyoffice/releases) |
| **Cualquier Linux** | [`rustyoffice-…-linux-x86_64.flatpak`](https://github.com/mixtoko/rustyoffice/releases), [`….snap`](https://github.com/mixtoko/rustyoffice/releases), [`RustyOffice-…-x86_64.AppImage`](https://github.com/mixtoko/rustyoffice/releases), [`rustyoffice-…-linux-x86_64.tar.gz`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-…-linux-aarch64.flatpak`](https://github.com/mixtoko/rustyoffice/releases), [`….snap`](https://github.com/mixtoko/rustyoffice/releases), [`RustyOffice-…-aarch64.AppImage`](https://github.com/mixtoko/rustyoffice/releases), [`rustyoffice-…-linux-aarch64.tar.gz`](https://github.com/mixtoko/rustyoffice/releases) |

### Instalar
#### Windows (10 y 11, x64 o Arm64)
- **Instalador:** ejecuta `rustyoffice-VERSIÓN-windows-x64-setup.exe` (o `-arm64-`). Se instala solo para tu usuario, sin permisos de administrador, y añade RustyOffice, RustyWriter, RustyCalc, RustyImpress y RustyDraw al menú Inicio. El instalador todavía no está firmado, así que SmartScreen puede decir que el editor es desconocido: pulsa *Más información* y luego *Ejecutar de todas formas*. Se desinstala desde *Configuración > Aplicaciones*.
- **Paquete MSI**, para administradores e instalaciones desatendidas: `msiexec /i rustyoffice-VERSIÓN-windows-x64.msi /qn` lo instala para tu usuario; añade `ALLUSERS=1` (desde una consola de administrador) para instalarlo para todos, y `ADDLOCAL=Main` para que RustyOffice no aparezca en "Abrir con". Con doble clic pregunta qué instalar. Un `.msi` más nuevo sustituye al anterior del mismo ámbito; `msiexec /x ARCHIVO.msi /qn` lo desinstala. El instalador y el paquete MSI no pueden estar instalados a la vez.
- **Portátil:** descomprime `rustyoffice-VERSIÓN-windows-x64.zip` donde quieras y ejecuta `rustyoffice.exe`. `rustyoffice.exe --component rustywriter` (o `rustycalc`, `rustyimpress`) abre directamente un programa.

#### macOS (11 Big Sur o posterior, Apple silicon e Intel)
Abre `rustyoffice-VERSIÓN-macos-universal.dmg` y arrastra **RustyOffice** a *Aplicaciones*. Una sola app lleva toda la suite: abre el lanzador, y los documentos se abren en ventanas de RustyWriter, RustyCalc o RustyImpress.

RustyOffice lleva una firma ad hoc, pero no la de un Apple Developer ID, así que Gatekeeper la bloquea la primera vez:
- **macOS 14 y anteriores:** pulsa con Control (o con el botón derecho) RustyOffice en *Aplicaciones*, elige *Abrir* y luego *Abrir* otra vez.
- **macOS 15 y posteriores:** ábrela una vez y cierra el aviso; luego ve a *Ajustes del Sistema > Privacidad y seguridad*, baja y pulsa *Abrir igualmente*.
- **O, en el Terminal:** `xattr -dr com.apple.quarantine /Applications/RustyOffice.app`

Solo hace falta la primera vez.

#### Linux (x86_64 o aarch64)
| Distribución | Paquete | Se instala con |
|---|---|---|
| Debian, Ubuntu, Mint | `rustyoffice_VERSIÓN_amd64.deb` (`_arm64.deb`) | `sudo apt install ./rustyoffice_*.deb` |
| Fedora, RHEL 10 y derivadas | `rustyoffice-VERSIÓN.x86_64.rpm` (`.aarch64.rpm`) | `sudo dnf install ./rustyoffice-*.rpm` |
| openSUSE | el mismo `.rpm` | `sudo zypper install --allow-unsigned-rpm ./rustyoffice-*.rpm` |
| Arch Linux, Manjaro | `rustyoffice-bin-VERSIÓN-1-x86_64.pkg.tar.zst` (`-aarch64`) | `sudo pacman -U ./rustyoffice-bin-*.pkg.tar.zst` |
| Alpine 3.22 o posterior | `rustyoffice-VERSIÓN-alpine-x86_64.apk` (`-aarch64`) | `sudo apk add --allow-untrusted ./rustyoffice-*.apk` |
| Cualquier distribución, Flatpak | `rustyoffice-VERSIÓN-linux-x86_64.flatpak` (`-aarch64`) | `flatpak install --user ./rustyoffice-*.flatpak` (trae el entorno de Flathub) |
| Cualquier distribución con snapd | `rustyoffice-VERSIÓN-linux-x86_64.snap` (`-aarch64`) | `sudo snap install --dangerous ./rustyoffice-*.snap` (no está en la tienda y por eso snapd pide esa opción) |
| Cualquier distribución | `RustyOffice-VERSIÓN-x86_64.AppImage` (`-aarch64`) | `chmod +x RustyOffice-*.AppImage` y ejecútalo |
| Cualquier distribución, sin root | `rustyoffice-VERSIÓN-linux-x86_64.tar.gz` (`-aarch64`) | descomprímelo y ejecuta `./install.sh` (en `~/.local`; `./install.sh --uninstall` lo quita) |

Funciona en Wayland y en X11, con portapapeles nativo en los dos (sin `wl-clipboard` ni `xclip`): texto, formato, tablas e imágenes en ambos sentidos y pegar la selección con el botón central; en X11 lo copiado sigue disponible al cerrar la ventana. Las versiones de Linux necesitan glibc 2.35 o posterior (Ubuntu 22.04, Debian 12, Fedora 36 o más nuevas); el paquete de Alpine está compilado para musl.

## Compilar
Hace falta una versión estable reciente de Rust.

```sh
git clone https://github.com/mixtoko/rustyoffice
cd rustyoffice
./install.sh            # Linux: compila e instala en ~/.local, sin root
./install.sh --uninstall   # desinstala
```

En Windows y macOS, `cargo build --release -p rustyoffice` deja el programa en `target/release/rustyoffice`; los paquetes se hacen con `tools/packaging/` (ver `.github/workflows/release.yml`).

## Estado y planes
RustyOffice es una alfa: se usa a diario con documentos reales, pero aún tiene asperezas. Lo que todavía no funciona:
- Las macros se conservan al guardar, pero nunca se ejecutan. La «contraseña para modificar» no se respeta.
- Firmas digitales: no se comprueba la revocación (ni OCSP ni CRL: nada sale a la red), las firmas no llevan sello de tiempo (XAdES-T, PAdES-T), las firmas que se añaden a un PDF son invisibles (sin recuadro de firma en la página), las firmas de macros no se leen y los documentos con contraseña aún no se pueden firmar. Las firmas con SHA-1 o claves RSA de menos de 2048 bits salen como válidas con un algoritmo débil, y los certificados que no son para firmar documentos (como los de servidores web) como no válidos. En Windows los certificados salen como no comprobados, porque no se leen las raíces del sistema.
- OpenDocument es más reciente que los formatos de Office y está menos probado: guarda una copia de los `.odt`, `.ods` y `.odp` importantes.
- Las versiones de Windows y macOS son nuevas y están menos probadas que la de Linux.
- Los PDF etiquetados solo se declaran PDF/UA si todas las imágenes tienen texto alternativo, y no se han pasado por un validador de PDF/UA; las diapositivas se etiquetan como párrafos en el orden en que se dibujan. Los formularios PDF no se crean en los PDF/A (sus fuentes no van incrustadas) y las fechas son campos de texto. Los libros EPUB no llevan fuentes incrustadas, ni ecuaciones en MathML, ni gráficos (solo su texto alternativo).
- Al importar un PDF no se usan las fuentes que lleva dentro (se elige una instalada por su nombre), los recortes solo se aplican por su rectángulo, los degradados y tramas pasan a colores lisos, las imágenes JPEG 2000, JBIG2 y de fax se quedan fuera y todas las páginas toman el tamaño de la primera.

## Contribuir
Las contribuciones son bienvenidas en español o en inglés: mira [CONTRIBUTING.md](CONTRIBUTING.md). El desarrollo sigue git flow: **las pull requests van a `develop`**. El código y los comentarios están en inglés; los textos de la interfaz se escriben en español y se traducen en `crates/app/i18n/<idioma>.tsv` (`tools/i18n_extract.py` dice qué le falta a cada idioma).

- `cargo test --workspace`
- `rustyoffice --screenshot ARCHIVO salida.png` dibuja la ventana en una imagen sin abrirla y puede simular clics y teclas (`--script`); `rustyoffice --pdf ARCHIVO salida.pdf` exporta sin ventana.
- `cargo test -p odf -- --ignored libreoffice` comprueba que LibreOffice abre los ODS que escribe RustyCalc (sin ventana y con un perfil de usar y tirar); `ODF_COMPARAR=a.ods:b.ods cargo test -p odf -- --ignored comparar_con_libreoffice --nocapture` compara la traducción de ODS reales con la de LibreOffice.
- `tools/measure.sh` mide arranque, memoria y CPU en reposo en un compositor invisible. El rendimiento es una función más: cada cambio se mide antes y después.
- **Antes de cada fusión**, `tools/bench.sh --compare`: compila, crea en `target/bench` archivos de prueba pequeños y grandes (Excel y CSV de 100.000 filas, Word de 300 páginas, PowerPoint de 50 diapositivas con fotos) y mide lectura, primer dibujo, latencia de pulsaciones en RustyWriter y RustyCalc (primer clic, letras e Intro por separado), PDF, memoria, CPU en reposo y tamaño del binario. Lo que empeore más de un 10 % respecto a `tools/baseline.txt` sale en rojo y el script termina con 1. Con la máquina cargada, mejor `--against BINARIO_ANTERIOR`, que mide los dos por turnos. `--save` rehace la línea base; `--quick` mide solo lo pequeño y sin ventana.
- `tools/startup_order.py` pone al principio del binario el código que se ejecuta al abrir un componente (`crates/rustyoffice/startup.ld`, que usan las compilaciones release en Linux y los BSD), así cada ventana tiene unos 4 MB menos de él en memoria. Hay que volver a pasarlo tras cambios grandes en el arranque; si la lista se queda vieja, solo ayuda menos. El banco de pruebas saca los binarios de la caché de páginas antes de medir, porque el PSS depende de cómo llegaron allí.
- `tools/compare_libreoffice.py` hace la comparación de arriba; `tools/screenshots.sh` hace las capturas de `docs/images` con los documentos de ejemplo que escribe `tools/samples.py`.

## Arquitectura
Un espacio de trabajo de Cargo con crates pequeños: `ooxml` (ZIP, XML, temas, formatos) → `spreadsheet` (hojas de cálculo), `document` (textos) y `presentation` (diapositivas) → `layout` (páginas) → `render` (dibujo por CPU, sin GPU) y `pdf` → `app` (ventanas, entrada y los cuatro programas). `odf` y `binary` traducen en memoria OpenDocument, los formatos antiguos y RTF a OOXML; `equations` compone las ecuaciones y `spellcheck` revisa la ortografía.

## Apoyar el proyecto
Si RustyOffice te ahorra tiempo, puedes apoyarlo en Ko-fi.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/mixtoko)

## Licencia
[Mozilla Public License 2.0](LICENSE), la misma licencia que LibreOffice. Las fuentes Carlito y Caladea incluidas conservan sus propias licencias (en `crates/render/fonts`), igual que las bibliotecas que lleva el programa ([lista y textos](THIRD-PARTY-LICENSES.txt)).
