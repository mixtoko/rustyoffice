# Oficina, fase 1: visor de Excel y Word

Nombre provisional: `oficina`. Estado: aprobado por el usuario el 17-12-2026.
Marcas: **[U]** lo dijo o eligió el usuario. **[P]** decisión propuesta por Claude, corregible.

## Intención
[U] Suite ofimática propia en Rust, rápida y con pocos recursos, para uso básico y para poder ver siempre los Word y Excel que se tengan.

## Fases (cada una con su propio diseño) [U]
1. **Visor de Excel y Word (este documento)**
2. Edición básica de Excel
3. Edición básica de Word
4. PowerPoint, primero solo para ver

## Objetivos de la fase 1
- Abrir `.xlsx` y `.docx` en una sola aplicación con pestañas.
- Todo archivo acaba en algo visible: vista propia, vista con avisos, o "Ver con LibreOffice".
- Rendimiento [P], medido en el PC del usuario con compilación release:

| Medida | LibreOffice 26.8 (medido, sin ventana) | Objetivo, con ventana |
|---|---|---|
| Archivo pequeño, caché de disco caliente | 0,57 s (convertir y salir) | menos de 0,2 s hasta ver contenido |
| Memoria (PSS) con archivo pequeño | 380 MB | menos de 80 MB |
| xlsx de 100.000 filas x 10 columnas | 1,47 s (convertir a csv) | menos de 1 s hasta ver las primeras filas |
| Memoria con ese xlsx | 413 MB | menos de 200 MB |
| CPU en reposo | no medido | 0 %, solo redibuja si algo cambia |

Las cifras de LibreOffice son de conversión sin interfaz: orientan, no son una comparación idéntica.

## Fuera de la fase 1
Editar y guardar, PowerPoint, imprimir, macros, colaboración, Windows y macOS, archivos con contraseña. `.doc`, `.xls`, `.odt`, `.ods` y `.pptx` no tienen vista propia: van por LibreOffice. `.csv` sí se abre como hoja (detecta separador y UTF-8 o Windows-1252) porque el usuario tiene cientos y reutiliza la misma vista [P].

## Lo que sería un fracaso
- Modificar un archivo original: en esta fase se abren solo en lectura.
- Ocultar contenido sin avisar.
- Cerrarse o colgarse con un archivo dañado.
- Necesitar LibreOffice para los archivos corrientes.

## Enfoques considerados
- **A, elegido [U]: motor e interfaz nativos en Rust.** Lo más ligero; la fidelidad en Word crece poco a poco.
- B: ventana Rust con el motor de LibreOffice. Fiel desde el inicio, pero hereda su peso.
- C: interfaz web con Tauri. Más fácil para texto, pero carga un navegador y pagina mal.

## Comportamiento

```
+----------------------------------------------------------+
| [Abrir]  gastos.xlsx x | informe.docx x                  |
+----------------------------------------------------------+
| 100% - +   Buscar [        ]      [Ver con LibreOffice]  |
+----------------------------------------------------------+
| B3 | =SUMA(B1:B2)                                        |
|      A          B          C                             |
| 1  Luz        42,10                                      |
| 2  Agua       18,00                                      |
| 3  Total      60,10                                      |
+----------------------------------------------------------+
| Enero | Febrero | Marzo       Aviso: 1 gráfico no visible|
+----------------------------------------------------------+
```

**Común:** abrir por diálogo, argumento de línea de comandos, arrastrar o doble clic; pestañas; zoom; buscar (Ctrl+F); seleccionar y copiar texto; ratón y teclado; tema claro y oscuro de la interfaz, con el documento siempre sobre blanco. Interfaz en español. Abrir otro archivo con la aplicación en marcha añade una pestaña a la ventana existente. Se registra como opción en "Abrir con", sin cambiar el programa predeterminado.

**Excel, imprescindible:** varias hojas, valores guardados de las fórmulas (no se recalcula) y texto de la fórmula en la barra, formatos de número y fecha habituales, fuentes, colores, bordes, alineación, ajuste de línea, celdas combinadas, anchos y altos, filas y columnas ocultas, paneles inmovilizados, formato condicional habitual (comparaciones, texto, duplicados, escalas de color y barras), imágenes. Gráficos de barras, líneas, circular y áreas, a partir de los datos guardados en el archivo. Las funciones se muestran con su nombre español. Una fórmula sin valor guardado muestra la fórmula y un aviso.

**Word, imprescindible:** páginas con tamaño, márgenes y saltos; estilos y herencia; texto con formato; listas numeradas y con viñetas; tablas con combinadas y bordes; imágenes en línea y flotantes; cabeceras, pies y número de página; enlaces; notas al pie; cuadros de texto simples. Los campos muestran su último resultado guardado, salvo el número de página, que se calcula. El control de cambios se muestra como si estuviera aceptado, con aviso.

**Lo no soportado:** se dibuja un recuadro con su nombre en el sitio que ocuparía cuando se conoce, y se suma a los avisos de la barra inferior.

**Ver con LibreOffice:** convierte una copia temporal a PDF en segundo plano, con perfil propio, macros desactivadas y tiempo máximo de 60 s, y abre el PDF con el visor predeterminado. Se puede cancelar. Si LibreOffice no está instalado, se dice. Los formatos sin vista propia muestran una pestaña con ese mismo botón.

**Errores:** archivo dañado, con contraseña o inaccesible: mensaje claro en su pestaña, sin afectar a las demás.

## Fidelidad
- Excel: mismos valores mostrados que LibreOffice en las celdas, salvo diferencias documentadas.
- Word: no se pierde texto y se respeta el orden. Aspecto muy parecido; no se promete coincidencia píxel a píxel ni los mismos cortes de página.
- Se incluyen Carlito (equivalente métrico de Calibri) y Caladea (Cambria); para el resto, Liberation del sistema o la fuente más cercana. Respetar sus licencias. Se avisa de las fuentes sustituidas.

## Arquitectura [P]
Espacio de trabajo Cargo con piezas independientes:
- `ooxml`: ZIP, relaciones, temas y XML en flujo. Conserva la identidad de las partes originales para que la fase 2 pueda guardar sin perder lo que no entiende.
- `hoja`: modelo compacto de Excel, formatos de número y formato condicional.
- `documento`: modelo de Word, herencia de estilos y numeración.
- `maquetacion`: fuentes, texto y paginación.
- `dibujo`: lista de órdenes de dibujo y gráficos, sin depender de la ventana.
- `app`: ventana, pestañas, entrada y avisos.

Solo se dibuja lo visible. La lectura va en otro hilo y enseña contenido en cuanto lo hay. Los cuatro motores se prueban sin ventana.

Seguridad: los archivos son datos no fiables. Límites de tamaño descomprimido, profundidad y número de elementos; sin acceso a red ni carga de recursos externos; los enlaces solo se abren al pulsarlos, y únicamente http, https y mailto.

## Precisiones tras la revisión [P]
- **Objetivos de rendimiento:** condicionan la elección de bibliotecas. La fase no se da por terminada si falla alguno, salvo que el usuario acepte el dato real.
- **Dibujo:** `dibujo` y `maquetacion` no dependen de la biblioteca de ventana, para poder cambiarla sin rehacer los motores.
- **Regional:** es-ES por defecto, salvo que el formato de la celda fije otro idioma. Cubre los formatos integrados de Excel y los personalizados con secciones, colores, miles, porcentaje, moneda, contabilidad, fecha, hora, fracción y científico, con sistemas de fecha 1900 y 1904. Un código no reconocido muestra el valor en formato General y avisa.
- **Word:** hojas separadas sobre fondo gris con desplazamiento continuo; cabecera, pie y número en cada página.
- **Gráficos:** reconocibles y con datos correctos: agrupados y apilados, título, leyenda, ejes con formato y colores del tema. Sin líneas de tendencia, 3D ni eje secundario: si aparecen, se avisa.
- **Instalación:** en la carpeta del usuario (`~/.local`), sin root: binario, fuentes con sus licencias, icono y archivo `.desktop`. Ventana única mediante un socket en `XDG_RUNTIME_DIR`.
- **LibreOffice:** se usa el `soffice` del `PATH`. Los temporales van en una carpeta privada de `~/.cache/oficina`, que se limpia al arrancar si tienen más de un día. Las macros se desactivan en la configuración del perfil propio y se comprueba con una prueba.
- **Archivos reales:** quien construya puede analizarlos en local y en lectura. Censo hecho el 17-12-2026. Word (13): listas 9, cabeceras 8, tablas 7, imágenes 7, flotantes 2, cuadros de texto 2, notas al pie 1, campos 1. Excel (9): fórmulas, combinadas, condicional y validación 6 cada uno, gráficos 3. Sin macros, SmartArt, dinámicas, ecuaciones ni control de cambios.

## A cargo de quien lo construya
- Biblioteca de ventana: primera tarea, comparar en Hyprland una ventana mínima dibujada por CPU (winit y softbuffer) con una biblioteca completa (egui o Slint), midiendo arranque, memoria y texto, y elegir con los datos. Debe funcionar en Wayland con escalado.
- Biblioteca de texto, y usar o no `calamine` (no da toda la información de estilo).
- Detalles visuales de la interfaz y atajos.

## Pruebas
- Archivos pequeños creados a propósito, uno por función, dentro del repositorio.
- Comparación automática de valores y texto con LibreOffice.
- Los archivos reales del usuario se usan solo en local: nunca se copian al repositorio ni se citan sus nombres o contenido.
- Archivos dañados y fuzzing de los lectores.
- Medidas de rendimiento repetibles contra la tabla de objetivos.

## Terminado cuando
Los 13 docx y 9 xlsx encontrados en el PC abren sin cierres ni pérdida de texto no avisada, los objetivos se cumplen (o el usuario acepta el dato real), y el usuario ha revisado varios de sus archivos y los da por legibles.
