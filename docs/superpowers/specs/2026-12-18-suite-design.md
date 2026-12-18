# Suite completa: Folio, Ábaco y Proyector

Pedido del usuario el 18-12-2026: seguir añadiendo funciones hasta que Oficina pueda sustituir a LibreOffice en lo más común de todos sus apartados, separada en componentes con nombres distintos, con subagentes en paralelo y sin perder nunca rendimiento.
Marcas: **[U]** lo dijo el usuario. **[P]** decisión de quien construye, corregible.

## Componentes [U] (nombres [P])
| Componente | Para | Formatos propios |
|---|---|---|
| **Folio** | textos (como Writer) | docx, docm, dotx, odt, ott; luego doc y rtf |
| **Ábaco** | hojas de cálculo (como Calc) | xlsx, xlsm, xltx, ods, ots, csv, tsv; luego xls |
| **Proyector** | presentaciones (como Impress) | pptx, ppsx, potx, odp, otp; luego ppt |
| **Oficina** | lanzador: nuevo documento, abrir y recientes | reparte cada archivo al componente que toca |

- [P] Un solo binario `oficina`; `folio`, `abaco` y `proyector` son enlaces a él (se elige por el nombre con que se llama o con `--componente`). Así no se triplica el tamaño y todos comparten motores, fuentes y tema.
- [P] Cada componente tiene su ventana, su icono, su `.desktop`, su identificador de aplicación (el escritorio los agrupa aparte) y su instancia única con pestañas de su tipo. Un archivo de otro tipo se pasa al componente que toca.
- Los nombres solo viven en una tabla de la app: cambiarlos es trivial.

## Formatos
- **ODF [P]:** los motores siguen hablando solo OOXML. Al abrir, `odf` traduce ODT, ODS y ODP a su equivalente de Office en memoria; al guardar en ODF, traduce de vuelta. Lo que no se traduce se avisa. La pestaña recuerda el formato original: Guardar escribe ese formato y Guardar como deja elegir.
- Antiguos (doc, xls, ppt): segunda tanda, con el mismo esquema (traducción a OOXML en memoria).

## Rendimiento (se mantiene, se mide en cada entrega)
Arranque < 0,2 s hasta ver un archivo pequeño, PSS < 80 MB, 0 % de CPU en reposo, solo se dibuja lo visible, lo pesado en otro hilo o cuando hace falta (diccionarios, conversiones). Dependencias nuevas solo pequeñas, en Rust puro y justificadas. `herramientas/medir.sh` antes y después.

## Primera tanda, en paralelo
1. Componentes y lanzador, recientes, instalador.
2. ODT ↔ DOCX y la capa de formatos de la app (abrir por contenido, guardar en el formato original).
3. ODS ↔ XLSX.
4. ODP ↔ PPTX.
5. Proyector: editar presentaciones (texto, formas, imágenes, diapositivas, transiciones) sin pérdidas.
6. Ortografía: corrector propio con los diccionarios hunspell del sistema, en Folio.
7. Ábaco: biblioteca de funciones al nivel de lo habitual en Calc y autocompletado de fórmulas.
8. Ábaco: formato de celdas, formato condicional, validación, editar gráficos, comentarios, enlaces, pegado especial.
9. Folio: control de cambios, comentarios, notas, índice, enlaces, encabezados con formato, recuento de palabras, pegar con formato.

10. Formatos antiguos doc, xls y ppt (crate `binario`, solo lectura).

## Segunda tanda, en paralelo con la primera [U]
11. Ecuaciones en Folio (crate `ecuaciones`): ver OMML, editor con la sintaxis de LibreOffice Math, MathML para ODT.
12. Ábaco, datos: tablas dinámicas, agrupar y esquema, subtotales, importar CSV con opciones, buscar objetivo.
13. Folio, maquetación: panel de estilos, navegador, imágenes y formas flotantes editables, cuadros de texto, propiedades de tabla.
14. Común: recuperación automática, plantillas y preferencias.
15. Impresión propia (CUPS) y opciones de PDF (intervalo, marcadores, enlaces, imágenes).
16. Rendimiento: banco de medidas con línea base y optimización de `dibujo`, `ooxml` y `pdf`.
17. Combinar correspondencia en Folio.

## Tercera tanda (cuando se fusione lo que necesitan)
Trazo (dibujo y ODG, sobre el motor de Proyector), consola del presentador, corrector en Ábaco y Proyector.
