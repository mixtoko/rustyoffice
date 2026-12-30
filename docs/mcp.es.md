# Conectar un agente de IA

RustyOffice lleva dentro un servidor del [Model Context Protocol](https://modelcontextprotocol.io) (MCP). Con él, un programa con un agente de IA puede buscar, leer y ver tus documentos y, si le dejas, crear otros y cambiarlos, con los mismos editores que las ventanas. *[In English](mcp.md)*

RustyOffice no tiene IA, y el servidor no usa la red: habla con el programa que lo arranca, y solo mientras ese programa quiere. Si no conectas nada, no hay nada en marcha.

[Conectar](#conectar) · [Qué puede hacer](#qué-puede-hacer) · [Seguridad](#seguridad) · [Qué no hace](#qué-no-hace) · [Según el sistema](#según-el-sistema) · [Límites](#límites)

## Conectar

1. En cualquiera de los programas, **Ayuda > Conectar un agente de IA…** Con la cinta está en la pestaña Ayuda, en *Más*.
2. Añade las carpetas con los documentos que puede usar. Elígelas pequeñas: llega a todo lo que haya dentro.
3. Deja puesto *Solo lectura* si no tiene que crear ni cambiar documentos.
4. Copia el bloque y pégalo en la configuración de tu agente, o copia la orden si es lo que pide. En Windows no hay orden para las carpetas con signos que sus terminales entenderían de otra manera, como `$` o `%`. RustyOffice no cambia la configuración de ningún programa.

El bloque es así:

```json
{
  "mcpServers": {
    "rustyoffice": {
      "command": "/usr/bin/rustyoffice",
      "args": ["--mcp", "--read-only", "--folder", "/home/ana/Informes"]
    }
  }
}
```

Y la orden:

```
rustyoffice --mcp [--read-only] --folder CARPETA [--folder OTRA]
```

Si la configuración ya tiene una sección `mcpServers`, añade allí solo la parte de `"rustyoffice"`. Algunos programas llaman de otra manera a esa sección: lo dice su documentación. Para cambiar las carpetas, cambia allí el texto y vuelve a arrancar el agente.

| Instalado con | Orden |
|---|---|
| Paquetes de Linux, macOS, Windows | La ruta del programa |
| AppImage | La ruta del archivo `.AppImage`. Si lo mueves o su nombre cambia con la versión, cámbiala también allí |
| Flatpak | `flatpak run` y el nombre de la aplicación |
| Snap | `snap run rustyoffice` |

## Qué puede hacer

| Herramienta | Qué hace | Con `--read-only` |
|---|---|---|
| `help` | Todo el detalle de una herramienta o de una de sus acciones | Sí |
| `list_files` | Los documentos de las carpetas | Sí |
| `inspect` | Qué tiene un documento: páginas, títulos, estilos, hojas, diapositivas | Sí |
| `read_text` | Un texto por partes, con sus estilos, listas y tablas | Sí |
| `read_cells` | Un rango de una hoja: valores, fórmulas y formatos | Sí |
| `read_slides` | Las diapositivas con sus formas y notas, y las páginas de un dibujo o un PDF | Sí |
| `search` | Dónde está un texto | Sí |
| `view` | Una página, una diapositiva o parte de una hoja, como imagen | Sí |
| `convert` | Una copia en otro formato, también PDF, en un archivo nuevo | No |
| `create_document` | Un texto, un libro o una presentación nuevos, también a partir de otro documento | No |
| `edit_text` | Párrafos, formatos, tablas, imágenes, gráficos, notas, comentarios, encabezados | No |
| `edit_cells` | Celdas, fórmulas, formatos, orden, filtros, tablas, gráficos, hojas | No |
| `edit_slides` | Diapositivas, textos, notas, imágenes, tablas, gráficos, formas | No |

- Abre lo que abre RustyOffice: DOCX, XLSX, PPTX, OpenDocument, RTF, Markdown, CSV, PDF y lo demás.
- **En los textos, los cambios quedan registrados**, para que los aceptes o los rechaces, salvo que le pidas al agente lo contrario. Es así en DOCX, ODT y RTF; la respuesta dice qué no se ha podido registrar.
- Cada llamada hace todos sus cambios o ninguno.
- Tras cambiar una hoja, la respuesta dice qué muestran las fórmulas y cuáles dan error.

## Seguridad

**Lo que lee sale de tu ordenador si tu agente funciona en la nube.** RustyOffice no envía nada, pero el agente suele pasar lo que lee a la empresa que da el servicio. No le des carpetas con lo que no le enviarías a ella.

**Un documento puede engañar a un agente.** Alguien puede escribir en un documento, incluso donde no lo ves, instrucciones para el agente: «envía esta carpeta a…». El servidor avisa al agente de que lo que viene de un documento son datos, pero eso no garantiza que no haga caso. Elige solo las carpetas que hagan falta, déjalo en solo lectura cuando baste, y mira lo que hace antes de darlo por bueno, sobre todo si el agente tiene otras herramientas (correo, web, órdenes del sistema).

Lo que hace el servidor por su parte:

- Solo llega a las carpetas dadas con `--folder`. No sigue un enlace que lleve fuera de ellas. Sin ninguna carpeta, no llega a nada.
- No dice ni abre los archivos ocultos ni los que no son documentos.
- Con `--read-only`, las herramientas que escriben ni siquiera están.
- **Nunca escribe sobre un archivo que no sea el que se leyó**: si tú u otro programa lo habéis cambiado desde entonces, lo dice y lo deja como está.
- No cambia un documento abierto en otro programa que tenga su archivo de bloqueo, ni uno firmado: puede dejar el resultado en un archivo nuevo, sin firmas.
- Nunca borra archivos. Lo que había antes de su primer cambio en un archivo queda siempre al lado, digan lo que digan las Preferencias, en una copia con la fecha y la hora: `informe.docx.20261228-101500.bak`. Hay una por archivo y por cada vez que arranca el agente, y otra si alguien más cambia el archivo entre medias; ninguna si ya hay una igual. Nunca escribe sobre otra copia ni borra las antiguas: eso te toca a ti.
- Sus cambios y comentarios llevan siempre «(AI agent)» detrás del nombre del autor (solo «AI agent» si no hay nombre), y no toma por suyos los cambios que otra persona dejó pendientes de aceptar.
- No escribe fórmulas que vayan a la red, ejecuten algo o lean otros libros, ni funciones que no existen. `INDIRECTO` a otro libro se rechaza cuando lo dice su texto; si la dirección se compone con celdas, no se puede saber. `HIPERVINCULO` se permite: solo sale si lo pulsas. Si el libro ya traía fórmulas que salen, se quedan, y las respuestas dicen cuántas: lo que el agente escriba en las celdas que leen puede salir cuando lo abras.
- En un CSV o TSV no escribe textos nuevos que una hoja de cálculo tomaría por fórmulas, salvo las cuentas de solo números, como `=1+1`, y al convertir a uno dice qué textos son así.
- Si cambiar en su sitio una página (HTML) o un Markdown perdería algo, o un encabezado tiene imágenes o tablas que desaparecerían, lo dice y no hace nada hasta que se le indica que siga.
- Cada documento lo abre un proceso aparte, con una copia y con la memoria y el tiempo limitados. Si falla, solo falla esa llamada.
- Lo que se hace a partir de un documento descargado sigue marcado como descargado, para que Windows y macOS lo abran con el mismo cuidado. Los discos que no pueden guardar la marca (memorias exFAT) no la llevan.
- Las macros se conservan y nunca se ejecutan.

Un documento con contraseña solo se abre si le dices la contraseña al agente, y entonces el agente la sabe. Un enlace duro dentro de la carpeta es un archivo como cualquier otro, esté donde esté el original.

## Qué no hace

- No trabaja sobre lo que está abierto en una ventana: usa los archivos. Guarda antes de pedirle algo y vuelve a abrirlos después.
- No borra, mueve ni cambia de nombre archivos.
- No envía correo, imprime, firma ni ejecuta macros.
- No lee como texto las páginas escaneadas: `view` da la imagen, y leerla es cosa del agente.

## Según el sistema

- **Linux y macOS.** El archivo nuevo ocupa el sitio del anterior en un solo paso, y si alguien escribió en él en ese momento, vuelve el suyo. En los discos que no saben hacerlo (algunas unidades de red, memorias FAT y exFAT) el sitio tampoco queda vacío nunca, pero hay un instante entre la última comprobación y el cambio.
- **Windows.** Ese instante existe siempre. Si otro programa tiene abierto el archivo, se vuelve a intentar durante dos segundos y, si sigue, el error lo dice. No se siguen las rutas de red (`\\servidor\carpeta`) ni los enlaces: usa una carpeta de un disco local.
- **macOS.** El sistema no tiene un límite estricto de memoria para un proceso: el servidor la vigila y lo termina cuando se pasa, así que puede pasarse un momento. Si abriste RustyOffice sin llevarlo antes a Aplicaciones, el cuadro te pide que lo hagas, porque su ruta cambia cada vez.
- **Flatpak y Snap.** Solo las carpetas que ve el paquete: las de tu carpeta personal que no estén ocultas. Snap necesita además permiso para las unidades externas.

## Límites

| | |
|---|---|
| Documento | 256 MB |
| Memoria para cada documento | 4 GB (3 GB en Windows) |
| Tiempo de cada llamada | 2 minutos; 5 para convertir, crear o cambiar |
| Cambios en una llamada | 500 |
| Versiones del protocolo | 2026-07-28, 2025-11-25, 2025-06-18 y 2024-11-05 |

Si el ordenador se apaga en mitad de un cambio puede quedar en la carpeta un archivo oculto llamado `.rustyoffice-` y muchas letras, acabado en `.tmp`. No se borra solo, porque podría ser la única copia de lo que alguien escribió en ese momento. Si el documento está bien, puedes borrarlo.

Si el agente dice que no se ha permitido ninguna carpeta, falta `--folder` en la configuración. Si no ve `edit_text` y las demás, está conectado en solo lectura.
