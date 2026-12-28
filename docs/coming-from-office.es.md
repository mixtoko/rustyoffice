# Si vienes de Microsoft Office o de LibreOffice

Qué es igual, qué se llama de otra forma, qué pasa con tus archivos y qué no hay. *[In English](coming-from-office.md)*

[En cinco minutos](#en-cinco-minutos) · [Tus archivos](#tus-archivos) · [Lo que no hay](#lo-que-no-hay) · [Dónde está cada cosa](#dónde-está-cada-cosa): [RustyWriter](#rustywriter), [RustyCalc](#rustycalc), [RustyImpress](#rustyimpress), [RustyDraw](#rustydraw)

| Si usabas | Usa |
|---|---|
| Word, Writer | **RustyWriter** |
| Excel, Calc | **RustyCalc** |
| PowerPoint, Impress | **RustyImpress** |
| Visio, Draw (y para cambiar, rellenar o unir PDF) | **RustyDraw** |

## En cinco minutos

1. **Instálalo junto a lo que tienes.** No quita ni cambia ningún otro programa, ni cuál abre tus archivos con doble clic. [Paquetes para cada sistema](../README.es.md#descargar).
2. **Elige menús o cinta.** Empieza con menús y una barra de botones, en el orden de LibreOffice, y la primera vez una barra ofrece la cinta. Si vienes de Microsoft Office, elige **Ver > Interfaz > Cinta de opciones**: pestañas como Inicio, Insertar, Disposición o Revisar, con las órdenes en grupos. Puedes volver cuando quieras, y las dos tienen las mismas órdenes.
3. **Elige los atajos.** Empiezan los de RustyOffice, que son casi los de LibreOffice en español. En **Herramientas > Preferencias…**, pestaña *General*, *Atajos de teclado*, puedes poner los de LibreOffice tal cual o los de Microsoft Office. Los más comunes (Ctrl+C, Ctrl+Z, Ctrl+P) no cambian; otros sí, como F12 para guardar con otro nombre. **Ayuda > Atajos de teclado** enseña los que funcionan.
4. **Si no encuentras algo, escribe su nombre.** Pulsa Mayús+Esc (**Ayuda > Buscar una orden…**) y escríbelo como lo conoces: «Inmovilizar paneles», «Combinar y centrar». Entiende los nombres de Microsoft Office y de LibreOffice.
5. **Si no sabes cómo se hace algo, pulsa F1.** Es una [guía por tareas](guide.es.md), con botones que hacen los pasos.
6. **Prueba primero con copias.** RustyOffice es una beta. Abre unos cuantos archivos tuyos, míralos, cambia algo, guarda con otro nombre y abre el resultado en el programa que tenías.

## Tus archivos

**Los archivos de Word, Excel y PowerPoint son el formato propio.** No se importan: los cambios se escriben sobre el archivo original, y lo que RustyOffice no entiende se copia como estaba. Los documentos nuevos son `.docx`, `.xlsx` y `.pptx`. Si prefieres OpenDocument: **Herramientas > Preferencias…**, pestaña *Documentos nuevos*.

| Formato | Abre | Guarda |
|---|:---:|:---:|
| `.docx` `.dotx` `.docm` `.dotm`, `.xlsx` `.xltx` `.xlsm` `.xltm`, `.pptx` `.potx` `.ppsx` `.pptm` `.potm` `.ppsm` | ✓ | ✓ |
| `.odt` `.ott`, `.ods` `.ots`, `.odp` `.otp`, `.odg` `.otg` | ✓ | ✓ |
| `.fodt`, `.fods`, `.fodp`, `.fodg` (OpenDocument en un solo archivo XML) | ✓ | como los demás de OpenDocument |
| `.doc` `.dot`, `.xls` `.xlt`, `.ppt` `.pps` `.pot`, `.xlsb` | ✓ | como `.docx`, `.xlsx` o `.pptx` |
| `.rtf` | ✓ | ✓, tras decir lo que se perdería |
| `.csv` `.tsv` `.tab`, `.txt`, `.md`, `.html` | ✓ | ✓, solo lo que cabe en el formato |
| `.pdf` | ✓, en RustyDraw | un PDF nuevo, nunca encima del que abriste |
| `.epub` | | ✓, desde RustyWriter |

Lo que conviene saber antes de fiarte:

- **No se ha probado con el propio Microsoft Office.** Lo que escribe se comprueba con LibreOffice. Si un archivo hecho aquí se ve mal en Word, Excel o PowerPoint, [avísanos](https://github.com/mixtoko/rustyoffice/issues).
- **Tipos de letra.** Si no tienes Calibri y Cambria, se dibujan con Carlito y Caladea, que ocupan lo mismo. Con otros tipos de letra que no tenga tu ordenador, las líneas y las páginas pueden cortarse en otro sitio: pasa en cualquier programa.
- **De Office a OpenDocument y vuelta.** Lo que no cabe en OpenDocument se guarda dentro del archivo y vuelve al guardarlo otra vez como archivo de Office, salvo que otro programa lo guarde entre medias. Se avisa al guardar.
- **Las macros** se conservan en el archivo y nunca se ejecutan (mira más abajo). Las de los `.xlsb` y los formatos antiguos no se conservan, ni al pasar de Office a OpenDocument.
- **Contraseñas.** Los archivos con contraseña para abrirlos se leen y se guardan, en las dos familias.
- **Documentos que tiene abiertos otro.** Te avisa si LibreOffice o Microsoft Office tienen abierto el archivo.

## Lo que no hay

| Echas de menos | Qué hacer |
|---|---|
| **Macros** (VBA, Basic de LibreOffice) y complementos | Se conservan, no se ejecutan. Los libros que dependen de ellas necesitan el programa para el que se hicieron |
| **Bases de datos** (Access, Base) | No se abren. Exporta la tabla o la consulta como CSV y ábrela en RustyCalc |
| **Power Query y conexiones a bases de datos** | **Datos > Traer datos de una dirección web…** y **Datos > Traer datos de HTML o XML…** traen tablas, y **Datos > Actualizar todo** las vuelve a leer. Lo demás no se actualiza |
| **La nube y escribir varios a la vez** (OneDrive, SharePoint, Google Drive) | Trabaja en la carpeta que tu programa de la nube guarda en el ordenador, de uno en uno. Para juntar lo que han escrito varios: control de cambios, comentarios, **Archivo > Comparar documento…** y **Archivo > Combinar documento…** (en RustyWriter) |
| **Correo, calendario, notas** (Outlook, OneNote) | No son parte de la suite. **Archivo > Enviar por correo…** abre tu programa de correo con el documento adjunto |
| **Versiones para móvil, tableta y navegador** | Solo hay para Windows, macOS y Linux |
| **Traducir, dictar, asistentes** (Copilot) | No hay IA dentro, y RustyOffice no envía ningún documento a ninguna parte. Puedes conectar el agente que ya uses, a las carpetas que elijas: **Ayuda > Conectar un agente de IA…** ([cómo, y qué vigilar](mcp.es.md)) |
| **Gráficos de mapa, modelos 3D, imágenes buscadas en internet** | No se hacen aquí. Inserta la imagen desde un archivo |
| **Hojas de gráfico** (un gráfico que ocupa toda una hoja) e imagen de fondo en la hoja | Pon el gráfico en una hoja normal |
| **Análisis rápido** en RustyCalc | **Insertar > Gráficos recomendados…**, **Formato > Formato condicional** y la suma de lo elegido en la barra de estado |
| **Elementos calculados** en tablas dinámicas | Sí hay campos calculados: **Datos > Tabla dinámica > Campo calculado…** |

Si necesitas algo de esto cada día, conserva también el otro programa: conviven sin problemas, y **Archivo > Ver con LibreOffice** enseña el documento como lo dibuja LibreOffice, solo para mirarlo, si lo tienes. Los [límites conocidos](../README.es.md#estado-y-planes) de lo que sí hay están en el README.

## Dónde está cada cosa

El nombre que conoces, la orden aquí y sus teclas: las que trae RustyOffice al empezar y las de Microsoft Office, si las eliges. En la cinta, primero va la pestaña y después el grupo; las del menú *Archivo* están en ese mismo menú.

| Buscas | En los menús | En la cinta | Teclas | Teclas de Office |
|---|---|---|---|---|
| Nuevo | **Archivo > Nuevo** | Archivo | Ctrl+Mayús+N | Ctrl+U |
| Abrir | **Archivo > Abrir** | Archivo | Ctrl+O | Ctrl+O |
| Guardar con otro nombre o formato | **Archivo > Guardar como** | Archivo | Ctrl+Mayús+S | F12 |
| Partir de una plantilla | **Archivo > Nuevo desde plantilla** | Archivo |  |  |
| Guardar como PDF | **Archivo > Exportar a PDF** | Archivo |  |  |
| Imprimir, con su vista previa | **Archivo > Imprimir** | Archivo | Ctrl+P | Ctrl+P |
| Poner contraseña al archivo (Proteger, en Información) | **Archivo > Guardar con contraseña** | Revisar > Proteger |  |  |
| Propiedades, autor | **Archivo > Propiedades** | Archivo |  |  |
| Buscar | **Editar > Buscar** | Inicio > Edición | Ctrl+F | Ctrl+B |
| Reemplazar | **Editar > Reemplazar** | Inicio > Edición | Ctrl+L | Ctrl+L |
| Ortografía | **Herramientas > Ortografía** | Revisar > Revisión | F7 | F7 |
| Opciones | **Herramientas > Preferencias** | Ayuda > Personalizar | Alt+F12 | Alt+F12 |
| «¿Qué desea hacer?», para buscar una orden | **Ayuda > Buscar una orden** | Ayuda > Ayuda | Mayús+Esc | Alt+Q |

Deshacer y rehacer son Ctrl+Z y Ctrl+Y, y con la cinta están arriba, junto a los documentos.

## RustyWriter

| Buscas | En los menús | En la cinta | Teclas | Teclas de Office |
|---|---|---|---|---|
| Pegar, conservar solo texto | **Editar > Pegar sin formato** | Inicio > Portapapeles | Ctrl+Mayús+V | Ctrl+Mayús+Alt+V |
| Cuadro Fuente | **Formato > Carácter** | Inicio > Fuente |  | Ctrl+M |
| Copiar formato (la brocha) | **Formato > Copiar formato** | Inicio > Portapapeles |  |  |
| Borrar todo el formato | **Formato > Quitar formato** | Inicio > Fuente | Ctrl+M | Ctrl+Espacio |
| Panel de estilos | **Ver > Estilos** | Inicio > Estilos | F11 | F11 |
| Interlineado y espacio entre párrafos | **Formato > Interlineado** | Inicio > Párrafo |  |  |
| Viñetas | **Formato > Listas > Lista con viñetas** | Inicio > Párrafo | Mayús+F12 | Ctrl+Mayús+L |
| Numeración | **Formato > Listas > Lista numerada** | Inicio > Párrafo | F12 |  |
| Mostrar las marcas ¶ | **Ver > Marcas de formato** | Inicio > Párrafo | Ctrl+F10 | Ctrl+Mayús+8 |
| Márgenes, tamaño y orientación | **Formato > Formato de página** | Disposición > Configurar página | Mayús+Alt+P | Mayús+Alt+P |
| Columnas | **Formato > Columnas** | Disposición > Configurar página |  |  |
| Salto de página | **Insertar > Salto de página** | Insertar > Páginas | Ctrl+Intro | Ctrl+Intro |
| Salto de sección | **Insertar > Salto de sección** | Disposición > Configurar página |  |  |
| Encabezado | **Insertar > Encabezado** | Insertar > Encabezado y pie |  |  |
| Número de página | **Insertar > Pie y número de página** | Encabezado y pie > Encabezado y pie |  |  |
| Imagen | **Insertar > Imagen** | Insertar > Ilustraciones |  |  |
| SmartArt | **Insertar > Diagrama** | Insertar > Ilustraciones |  |  |
| Tabla | **Tabla > Insertar tabla** | Insertar > Tablas |  |  |
| Nota al pie | **Insertar > Nota al pie** | Referencias > Notas al pie | Ctrl+Alt+F | Ctrl+Alt+O |
| Título de una imagen o tabla | **Insertar > Leyenda** | Referencias > Leyendas y referencias |  |  |
| Control de cambios | **Editar > Control de cambios > Registrar cambios** | Revisar > Seguimiento | Ctrl+Mayús+C | Ctrl+Mayús+E |
| Comentario nuevo | **Insertar > Comentario** | Revisar > Comentarios | Ctrl+Alt+C | Ctrl+Alt+C |
| Comparar dos versiones | **Archivo > Comparar documento** | Revisar > Comparar |  |  |
| Combinar correspondencia | **Herramientas > Combinar correspondencia** | Correspondencia > Iniciar combinación |  |  |
| Panel de navegación | **Ver > Navegador** | Vista > Mostrar | F5 |  |
| Contar palabras | **Herramientas > Contar palabras** | Revisar > Revisión | Ctrl+Mayús+G | Ctrl+Mayús+G |
| Elementos rápidos, autotexto | **Herramientas > Texto automático** | Insertar > Texto | Ctrl+F3 | Ctrl+F3 |
| Restringir edición | **Herramientas > Proteger el documento** | Revisar > Proteger |  |  |

Lo que funciona de otra forma:

- Los márgenes, el tamaño del papel y el encabezado son del **estilo de página**, como en LibreOffice. Para una parte con otros márgenes o una página apaisada, pon antes un salto de sección, como en Word. [Cómo](guide.es.md#poner-una-página-en-horizontal).
- La tabla de contenido, el índice y las citas están en **Insertar > Índices, referencias y citas…**, o en la pestaña *Referencias* de la cinta.
- Haz doble clic en el encabezado o el pie para escribir en él, como en Word.

## RustyCalc

| Buscas | En los menús | En la cinta | Teclas | Teclas de Office |
|---|---|---|---|---|
| Pegado especial | **Editar > Pegado especial** | Inicio > Portapapeles | Ctrl+Mayús+V | Ctrl+Mayús+Alt+V |
| Formato de celdas | **Formato > Formato de celdas** | Inicio > Fuente | Ctrl+1 | Ctrl+1 |
| Formato condicional | **Formato > Formato condicional** | Inicio > Estilos |  |  |
| Combinar y centrar | **Formato > Combinar celdas > Combinar o separar celdas** | Inicio > Alineación |  |  |
| Dar formato como tabla | **Insertar > Tabla** | Inicio > Estilos | Ctrl+Alt+T | Ctrl+T |
| Insertar función (fx) | **Insertar > Asistente de funciones** | Fórmulas > Biblioteca de funciones | Mayús+F3 | Mayús+F3 |
| Autosuma | **Insertar > Autosuma** | Fórmulas > Biblioteca de funciones | Alt+= | Alt+= |
| Administrador de nombres | **Insertar > Nombres > Gestionar nombres** | Fórmulas > Nombres definidos | Ctrl+F3 | Ctrl+F3 |
| Gráfico | **Insertar > Gráfico** | Insertar > Gráficos |  |  |
| Tabla dinámica | **Insertar > Tabla dinámica** | Insertar > Tablas |  |  |
| Segmentación de datos | **Insertar > Segmentación de datos** | Insertar > Filtros |  |  |
| Ordenar | **Datos > Ordenar** | Datos > Ordenar y filtrar |  |  |
| Filtro | **Datos > Filtrar** | Datos > Ordenar y filtrar | Ctrl+Mayús+L | Ctrl+Mayús+L |
| Validación de datos, lista desplegable | **Datos > Validación de datos** | Datos > Herramientas de datos |  |  |
| Quitar duplicados | **Datos > Quitar duplicados** | Datos > Herramientas de datos |  |  |
| Texto en columnas | **Datos > Texto en columnas** | Datos > Herramientas de datos |  |  |
| Relleno rápido | **Hoja > Rellenar celdas > Relleno rápido** | Inicio > Edición | Ctrl+Alt+E | Ctrl+Alt+E |
| Buscar objetivo | **Herramientas > Buscar objetivo** | Datos > Análisis |  |  |
| Inmovilizar paneles | **Ver > Inmovilizar hasta aquí** | Vista > Inmovilizar |  |  |
| Mostrar fórmulas | **Ver > Mostrar las fórmulas** | Fórmulas > Auditoría de fórmulas | Ctrl+` | Ctrl+` |
| Rastrear precedentes | **Herramientas > Rastrear fórmulas** | Fórmulas > Auditoría de fórmulas |  |  |
| Ver salto de página | **Ver > Ver los saltos de página** | Vista > Vistas del libro |  |  |
| Área de impresión | **Formato > Definir área de impresión** | Disposición de página > Configurar página |  |  |
| Proteger hoja | **Herramientas > Proteger hoja** | Revisar > Proteger |  |  |
| Actualizar todo | **Datos > Actualizar todo** | Datos > Obtener datos | Ctrl+Alt+F5 | Ctrl+Alt+F5 |

Lo que funciona de otra forma:

- Los nombres de las funciones, el separador decimal y el de los argumentos son los de tu idioma, y se cambian en **Herramientas > Preferencias…** (*Configuración regional*). El archivo es el mismo para todos.
- F4 pone los `$` mientras escribes una fórmula, como en Excel, con cualquiera de los atajos.
- Un CSV se abre con el separador y las fechas que parece tener, y una barra encima de la hoja dice cuáles y deja cambiarlos.

## RustyImpress

| Buscas | En los menús | En la cinta | Teclas | Teclas de Office |
|---|---|---|---|---|
| Nueva diapositiva | **Diapositiva > Diapositiva nueva** | Inicio > Diapositivas | Ctrl+M | Ctrl+M |
| Diseño de la diapositiva | **Diapositiva > Diseño de esta diapositiva** | Inicio > Diapositivas |  |  |
| Temas, Diseñador | **Diapositiva > Diseños de diapositiva** | Diseño > Temas |  |  |
| Formato del fondo | **Diapositiva > Fondo** | Diseño > Personalizar |  |  |
| Patrón de diapositivas | **Ver > Patrón de diapositivas** | Vista > Vistas de patrón |  |  |
| Clasificador de diapositivas | **Ver > Clasificador de diapositivas** | Vista > Vistas de presentación |  |  |
| Volver a usar diapositivas | **Diapositiva > Importar diapositivas** | Insertar > Diapositivas |  |  |
| Sección | **Diapositiva > Sección** | Inicio > Diapositivas |  |  |
| Transiciones | **Diapositiva > Transición** | Transiciones > Transición a esta diapositiva |  |  |
| Animaciones | **Diapositiva > Animación** | Animaciones > Animación |  |  |
| Vídeo o audio | **Insertar > Audio o vídeo** | Insertar > Multimedia |  |  |
| Formas | **Insertar > Forma > Más formas** | Insertar > Ilustraciones |  |  |
| Panel de selección | **Ver > Panel de objetos** | Vista > Mostrar | Alt+F10 | Alt+F10 |
| Presentar desde el principio | **Presentación > Desde el principio** | Presentación con diapositivas > Iniciar presentación | F5 | F5 |
| Presentar desde esta diapositiva | **Presentación > Desde la diapositiva actual** | Presentación con diapositivas > Iniciar presentación | Mayús+F5 | Mayús+F5 |
| Ensayar intervalos | **Presentación > Ensayar los tiempos** | Presentación con diapositivas > Configurar |  |  |
| Configurar la presentación | **Presentación > Configuración de la presentación** | Presentación con diapositivas > Configurar |  |  |

Lo que funciona de otra forma:

- Con dos pantallas, la presentación va con la consola del presentador: notas, reloj y la diapositiva siguiente. Con una sola, pulsa C durante la presentación.

## RustyDraw

| Buscas | En los menús | En la cinta | Teclas | Teclas de Office |
|---|---|---|---|---|
| Formas | **Insertar > Forma > Más formas** | Inicio > Herramientas |  |  |
| Conector | **Insertar > Conector > Conector** | Inicio > Herramientas |  |  |
| Agrupar | **Formato > Grupo > Agrupar** | Inicio > Organizar | Ctrl+Mayús+G |  |
| Alinear y distribuir | **Formato > Alinear y distribuir** | Inicio > Organizar |  |  |
| Página nueva | **Página > Página nueva** | Insertar > Páginas | Ctrl+M | Ctrl+M |
| Tamaño de la página | **Página > Página** | Insertar > Páginas |  |  |
| Capas | **Página > Capas** | Diseño > Capas |  |  |
| Rellenar un formulario PDF | **Archivo > Rellenar el formulario del PDF** | Archivo |  |  |
| Sacar páginas de un PDF | **Página > Extraer páginas** | Insertar > Páginas |  |  |
| Tapar datos para siempre | **Herramientas > Censurar > Marcar zonas arrastrando** | Revisar > Proteger |  |  |

RustyDraw guarda los dibujos como `.odg`, el formato de LibreOffice Draw. No abre archivos de Visio (`.vsdx`): expórtalos allí como SVG o PDF.
