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
  <a href="https://github.com/mixtoko/rustyoffice/releases"><img src="docs/images/release.svg" alt="Última versión, preliminares incluidas"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="Licencia: MPL-2.0"></a>
  <a href="https://ko-fi.com/mixtoko"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white" alt="Apoyar en Ko-fi"></a>
</p>

<p align="center">
  <a href="#descargar">Descargar</a> · <a href="#qué-hace">Qué hace</a> · <a href="#idiomas">Idiomas</a> · <a href="#por-qué-rustyoffice">Medidas</a> · <a href="docs/guide.es.md">Guía</a> · <a href="#compilar">Compilar</a> · <a href="README.md">Read in English</a>
</p>

![RustyWriter, RustyCalc, RustyImpress y RustyDraw](docs/images/hero.png)

> **Estado: beta.** La v0.14.6-beta es la última versión. RustyOffice sirve para los documentos de cada día, y ya tiene lo previsto para la 1.0.0: desde aquí se trabaja en los fallos. Guarda copia de lo importante y, por favor, [avisa de lo que falle](https://github.com/mixtoko/rustyoffice/issues).

Las capturas están en inglés; la interfaz sale en español si el sistema está en español.

## En un minuto
- **Qué es:** textos, hojas de cálculo, presentaciones y dibujos en un solo programa pequeño que se abre al momento. Es software libre, para Windows, macOS y Linux, sin cuenta y sin mandar tus documentos a ningún sitio.
- **Para quién es:** para quien abre, escribe e imprime cartas, informes, cuentas y diapositivas, también las que llegan en `.docx`, `.xlsx`, `.pptx` u OpenDocument, y lo quiere rápido o tiene un ordenador viejo.
- **Para quién no es todavía:** para quien depende de macros, de bases de datos o de escribir varios a la vez en la nube, ni para quien no pueda guardar copia de lo importante: es una beta. [Lo que no funciona](#estado-y-planes).
- **Para empezar:** baja [el paquete de tu sistema](#descargar), pulsa F1 para ver la [guía](docs/guide.es.md) y, si vienes de otra suite, mira [dónde está cada cosa](docs/coming-from-office.es.md).

## La suite
| Programa | Para | Abre y guarda | También abre |
|---|---|---|---|
| **RustyWriter** | textos | `.docx`, `.docm`, `.dotx`, `.dotm`, `.odt`, `.ott`, `.rtf`, `.txt`, `.md`, `.html` | `.doc`, `.dot`, `.fodt`, `.odm` |
| **RustyCalc** | hojas de cálculo | `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.ods`, `.ots`, `.csv`, `.tsv`, `.tab` | `.xls`, `.xlt`, `.xlsb`, `.fods` |
| **RustyImpress** | presentaciones | `.pptx`, `.pptm`, `.ppsx`, `.ppsm`, `.potx`, `.potm`, `.odp`, `.otp` | `.ppt`, `.pps`, `.pot`, `.fodp` |
| **RustyDraw** | dibujos y diagramas | `.odg`, `.otg` | `.fodg`, `.pdf` |
| **RustyOffice** | lanzador | documento nuevo, abrir y recientes | |

Lo que solo se abre también se puede editar: al guardarlo se ofrece el formato moderno en vez de sobrescribirlo. Antes de escribir encima de un `.rtf`, RustyWriter dice lo que se perdería. OpenDocument y los formatos antiguos de Office pasan por una traducción en memoria; un archivo que no se pueda traducir se puede ver con LibreOffice, si está instalado. Las formas, los gráficos y las tablas dinámicas pasan de una familia a otra, y los `.xls` antiguos traen sus imágenes, formas, gráficos, formato condicional y validación.

<p align="center"><img src="docs/images/launcher.png" width="640" alt="El lanzador de RustyOffice con los archivos recientes"></p>

## Por qué RustyOffice
- **Rápida.** Un documento sale en pantalla en decenas de milisegundos, y una hoja de 100.000 filas en unos 0,2 segundos. Solo se dibuja lo que se ve, y no se hace nada mientras no haces nada.
- **Ligera.** Un solo programa de 51 MB para toda la suite, una descarga de 25 MB y unas decenas de megas de memoria con un documento abierto.
- **Guardar sin perder nada.** Los cambios se aplican sobre el archivo original: lo que RustyOffice no entiende se copia byte a byte, el archivo nuevo se vuelve a leer para comprobarlo antes de sustituir al anterior, y el cambio es atómico. Si otro programa lo modificó mientras tanto, pregunta antes.
- **Tus archivos, tal cual.** Los formatos de Word, Excel y PowerPoint son los propios, no una importación.

### RustyOffice y LibreOffice en la misma máquina

![Tiempo hasta ver el documento y memoria, RustyOffice frente a LibreOffice](docs/images/performance.png)

| Archivo | | Ventana en pantalla | Documento listo | Memoria (PSS) | CPU en reposo |
|---|---|---:|---:|---:|---:|
| Informe, 2 páginas (docx) | **RustyOffice** | **0,02 s** | **0,04 s** | **25 MB** | 0 |
| | LibreOffice | 1,29 s | 1,55 s | 301 MB | 0 |
| 300 páginas (docx) | **RustyOffice** | **0,02 s** | **0,12 s** | **43 MB** | 0 |
| | LibreOffice | 1,33 s | 4,14 s | 312 MB | 0 |
| 100.000 filas (xlsx) | **RustyOffice** | **0,02 s** | **0,22 s** | **52 MB** | 0 |
| | LibreOffice | 3,00 s | 3,21 s | 335 MB | 0 |
| Presentación, 4 diapositivas (pptx) | **RustyOffice** | **0,02 s** | **0,04 s** | **25 MB** | 0 |
| | LibreOffice | 1,17 s | 1,43 s | 232 MB | 0 |
| 50 diapositivas con fotos (pptx) | **RustyOffice** | **0,02 s** | **0,12 s** | **51 MB** | 0 |
| | LibreOffice | 1,33 s | 1,65 s | 276 MB | 0 |

| Tamaño | RustyOffice 0.14.6-beta | LibreOffice 26.8.3 (paquete de Arch) |
|---|---:|---:|
| Descarga | 24,3 MiB (`.tar.gz`) | 148,6 MiB |
| Instalado | 48,9 MiB | 424,5 MiB, más las bibliotecas del sistema que necesita |

<details>
<summary>Cómo se ha medido</summary>

El 29 de diciembre de 2026, en una máquina virtual de GitHub Actions con 4 hilos de un AMD EPYC 7763 y 16 GB de RAM, en un contenedor de Arch Linux; LibreOffice 26.8.3 del paquete de Arch y la RustyOffice 0.14.1-beta publicada. Se midió en otras dos máquinas, con otros procesadores: en las tres, cada archivo estuvo listo entre 11 y 48 veces antes en RustyOffice, y la memoria fue la misma con 3 MB de margen. Antes de medir se saca el binario de RustyOffice de la caché de páginas, para que se lea como uno instalado.

[`tools/compare_libreoffice.py`](tools/compare_libreoffice.py) lanza los dos programas igual: cada archivo se abre en un compositor Weston invisible (headless, 1600×1000) con una sesión de D-Bus propia y carpetas XDG vacías; LibreOffice, con un perfil nuevo de usar y tirar (`-env:UserInstallation`) y su ventana GTK 3. Una pasada de calentamiento y después la mediana de 5. *Ventana en pantalla* es el primer fotograma de la ventana cuyo título lleva el nombre del archivo, según el registro del protocolo de Weston. Los dos programas enseñan esa ventana antes de tener el documento listo, así que *Documento listo* llega hasta que el proceso deja de usar la CPU (como mucho un tic de 10 ms en 300 ms); en RustyOffice es lo último entre eso y su propia marca de «documento dibujado». *Memoria* es el tamaño proporcional (PSS) de `soffice.bin` o de `rustyoffice` 3 s después; *CPU en reposo*, la CPU que gasta en los 2 s siguientes, en tics de 10 ms. Los dos archivos grandes son los que genera `tools/bench.sh`; los otros salen de `tools/samples.py`.
</details>

## Qué hace

La versión corta. [Aquí está la lista completa](docs/features.es.md).

### RustyWriter
![RustyWriter con un informe: control de cambios, un comentario en el margen, una forma flotante y una imagen](docs/images/writer.png)

Páginas con encabezados, pies, notas al pie, tablas, imágenes, formas y columnas; estilos, control de cambios y comentarios en el margen, ecuaciones, combinar correspondencia y un navegador.

- Estilos, listas de varios niveles y títulos numerados, reglas, formato de página por sección, columnas y letra capital.
- Tablas con fórmulas, orden y autoformato; imágenes, formas, gráficos y ecuaciones con el texto alrededor.
- Control de cambios con una lista para revisarlos, comentarios, comparar y combinar versiones.
- Índice general y alfabético, leyendas, referencias cruzadas, notas al pie, citas y bibliografía.
- Portadas, estilos de tabla, cuadros de texto enlazados, documentos maestros, combinar correspondencia (también en borradores de correo), sobres y etiquetas.

[Todo lo que hace RustyWriter](docs/features.es.md#rustywriter)

![El editor de ecuaciones, con la sintaxis de LibreOffice Math y vista previa](docs/images/writer-equation.png)

### RustyCalc
![RustyCalc con un libro de ventas: barras de datos, iconos, escala de colores, autofiltros y dos gráficos](docs/images/calc.png)

523 funciones con recálculo, formato de celdas, formato condicional, gráficos, tablas dinámicas, filtros, ordenar e inmovilizar paneles.

- Matrices dinámicas, `LAMBDA`, tablas con referencias estructuradas, segmentaciones, escalas de tiempo y gráficos dinámicos.
- Controles de formulario sobre las celdas, y vínculos a otros libros que solo se actualizan cuando lo pides.
- Formato condicional, minigráficos, validación de datos, 19 tipos de gráfico (algunos también en 3D), filtros y orden por varias columnas.
- Relleno rápido, hojas de previsión, buscar objetivo, solver, escenarios, subtotales, consolidar y estadística.
- Control de cambios con quién, cuándo y qué había antes, para aceptarlos o rechazarlos; en ODS van a LibreOffice y vuelven.
- Nombres de función, separadores, fechas y moneda como se escriben en cada una de 17 configuraciones regionales; el archivo no cambia.

[Todo lo que hace RustyCalc](docs/features.es.md#rustycalc)

| Formato condicional | Tablas dinámicas |
|---|---|
| ![El diálogo de formato condicional con una barra de datos, iconos y una escala de colores](docs/images/calc-conditional.png) | ![El diálogo de tabla dinámica: Producto en filas, Región en columnas, suma de Ingresos](docs/images/calc-pivot.png) |

### RustyImpress
![RustyImpress editando una presentación, con el panel de diapositivas y las notas](docs/images/impress.png)

Diapositivas con formas, tablas, gráficos, SmartArt, degradados e imágenes; transiciones y animaciones, clasificador de diapositivas y consola del presentador.

- Patrones y diseños, ocho diseños de serie, diapositivas importadas de otras presentaciones, álbumes de fotos.
- Unas 120 formas, curvas con edición de puntos, grupos que se editan por dentro, guías, alinear y distribuir.
- 21 transiciones, efectos de entrada, salida y énfasis, trayectorias, desencadenantes, sonido y vídeos que se ven dentro de su diapositiva.
- Consola del presentador con notas, cronómetro y miniaturas; puntero láser, lápiz y rotulador durante el pase.

[Todo lo que hace RustyImpress](docs/features.es.md#rustyimpress)

![La consola del presentador: diapositiva actual y siguiente, notas, cronómetro y miniaturas](docs/images/impress-presenter.png)

### RustyDraw
![RustyDraw con un diagrama de flujo: formas de proceso, decisión y datos unidas con conectores](docs/images/draw.png)

Diagramas y dibujos sobre el motor de RustyImpress, con conectores que siguen pegados a sus formas.

- Conectores, líneas de cota, curvas, capas, puntos de adhesión y reglas.
- **Abre archivos PDF para editarlos**: el texto en cuadros editables, los trazados como formas y las imágenes como imágenes. Los PDF se pueden unir.
- **Rellena formularios PDF** y **censura** dibujos y PDF: lo que había bajo las zonas marcadas no está en el archivo nuevo.
- Exporta a PDF, PNG, JPG y SVG.

[Todo lo que hace RustyDraw](docs/features.es.md#rustydraw)

### En todos los programas
- **Ortografía, guiones y sinónimos** con los diccionarios del sistema o los de LibreOffice, y autocorrección.
- **Exportar a PDF** con marcadores, enlaces, PDF/A, PDF/UA para lectores de pantalla, formularios y contraseñas.
- **Archivos con contraseña** y **firmas digitales**, en formatos de Office y OpenDocument.
- **Imprimir** con vista previa, folletos y varias páginas por hoja.
- **Diagramas** a partir de una lista de textos y **ecuaciones**, en las cuatro aplicaciones.
- Una **barra de menús** en el orden de LibreOffice, varias ventanas y atajos que se pueden cambiar.
- **Copias de recuperación**, guardado automático, plantillas, y buscar y reemplazar con formatos y expresiones regulares.
- **Texto de derecha a izquierda**, Fontwork, SVG, exportar a EPUB y RTF, códigos QR.
- **Agentes de IA**, si quieres: un servidor MCP incluido deja que el que ya uses lea y cambie los documentos de las carpetas que elijas. [Cómo conectarlo](docs/mcp.es.md).
- **Lectores de pantalla**, manejo con el teclado y temas de alto contraste.
- **[Interfaz en doce idiomas](#idiomas)**: español, inglés, francés, alemán, italiano, portugués (Portugal y Brasil), neerlandés, polaco, catalán, gallego y euskera.

[Todo lo que comparten los programas](docs/features.es.md#en-todos-los-programas)

**¿Cómo se hace…?** Pulsa F1 en cualquier programa o [lee aquí la guía](docs/guide.es.md).

**Si vienes de Microsoft Office o de LibreOffice.** Las órdenes están en menús y barras, o en una cinta con pestañas y la distribución que conoce quien viene de Microsoft Office: *Ver > Interfaz*. Los atajos de teclado de Microsoft Office se eligen en *Herramientas > Preferencias*. Y *Ayuda > Buscar una orden* (Mayús+Esc) entiende los nombres que usan esos programas: escribe «Inmovilizar paneles» o «Combinar y centrar» y te lleva allí, en cualquiera de los doce idiomas. **[Dónde está cada cosa y qué no hay](docs/coming-from-office.es.md)**.

![RustyWriter con la cinta en vez de los menús](docs/images/writer-ribbon.png)

| Tema oscuro | |
|---|---|
| ![RustyWriter con el tema oscuro](docs/images/writer-dark.png) | ![RustyCalc con el tema oscuro](docs/images/calc-dark.png) |
| ![RustyImpress con el tema oscuro](docs/images/impress-dark.png) | ![RustyDraw con el tema oscuro](docs/images/draw-dark.png) |

## Idiomas
La interfaz está en **doce idiomas**. RustyOffice arranca en el del sistema; se cambia en *Herramientas > Preferencias*, y el texto de tus documentos nunca se traduce.

| Idioma | Interfaz | Nombres y ayuda de las funciones de RustyCalc | Diccionarios | Formatos de fechas, números y moneda |
|---|:---:|:---:|---|---|
| **Español** | ✓ | ✓ | ortografía, división de palabras y sinónimos | España, México |
| **Inglés** | ✓ | ✓ | ortografía, división de palabras y sinónimos | Estados Unidos, Reino Unido, Australia, Canadá, India |
| **Francés** | ✓ | ✓ | ortografía, división de palabras y sinónimos | Francia |
| **Alemán** | ✓ | ✓ | ortografía, división de palabras y sinónimos | Alemania |
| **Italiano** | ✓ | ✓ | ortografía, división de palabras y sinónimos | Italia |
| **Portugués** | ✓ (Portugal y Brasil) | ✓ | ortografía, división de palabras y sinónimos | Portugal, Brasil |
| **Neerlandés** | ✓ | ✓ | ortografía y división de palabras | Países Bajos |
| **Polaco** | ✓ | ✓ | ortografía, división de palabras y sinónimos | Polonia |
| **Catalán y valenciano** | ✓ | ✓ | ortografía, división de palabras y sinónimos | España |
| **Gallego** | ✓ | ✓ | ortografía, división de palabras y sinónimos | España |
| **Euskera** | ✓ | nombres en inglés, ayuda en euskera | el del sistema, si lo hay | España |

También se pueden descargar, desde *Herramientas > Idioma > Idiomas y diccionarios*, los diccionarios de aragonés, checo, croata, danés, eslovaco, esloveno, griego, húngaro, noruego, occitano, rumano, ruso, sueco y ucraniano. El árabe, el hebreo, el persa y el urdu se escriben de derecha a izquierda en todas las aplicaciones.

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
- **Portátil:** descomprime `rustyoffice-VERSIÓN-windows-x64.zip` donde quieras y ejecuta `rustyoffice.exe`. `rustyoffice.exe --component rustywriter` (o `rustycalc`, `rustyimpress`, `rustydraw`) abre directamente un programa.

#### macOS (11 Big Sur o posterior, Apple silicon e Intel)
Abre `rustyoffice-VERSIÓN-macos-universal.dmg` y arrastra **RustyOffice** a *Aplicaciones*. Una sola app lleva toda la suite: abre el lanzador, y los documentos se abren en ventanas de RustyWriter, RustyCalc, RustyImpress o RustyDraw.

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
RustyOffice es una beta: sirve para los documentos de cada día, pero aún tiene asperezas. Lo que no hace, empezando por lo que afecta a más gente:

**Antes de fiarte**
- No se ha probado con el propio Microsoft Office: lo que escribe se comprueba con LibreOffice. Guarda copia de lo importante.
- OpenDocument es más reciente que los formatos de Office y está menos probado: guarda una copia de los `.odt`, `.ods` y `.odp` importantes.
- Las versiones de Windows y macOS son nuevas y están menos probadas que la de Linux, y no van firmadas por un editor que el sistema conozca, así que avisa al instalarlas.

**Lo que no hay**
- Las macros nunca se ejecutan. Se conservan al guardar en la misma familia de formatos, salvo las de `.xlsb` y los formatos binarios antiguos.
- No hay bases de datos, ni conexiones a ellas, ni se puede escribir varios a la vez.
- En RustyCalc no hay hojas de gráfico, ni imagen de fondo en la hoja, ni elementos calculados en las tablas dinámicas (campos calculados, sí). No se hacen gráficos de mapa ni modelos 3D. Los comentarios que se dejan a la vista sobre las celdas no se imprimen ahí: pueden salir al final.
- [Qué hacer en cada caso](docs/coming-from-office.es.md#lo-que-no-hay).

**PDF y libros electrónicos**
- Al abrir un PDF, el texto se dibuja con las fuentes que lleva dentro, que casi siempre traen solo las letras usadas en el documento: las demás letras que se escriban salen con la fuente instalada de ese nombre o una parecida. Las fuentes Type 3 que dicen qué letras dibujan y las de escrituras de derecha a izquierda e índicas se sustituyen por instaladas. Los degradados de malla o de función y las tramas repetidas cientos de veces pasan a colores lisos, y no se aplican las máscaras de transparencia de grupos enteros.
- Los PDF etiquetados solo se declaran PDF/UA si todas las imágenes tienen texto alternativo, y no se han pasado por un validador de PDF/UA; las diapositivas se etiquetan como párrafos en el orden en que se dibujan. En los formularios PDF, una fecha con el mes en letras, en un idioma que no sea el inglés, es un campo de texto corriente.
- Los libros EPUB no llevan gráficos, solo su texto alternativo.

**Firmas digitales**
- No se comprueba la revocación (ni OCSP ni CRL: nada sale a la red), las firmas no llevan sello de tiempo (XAdES-T, PAdES-T) y las firmas de macros no se leen.
- En Windows los certificados salen como no comprobados, porque no se leen las raíces del sistema.
- Las firmas con SHA-1 o claves RSA de menos de 2048 bits salen como válidas con un algoritmo débil, y los certificados que no son para firmar documentos (como los de servidores web) como no válidos.

## Contribuir
Las contribuciones son bienvenidas en español o en inglés: mira [CONTRIBUTING.md](CONTRIBUTING.md). El desarrollo sigue git flow: **las pull requests van a `develop`**. El código y los comentarios están en inglés; los textos de la interfaz se escriben en español y se traducen en `crates/app/i18n/<idioma>.tsv` (`tools/i18n_extract.py` dice qué le falta a cada idioma).

- `cargo test --workspace`
- `rustyoffice --screenshot ARCHIVO salida.png` dibuja la ventana en una imagen sin abrirla y puede simular clics y teclas (`--script`); `rustyoffice --pdf ARCHIVO salida.pdf` exporta sin ventana, y `rustyoffice --convert ARCHIVO salida.odt` guarda en otro formato.
- `cargo test -p odf -- --ignored libreoffice` comprueba que LibreOffice abre los ODS que escribe RustyCalc (sin ventana y con un perfil de usar y tirar); `ODF_COMPARAR=a.ods:b.ods cargo test -p odf -- --ignored comparar_con_libreoffice --nocapture` compara la traducción de ODS reales con la de LibreOffice.
- `tools/measure.sh` mide arranque, memoria y CPU en reposo en un compositor invisible. El rendimiento es una función más: cada cambio se mide antes y después.
- **Antes de cada fusión**, `tools/bench.sh --compare`: compila, crea en `target/bench` archivos de prueba pequeños y grandes (Excel y CSV de 100.000 filas, Word de 300 páginas, PowerPoint de 50 diapositivas con fotos) y mide lectura, primer dibujo, latencia de pulsaciones en RustyWriter y RustyCalc (primer clic, letras e Intro por separado), PDF, memoria, CPU en reposo y tamaño del binario. Lo que empeore más de un 10 % respecto a `tools/baseline.txt` sale en rojo y el script termina con 1. Con la máquina cargada, mejor `--against BINARIO_ANTERIOR`, que mide los dos por turnos. `--save` rehace la línea base; `--quick` mide solo lo pequeño y sin ventana.
- `tools/startup_order.py` pone al principio del binario el código que se ejecuta al abrir un componente (`crates/rustyoffice/startup.ld`, que usan las compilaciones release en Linux y los BSD), así cada ventana tiene unos 4 MB menos de él en memoria. Hay que volver a pasarlo tras cambios grandes en el arranque; si la lista se queda vieja, solo ayuda menos. El banco de pruebas saca los binarios de la caché de páginas antes de medir, porque el PSS depende de cómo llegaron allí.
- `tools/fidelity.py` compara páginas, texto y aspecto con LibreOffice, al abrir los archivos y después de guardarlos, y pone primero los peores; `tools/fidelity_samples` escribe documentos de todo tipo para probarlo.
- `tools/compare_libreoffice.py` hace la comparación de arriba; `tools/screenshots.sh` hace las capturas de `docs/images` con los documentos de ejemplo que escribe `tools/samples.py`.

## Arquitectura
Un espacio de trabajo de Cargo con crates pequeños: `ooxml` (ZIP, XML, temas, formatos) → `spreadsheet` (hojas de cálculo), `document` (textos) y `presentation` (diapositivas) → `layout` (páginas) → `render` (dibujo por CPU, sin GPU) y `pdf` → `app` (ventanas, entrada y los cuatro programas). `odf` y `binary` traducen en memoria OpenDocument, los formatos antiguos y RTF a OOXML; `equations` compone las ecuaciones y `spellcheck` revisa la ortografía.

## Apoyar el proyecto
Si RustyOffice te ahorra tiempo, puedes apoyarlo en Ko-fi.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/mixtoko)

## Licencia
[Mozilla Public License 2.0](LICENSE), la misma licencia que LibreOffice. Las fuentes Carlito y Caladea incluidas conservan sus propias licencias (en `crates/render/fonts`), igual que las bibliotecas que lleva el programa ([lista y textos](THIRD-PARTY-LICENSES.txt)).
