# Oficina

Visor rápido de Word y Excel para Linux, escrito en Rust. Primera fase de una suite propia: de momento **solo lee**, nunca modifica los archivos.

## Uso
`./instalar.sh` instala en `~/.local` sin root (`--quitar` lo desinstala). No cambia los programas predeterminados: aparece en "Abrir con".

| Atajo | Acción |
|---|---|
| Ctrl+O, arrastrar o `oficina archivo...` | Abrir (siempre en la misma ventana) |
| Ctrl+F, Intro, Mayús+Intro, Esc | Buscar, siguiente, anterior, cerrar |
| Ctrl+C, Ctrl+A | Copiar, seleccionar todo |
| Ctrl+rueda, Ctrl + / - / 0 | Zoom |
| F5 | Volver a leer el archivo (también se relee solo si ha cambiado al volver a la ventana) |
| Ctrl+Tab, Ctrl+W, Ctrl+Q | Cambiar pestaña, cerrarla, salir |
| Ctrl+AvPág / RePág, Ctrl+flechas | Cambiar de hoja, saltar por los datos (Excel) |

"Ver con LibreOffice" convierte una copia a PDF, con las macros desactivadas, y la abre en el visor de PDF. Es la salida para lo que no se vea bien y para `.doc`, `.xls`, `.odt`, `.ods` y `.pptx`, que aún no tienen vista propia.

## Qué no hace
Lo que falta se avisa abajo a la derecha, en "Avisos".
- No edita, no imprime y no abre archivos con contraseña.
- **Fuentes:** incluye equivalentes de Calibri y Cambria. Las demás que falten se sustituyen, y entonces los cortes de línea y de página no coinciden con Word.
- **Excel:** enseña los resultados guardados, no recalcula. Si una fórmula no trae resultado, calcula las funciones habituales; ante la duda (matriciales, otras hojas, columnas enteras) enseña la fórmula. Sin minigráficos, flechas, controles, iconos condicionales, comentarios, tablas dinámicas interactivas ni gráficos 3D, combinados con eje secundario o de tendencia.
- **Word:** sin ecuaciones con formato, SmartArt, comentarios, WordArt ni formas antiguas sin texto. El control de cambios se ve como aceptado. Las imágenes EMF y WMF salen como un recuadro.
- **Escritorio:** pensado para Wayland. En X11 copiar necesita `xclip`, y no se puede pegar en el buscador.

## Piezas
`ooxml` (ZIP, XML, temas, formatos) → `hoja` (Excel) y `documento` (Word) → `maquetacion` (páginas) → `dibujo` (CPU) → `app` (ventana).

## Comprobaciones
- `cargo test`
- `oficina --captura archivo salida.png` dibuja sin ventana.
- `herramientas/medir.sh` mide arranque, memoria y CPU en un compositor invisible (necesita weston).
- `herramientas/comparar_hojas.py` y `comparar_word.py` comparan con LibreOffice y solo enseñan recuentos.
- `herramientas/estropear.py` abre miles de archivos corruptos.
