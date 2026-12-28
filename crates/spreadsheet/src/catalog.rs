//! Every function RustyCalc knows: name in the file and in Spanish, arguments and help.
//! What is shown (name, arguments, help) follows the locale: [`Function::name`] and company.
//! Arguments and help in other languages are in `help/<lang>.txt` (see `help.rs`), in this same order.
//! Names in other languages come from `names/<lang>.txt`, parsed only for the language in use.
use ooxml::light_sort::LightSort as _;
use ooxml::regional::Language;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

/// One line per function: english|spanish|prefix|min|max|kind|category|syntax|help.
/// Prefix it is saved with: `-` none, `f` `_xlfn.`, `w` `_xlfn._xlws.`,
/// and for those of LibreOffice `l` `_xlfn.ORG.LIBREOFFICE.` and `o` `_xlfn.ORG.OPENOFFICE.`.
/// Kind of arguments: `e` none accepts ranges, `r` all, `m` also operations between
/// ranges, a digit the first ones; with `x`, RustyOffice does not compute it.
/// Category: M math, E statistics, B lookup, T text, F date, L logical,
/// I information, $ financial, D database, G engineering.
const TABLE: &str = "\
SUM|SUMA|-|1|255|r|M|número1;[número2];…|Suma todos los números.
SUMIF|SUMAR.SI|-|2|3|r|M|rango;criterio;[rango_suma]|Suma las celdas que cumplen un criterio.
SUMIFS|SUMAR.SI.CONJUNTO|-|3|255|r|M|rango_suma;rango_criterios1;criterio1;…|Suma las celdas que cumplen todos los criterios.
SUMPRODUCT|SUMAPRODUCTO|-|1|255|m|M|matriz1;[matriz2];…|Multiplica las matrices elemento a elemento y suma los productos.
SUMSQ|SUMA.CUADRADOS|-|1|255|r|M|número1;[número2];…|Suma los cuadrados de los argumentos.
SUMX2MY2|SUMAX2MENOSY2|-|2|2|m|M|matriz_x;matriz_y|Suma las diferencias de los cuadrados.
SUMX2PY2|SUMAX2MASY2|-|2|2|m|M|matriz_x;matriz_y|Suma las sumas de los cuadrados.
SUMXMY2|SUMAXMENOSY2|-|2|2|m|M|matriz_x;matriz_y|Suma los cuadrados de las diferencias.
PRODUCT|PRODUCTO|-|1|255|r|M|número1;[número2];…|Multiplica todos los números.
ROUND|REDONDEAR|-|2|2|e|M|número;núm_decimales|Redondea a los decimales indicados.
ROUNDUP|REDONDEAR.MAS|-|2|2|e|M|número;núm_decimales|Redondea alejándose de cero.
ROUNDDOWN|REDONDEAR.MENOS|-|2|2|e|M|número;núm_decimales|Redondea hacia cero.
MROUND|REDOND.MULT|-|2|2|e|M|número;múltiplo|Redondea al múltiplo más cercano.
CEILING|MULTIPLO.SUPERIOR|-|2|2|e|M|número;cifra_significativa|Redondea hacia arriba al múltiplo indicado.
FLOOR|MULTIPLO.INFERIOR|-|2|2|e|M|número;cifra_significativa|Redondea hacia abajo al múltiplo indicado.
CEILING.MATH|MULTIPLO.SUPERIOR.MAT|f|1|3|e|M|número;[cifra_significativa];[moda]|Redondea hacia arriba al múltiplo más cercano.
FLOOR.MATH|MULTIPLO.INFERIOR.MAT|f|1|3|e|M|número;[cifra_significativa];[moda]|Redondea hacia abajo al múltiplo más cercano.
CEILING.PRECISE|MULTIPLO.SUPERIOR.EXACTO|f|1|2|e|M|número;[cifra_significativa]|Redondea hacia arriba, sea cual sea el signo.
FLOOR.PRECISE|MULTIPLO.INFERIOR.EXACTO|f|1|2|e|M|número;[cifra_significativa]|Redondea hacia abajo, sea cual sea el signo.
ISO.CEILING|MULTIPLO.SUPERIOR.ISO|-|1|2|e|M|número;[cifra_significativa]|Redondea hacia arriba, sea cual sea el signo.
INT|ENTERO|-|1|1|e|M|número|Redondea hacia abajo al entero.
TRUNC|TRUNCAR|-|1|2|e|M|número;[núm_decimales]|Quita los decimales sobrantes sin redondear.
EVEN|REDONDEA.PAR|-|1|1|e|M|número|Redondea hacia arriba al par más próximo.
ODD|REDONDEA.IMPAR|-|1|1|e|M|número|Redondea hacia arriba al impar más próximo.
MOD|RESIDUO|-|2|2|e|M|número;núm_divisor|Resto de la división, con el signo del divisor.
QUOTIENT|COCIENTE|-|2|2|e|M|numerador;denominador|Parte entera de la división.
POWER|POTENCIA|-|2|2|e|M|número;potencia|Eleva un número a una potencia.
SQRT|RAIZ|-|1|1|e|M|número|Raíz cuadrada.
SQRTPI|RAIZ2PI|-|1|1|e|M|número|Raíz cuadrada del número por pi.
EXP|EXP|-|1|1|e|M|número|e elevado al número.
LN|LN|-|1|1|e|M|número|Logaritmo natural.
LOG|LOG|-|1|2|e|M|número;[base]|Logaritmo en la base indicada (10 si no se dice).
LOG10|LOG10|-|1|1|e|M|número|Logaritmo en base 10.
PI|PI|-|0|0|e|M||El número pi.
ABS|ABS|-|1|1|e|M|número|Valor absoluto.
SIGN|SIGNO|-|1|1|e|M|número|1 si es positivo, -1 si es negativo, 0 si es cero.
FACT|FACT|-|1|1|e|M|número|Factorial.
FACTDOUBLE|FACT.DOBLE|-|1|1|e|M|número|Factorial doble.
COMBIN|COMBINAT|-|2|2|e|M|número;tamaño|Combinaciones sin repetición.
COMBINA|COMBINA|f|2|2|e|M|número;tamaño|Combinaciones con repetición.
PERMUT|PERMUTACIONES|-|2|2|e|M|número;tamaño|Permutaciones sin repetición.
PERMUTATIONA|PERMUTACIONES.A|f|2|2|e|M|número;tamaño|Permutaciones con repetición.
MULTINOMIAL|MULTINOMIAL|-|1|255|r|M|número1;[número2];…|Factorial de la suma entre el producto de los factoriales.
GCD|M.C.D|-|1|255|r|M|número1;[número2];…|Máximo común divisor.
LCM|M.C.M|-|1|255|r|M|número1;[número2];…|Mínimo común múltiplo.
RAND|ALEATORIO|-|0|0|e|M||Número al azar entre 0 y 1.
RANDBETWEEN|ALEATORIO.ENTRE|-|2|2|e|M|inferior;superior|Entero al azar entre dos números.
RANDARRAY|MATRIZALEAT|f|0|5|e|M|[filas];[columnas];[mín];[máx];[entero]|Matriz de números al azar.
SIN|SENO|-|1|1|e|M|número|Seno de un ángulo en radianes.
COS|COS|-|1|1|e|M|número|Coseno de un ángulo en radianes.
TAN|TAN|-|1|1|e|M|número|Tangente de un ángulo en radianes.
ASIN|ASENO|-|1|1|e|M|número|Arcoseno, en radianes.
ACOS|ACOS|-|1|1|e|M|número|Arcocoseno, en radianes.
ATAN|ATAN|-|1|1|e|M|número|Arcotangente, en radianes.
ATAN2|ATAN2|-|2|2|e|M|coord_x;coord_y|Arcotangente de las coordenadas, en radianes.
SINH|SENOH|-|1|1|e|M|número|Seno hiperbólico.
COSH|COSH|-|1|1|e|M|número|Coseno hiperbólico.
TANH|TANH|-|1|1|e|M|número|Tangente hiperbólica.
ASINH|ASENOH|-|1|1|e|M|número|Seno hiperbólico inverso.
ACOSH|ACOSH|-|1|1|e|M|número|Coseno hiperbólico inverso.
ATANH|ATANH|-|1|1|e|M|número|Tangente hiperbólica inversa.
COT|COT|f|1|1|e|M|número|Cotangente.
COTH|COTH|f|1|1|e|M|número|Cotangente hiperbólica.
ACOT|ACOT|f|1|1|e|M|número|Arcocotangente, en radianes.
CSC|CSC|f|1|1|e|M|número|Cosecante.
SEC|SEC|f|1|1|e|M|número|Secante.
RADIANS|RADIANES|-|1|1|e|M|ángulo|Pasa de grados a radianes.
DEGREES|GRADOS|-|1|1|e|M|ángulo|Pasa de radianes a grados.
ROMAN|NUMERO.ROMANO|-|1|2|e|M|número;[forma]|Número en cifras romanas.
ARABIC|NUMERO.ARABE|f|1|1|e|M|texto|Número romano en cifras arábigas.
BASE|BASE|f|2|3|e|M|número;base;[longitud_mín]|Número escrito en otra base.
DECIMAL|CONV.DECIMAL|f|2|2|e|M|texto;base|Número escrito en otra base, en decimal.
SUBTOTAL|SUBTOTALES|-|2|255|r|M|núm_función;ref1;[ref2];…|Subtotal que no cuenta otros subtotales ni filas filtradas.
AGGREGATE|AGREGAR|f|3|255|r|M|núm_función;opciones;ref1;[ref2];…|Como SUBTOTALES, pudiendo saltarse errores y filas ocultas.
AVERAGE|PROMEDIO|-|1|255|r|E|número1;[número2];…|Media aritmética.
AVERAGEA|PROMEDIOA|-|1|255|r|E|valor1;[valor2];…|Media contando textos como 0 y VERDADERO como 1.
AVERAGEIF|PROMEDIO.SI|-|2|3|r|E|rango;criterio;[rango_promedio]|Media de las celdas que cumplen un criterio.
AVERAGEIFS|PROMEDIO.SI.CONJUNTO|-|3|255|r|E|rango_promedio;rango_criterios1;criterio1;…|Media de las celdas que cumplen todos los criterios.
COUNT|CONTAR|-|1|255|r|E|valor1;[valor2];…|Cuenta los números.
COUNTA|CONTARA|-|1|255|r|E|valor1;[valor2];…|Cuenta las celdas que no están vacías.
COUNTBLANK|CONTAR.BLANCO|-|1|1|r|E|rango|Cuenta las celdas vacías.
COUNTIF|CONTAR.SI|-|2|2|1|E|rango;criterio|Cuenta las celdas que cumplen un criterio.
COUNTIFS|CONTAR.SI.CONJUNTO|-|2|254|r|E|rango_criterios1;criterio1;…|Cuenta las celdas que cumplen todos los criterios.
MAX|MAX|-|1|255|r|E|número1;[número2];…|El mayor de los números.
MIN|MIN|-|1|255|r|E|número1;[número2];…|El menor de los números.
MAXA|MAXA|-|1|255|r|E|valor1;[valor2];…|El mayor, contando textos como 0 y VERDADERO como 1.
MINA|MINA|-|1|255|r|E|valor1;[valor2];…|El menor, contando textos como 0 y VERDADERO como 1.
MAXIFS|MAX.SI.CONJUNTO|f|3|255|r|E|rango_max;rango_criterios1;criterio1;…|El mayor de las celdas que cumplen todos los criterios.
MINIFS|MIN.SI.CONJUNTO|f|3|255|r|E|rango_min;rango_criterios1;criterio1;…|El menor de las celdas que cumplen todos los criterios.
MEDIAN|MEDIANA|-|1|255|r|E|número1;[número2];…|El valor central.
MODE|MODA|-|1|255|r|E|número1;[número2];…|El valor que más se repite.
MODE.SNGL|MODA.UNO|f|1|255|r|E|número1;[número2];…|El valor que más se repite.
MODE.MULT|MODA.VARIOS|f|1|255|r|E|número1;[número2];…|Los valores que más se repiten, en columna.
STDEV|DESVEST|-|1|255|r|E|número1;[número2];…|Desviación típica de una muestra.
STDEV.S|DESVEST.M|f|1|255|r|E|número1;[número2];…|Desviación típica de una muestra.
STDEV.P|DESVEST.P|f|1|255|r|E|número1;[número2];…|Desviación típica de toda la población.
STDEVP|DESVESTP|-|1|255|r|E|número1;[número2];…|Desviación típica de toda la población.
STDEVA|DESVESTA|-|1|255|r|E|valor1;[valor2];…|Desviación típica de una muestra, con textos y valores lógicos.
STDEVPA|DESVESTPA|-|1|255|r|E|valor1;[valor2];…|Desviación típica de la población, con textos y valores lógicos.
VAR|VAR|-|1|255|r|E|número1;[número2];…|Varianza de una muestra.
VAR.S|VAR.S|f|1|255|r|E|número1;[número2];…|Varianza de una muestra.
VAR.P|VAR.P|f|1|255|r|E|número1;[número2];…|Varianza de toda la población.
VARP|VARP|-|1|255|r|E|número1;[número2];…|Varianza de toda la población.
VARA|VARA|-|1|255|r|E|valor1;[valor2];…|Varianza de una muestra, con textos y valores lógicos.
VARPA|VARPA|-|1|255|r|E|valor1;[valor2];…|Varianza de la población, con textos y valores lógicos.
AVEDEV|DESVPROM|-|1|255|r|E|número1;[número2];…|Media de las desviaciones absolutas respecto a la media.
DEVSQ|DESVIA2|-|1|255|r|E|número1;[número2];…|Suma de los cuadrados de las desviaciones.
GEOMEAN|MEDIA.GEOM|-|1|255|r|E|número1;[número2];…|Media geométrica.
HARMEAN|MEDIA.ARMO|-|1|255|r|E|número1;[número2];…|Media armónica.
TRIMMEAN|MEDIA.ACOTADA|-|2|2|1|E|matriz;porcentaje|Media sin los extremos.
KURT|CURTOSIS|-|1|255|r|E|número1;[número2];…|Curtosis.
SKEW|COEFICIENTE.ASIMETRIA|-|1|255|r|E|número1;[número2];…|Asimetría.
LARGE|K.ESIMO.MAYOR|-|2|2|1|E|matriz;k|El k-ésimo mayor.
SMALL|K.ESIMO.MENOR|-|2|2|1|E|matriz;k|El k-ésimo menor.
RANK|JERARQUIA|-|2|3|r|E|número;referencia;[orden]|Puesto del número en la lista.
RANK.EQ|JERARQUIA.EQV|f|2|3|r|E|número;referencia;[orden]|Puesto del número en la lista; los empates comparten el mejor.
RANK.AVG|JERARQUIA.MEDIA|f|2|3|r|E|número;referencia;[orden]|Puesto del número en la lista; los empates, el puesto medio.
PERCENTILE|PERCENTIL|-|2|2|1|E|matriz;k|Percentil k, entre 0 y 1.
PERCENTILE.INC|PERCENTIL.INC|f|2|2|1|E|matriz;k|Percentil k, entre 0 y 1 incluidos.
PERCENTILE.EXC|PERCENTIL.EXC|f|2|2|1|E|matriz;k|Percentil k, entre 0 y 1 excluidos.
QUARTILE|CUARTIL|-|2|2|1|E|matriz;cuartil|Cuartil, de 0 a 4.
QUARTILE.INC|CUARTIL.INC|f|2|2|1|E|matriz;cuartil|Cuartil, de 0 a 4.
QUARTILE.EXC|CUARTIL.EXC|f|2|2|1|E|matriz;cuartil|Cuartil, de 1 a 3, sin los extremos.
PERCENTRANK|RANGO.PERCENTIL|-|2|3|1|E|matriz;x;[cifras_significativas]|Posición relativa de x en la lista.
PERCENTRANK.INC|RANGO.PERCENTIL.INC|f|2|3|1|E|matriz;x;[cifras_significativas]|Posición relativa de x en la lista, de 0 a 1.
PERCENTRANK.EXC|RANGO.PERCENTIL.EXC|f|2|3|1|E|matriz;x;[cifras_significativas]|Posición relativa de x en la lista, sin 0 ni 1.
CORREL|COEF.DE.CORREL|-|2|2|r|E|matriz1;matriz2|Coeficiente de correlación.
PEARSON|PEARSON|-|2|2|r|E|matriz1;matriz2|Coeficiente de correlación de Pearson.
RSQ|COEFICIENTE.R2|-|2|2|r|E|conocido_y;conocido_x|Cuadrado del coeficiente de correlación.
SLOPE|PENDIENTE|-|2|2|r|E|conocido_y;conocido_x|Pendiente de la recta de regresión.
INTERCEPT|INTERSECCION.EJE|-|2|2|r|E|conocido_y;conocido_x|Punto de corte de la recta de regresión.
STEYX|ERROR.TIPICO.XY|-|2|2|r|E|conocido_y;conocido_x|Error típico de la regresión.
COVAR|COVAR|-|2|2|r|E|matriz1;matriz2|Covarianza de la población.
COVARIANCE.P|COVARIANZA.P|f|2|2|r|E|matriz1;matriz2|Covarianza de la población.
COVARIANCE.S|COVARIANZA.M|f|2|2|r|E|matriz1;matriz2|Covarianza de una muestra.
FORECAST|PRONOSTICO|-|3|3|r|E|x;conocido_y;conocido_x|Valor en x de la recta de regresión.
FORECAST.LINEAR|PRONOSTICO.LINEAL|f|3|3|r|E|x;conocido_y;conocido_x|Valor en x de la recta de regresión.
TREND|TENDENCIA|-|1|4|m|E|conocido_y;[conocido_x];[nueva_x];[constante]|Valores de la recta de regresión.
FREQUENCY|FRECUENCIA|-|2|2|r|E|datos;grupos|Cuántos valores caen en cada intervalo.
STANDARDIZE|NORMALIZACION|-|3|3|e|E|x;media;desv_estándar|Valor normalizado.
NORM.DIST|DISTR.NORM.N|f|4|4|e|E|x;media;desv_estándar;acumulado|Distribución normal.
NORM.S.DIST|DISTR.NORM.ESTAND.N|f|2|2|e|E|z;acumulado|Distribución normal estándar.
NORM.INV|INV.NORM|f|3|3|e|E|probabilidad;media;desv_estándar|Inversa de la distribución normal.
NORM.S.INV|INV.NORM.ESTAND|f|1|1|e|E|probabilidad|Inversa de la distribución normal estándar.
NORMDIST|DISTR.NORM|-|4|4|e|E|x;media;desv_estándar;acumulado|Distribución normal.
NORMSDIST|DISTR.NORM.ESTAND|-|1|1|e|E|z|Distribución normal estándar acumulada.
NORMINV|DISTR.NORM.INV|-|3|3|e|E|probabilidad;media;desv_estándar|Inversa de la distribución normal.
NORMSINV|DISTR.NORM.ESTAND.INV|-|1|1|e|E|probabilidad|Inversa de la distribución normal estándar.
BINOM.DIST|DISTR.BINOM.N|f|4|4|e|E|núm_éxito;ensayos;prob_éxito;acumulado|Distribución binomial.
BINOMDIST|DISTR.BINOM|-|4|4|e|E|núm_éxito;ensayos;prob_éxito;acumulado|Distribución binomial.
POISSON.DIST|POISSON.DIST|f|3|3|e|E|x;media;acumulado|Distribución de Poisson.
POISSON|POISSON|-|3|3|e|E|x;media;acumulado|Distribución de Poisson.
EXPON.DIST|DISTR.EXP.N|f|3|3|e|E|x;lambda;acumulado|Distribución exponencial.
EXPONDIST|DISTR.EXP|-|3|3|e|E|x;lambda;acumulado|Distribución exponencial.
CONFIDENCE.NORM|INTERVALO.CONFIANZA.NORM|f|3|3|e|E|alfa;desv_estándar;tamaño|Margen del intervalo de confianza de la media.
CONFIDENCE|INTERVALO.CONFIANZA|-|3|3|e|E|alfa;desv_estándar;tamaño|Margen del intervalo de confianza de la media.
VLOOKUP|BUSCARV|-|3|4|r|B|valor_buscado;matriz_tabla;indicador_columnas;[rango]|Busca en la primera columna y devuelve la de la misma fila (FALSO: exacto).
HLOOKUP|BUSCARH|-|3|4|r|B|valor_buscado;matriz_tabla;indicador_filas;[rango]|Busca en la primera fila y devuelve la de la misma columna (FALSO: exacto).
XLOOKUP|BUSCARX|f|3|6|r|B|valor_buscado;matriz_buscada;matriz_devuelta;[si_no_se_encuentra];[modo_coincidencia];[modo_búsqueda]|Busca en un rango y devuelve lo que está a la par en otro.
LOOKUP|BUSCAR|-|2|3|r|B|valor_buscado;vector_de_búsqueda;[vector_de_resultado]|Busca en una lista ordenada.
MATCH|COINCIDIR|-|2|3|r|B|valor_buscado;matriz_buscada;[tipo_de_coincidencia]|Posición del valor en la lista (0: exacta).
XMATCH|COINCIDIRX|f|2|4|r|B|valor_buscado;matriz_buscada;[modo_coincidencia];[modo_búsqueda]|Posición del valor en la lista.
INDEX|INDICE|-|2|4|r|B|matriz;núm_fila;[núm_columna];[núm_área]|Valor de la fila y columna indicadas.
OFFSET|DESREF|-|3|5|r|B|ref;filas;columnas;[alto];[ancho]|Referencia desplazada desde otra.
INDIRECT|INDIRECTO|-|1|2|e|B|ref;[a1]|Referencia escrita como texto.
CHOOSE|ELEGIR|-|2|255|e|B|núm_índice;valor1;[valor2];…|Elige un valor de la lista.
ROW|FILA|-|0|1|r|B|[ref]|Número de fila.
ROWS|FILAS|-|1|1|r|B|matriz|Número de filas.
COLUMN|COLUMNA|-|0|1|r|B|[ref]|Número de columna.
COLUMNS|COLUMNAS|-|1|1|r|B|matriz|Número de columnas.
ADDRESS|DIRECCION|-|2|5|e|B|fila;columna;[abs];[a1];[hoja]|Referencia como texto.
AREAS|AREAS|-|1|1|r|B|ref|Número de áreas de la referencia.
HYPERLINK|HIPERVINCULO|-|1|2|e|B|ubicación;[nombre_descriptivo]|Enlace a una dirección.
FORMULATEXT|FORMULATEXTO|f|1|1|r|B|ref|La fórmula de la celda, como texto.
TRANSPOSE|TRANSPONER|-|1|1|m|B|matriz|Cambia filas por columnas.
FILTER|FILTRAR|w|2|3|m|B|matriz;incluir;[si_está_vacío]|Las filas que cumplen la condición.
SORT|ORDENAR|w|1|4|m|B|matriz;[índice_orden];[criterio_orden];[por_columna]|Ordena una matriz.
SORTBY|ORDENARPOR|f|2|255|m|B|matriz;por_matriz1;[criterio_orden1];…|Ordena una matriz por los valores de otra.
UNIQUE|UNICOS|f|1|3|m|B|matriz;[por_columna];[exactamente_una_vez]|Los valores sin repetir.
SEQUENCE|SECUENCIA|f|1|4|e|B|filas;[columnas];[inicio];[incremento]|Lista de números seguidos.
VSTACK|APILARV|f|1|254|m|B|matriz1;[matriz2];…|Pone las matrices una debajo de otra.
HSTACK|APILARH|f|1|254|m|B|matriz1;[matriz2];…|Pone las matrices una al lado de otra.
TOCOL|ENCOL|f|1|3|m|B|matriz;[ignorar];[por_columna]|Pasa la matriz a una columna.
TOROW|ENFILA|f|1|3|m|B|matriz;[ignorar];[por_columna]|Pasa la matriz a una fila.
TAKE|TOMAR|f|2|3|m|B|matriz;filas;[columnas]|Las primeras (o últimas) filas y columnas.
DROP|EXCLUIR|f|2|3|m|B|matriz;filas;[columnas]|Quita las primeras (o últimas) filas y columnas.
CHOOSECOLS|ELEGIRCOLS|f|2|255|m|B|matriz;núm_col1;[núm_col2];…|Las columnas indicadas.
CHOOSEROWS|ELEGIRFILAS|f|2|255|m|B|matriz;núm_fila1;[núm_fila2];…|Las filas indicadas.
GETPIVOTDATA|IMPORTARDATOSDINAMICOS|-|2|254|r|B|camp_datos;tabla_dinámica;[campo1];[elemento1];…|Dato de una tabla dinámica.
LEFT|IZQUIERDA|-|1|2|e|T|texto;[núm_de_caracteres]|Los primeros caracteres.
RIGHT|DERECHA|-|1|2|e|T|texto;[núm_de_caracteres]|Los últimos caracteres.
MID|EXTRAE|-|3|3|e|T|texto;posición_inicial;núm_de_caracteres|Los caracteres desde una posición.
LEN|LARGO|-|1|1|e|T|texto|Número de caracteres.
FIND|ENCONTRAR|-|2|3|e|T|texto_buscado;dentro_del_texto;[núm_inicial]|Posición de un texto dentro de otro (distingue mayúsculas).
SEARCH|HALLAR|-|2|3|e|T|texto_buscado;dentro_del_texto;[núm_inicial]|Posición de un texto dentro de otro (admite * y ?).
REPLACE|REEMPLAZAR|-|4|4|e|T|texto_original;núm_inicial;núm_de_caracteres;texto_nuevo|Cambia unos caracteres por otros.
SUBSTITUTE|SUSTITUIR|-|3|4|e|T|texto;texto_original;texto_nuevo;[núm_de_instancia]|Cambia un texto por otro.
UPPER|MAYUSC|-|1|1|e|T|texto|Todo en mayúsculas.
LOWER|MINUSC|-|1|1|e|T|texto|Todo en minúsculas.
PROPER|NOMPROPIO|-|1|1|e|T|texto|La primera letra de cada palabra en mayúscula.
TRIM|ESPACIOS|-|1|1|e|T|texto|Quita los espacios sobrantes.
CLEAN|LIMPIAR|-|1|1|e|T|texto|Quita los caracteres que no se imprimen.
CONCATENATE|CONCATENAR|-|1|255|e|T|texto1;[texto2];…|Une varios textos.
CONCAT|CONCAT|f|1|255|r|T|texto1;[texto2];…|Une textos y rangos.
TEXTJOIN|UNIRCADENAS|f|3|252|r|T|delimitador;ignorar_vacías;texto1;[texto2];…|Une textos con un separador.
TEXT|TEXTO|-|2|2|e|T|valor;formato|Número como texto con formato.
VALUE|VALOR|-|1|1|e|T|texto|Texto como número.
NUMBERVALUE|VALOR.NUMERO|f|1|3|e|T|texto;[separador_decimal];[separador_grupos]|Texto como número, con los separadores indicados.
REPT|REPETIR|-|2|2|e|T|texto;núm_de_veces|Repite un texto.
CHAR|CARACTER|-|1|1|e|T|número|Carácter con ese código.
CODE|CODIGO|-|1|1|e|T|texto|Código del primer carácter.
UNICHAR|UNICAR|f|1|1|e|T|número|Carácter Unicode con ese número.
UNICODE|UNICODE|f|1|1|e|T|texto|Número Unicode del primer carácter.
EXACT|IGUAL|-|2|2|e|T|texto1;texto2|VERDADERO si los textos son idénticos.
FIXED|DECIMAL|-|1|3|e|T|número;[decimales];[no_separar_millares]|Número redondeado como texto.
DOLLAR|MONEDA|-|1|2|e|T|número;[núm_de_decimales]|Número como texto con formato de moneda.
T|T|-|1|1|e|T|valor|El texto, o nada si no es texto.
TEXTBEFORE|TEXTOANTES|f|2|6|e|T|texto;delimitador;[núm_instancia];[coincidir_mayúsculas];[coincidir_final];[si_no_se_encuentra]|Texto antes del delimitador.
TEXTAFTER|TEXTODESPUES|f|2|6|e|T|texto;delimitador;[núm_instancia];[coincidir_mayúsculas];[coincidir_final];[si_no_se_encuentra]|Texto después del delimitador.
TEXTSPLIT|DIVIDIRTEXTO|f|2|6|e|T|texto;delimitador_col;[delimitador_fila];[ignorar_vacíos];[coincidir_mayúsculas];[rellenar_con]|Parte un texto en celdas.
VALUETOTEXT|VALORATEXTO|f|1|2|e|T|valor;[formato]|Valor como texto.
DATE|FECHA|-|3|3|e|F|año;mes;día|Fecha a partir del año, mes y día.
DATEVALUE|FECHANUMERO|-|1|1|e|F|texto_de_fecha|Texto como fecha.
DAY|DIA|-|1|1|e|F|núm_de_serie|Día del mes.
MONTH|MES|-|1|1|e|F|núm_de_serie|Mes, de 1 a 12.
YEAR|AÑO|-|1|1|e|F|núm_de_serie|Año.
DAYS|DIAS|f|2|2|e|F|fecha_final;fecha_inicial|Días entre dos fechas.
DAYS360|DIAS360|-|2|3|e|F|fecha_inicial;fecha_final;[método]|Días entre dos fechas con años de 360 días.
TODAY|HOY|-|0|0|e|F||Fecha de hoy.
NOW|AHORA|-|0|0|e|F||Fecha y hora de ahora.
TIME|NSHORA|-|3|3|e|F|hora;minuto;segundo|Hora a partir de horas, minutos y segundos.
TIMEVALUE|HORANUMERO|-|1|1|e|F|texto_de_hora|Texto como hora.
HOUR|HORA|-|1|1|e|F|núm_de_serie|Hora, de 0 a 23.
MINUTE|MINUTO|-|1|1|e|F|núm_de_serie|Minuto, de 0 a 59.
SECOND|SEGUNDO|-|1|1|e|F|núm_de_serie|Segundo, de 0 a 59.
WEEKDAY|DIASEM|-|1|2|e|F|núm_de_serie;[tipo]|Día de la semana (1: domingo = 1; 2: lunes = 1).
WEEKNUM|NUM.DE.SEMANA|-|1|2|e|F|núm_de_serie;[tipo]|Número de semana del año.
ISOWEEKNUM|ISO.NUM.DE.SEMANA|f|1|1|e|F|fecha|Número de semana ISO.
EDATE|FECHA.MES|-|2|2|e|F|fecha_inicial;meses|La misma fecha unos meses después o antes.
EOMONTH|FIN.MES|-|2|2|e|F|fecha_inicial;meses|Último día del mes, unos meses después o antes.
NETWORKDAYS|DIAS.LAB|-|2|3|r|F|fecha_inicial;fecha_final;[festivos]|Días laborables entre dos fechas.
NETWORKDAYS.INTL|DIAS.LAB.INTL|-|2|4|r|F|fecha_inicial;fecha_final;[fin_de_semana];[festivos]|Días laborables, eligiendo el fin de semana.
WORKDAY|DIA.LAB|-|2|3|r|F|fecha_inicial;días;[festivos]|Fecha tras unos días laborables.
WORKDAY.INTL|DIA.LAB.INTL|-|2|4|r|F|fecha_inicial;días;[fin_de_semana];[festivos]|Fecha tras unos días laborables, eligiendo el fin de semana.
DATEDIF|SIFECHA|-|3|3|e|F|fecha_inicial;fecha_final;unidad|Diferencia entre fechas en días (\"d\"), meses (\"m\") o años (\"y\").
YEARFRAC|FRAC.AÑO|-|2|3|e|F|fecha_inicial;fecha_final;[base]|Fracción de año entre dos fechas.
IF|SI|-|2|3|e|L|prueba_lógica;valor_si_verdadero;[valor_si_falso]|Un valor si se cumple la condición y otro si no.
IFS|SI.CONJUNTO|f|2|254|e|L|prueba_lógica1;valor_si_verdadero1;…|El valor de la primera condición que se cumple.
IFERROR|SI.ERROR|-|2|2|e|L|valor;valor_si_error|Otro valor si hay error.
IFNA|SI.ND|f|2|2|e|L|valor;valor_si_nd|Otro valor si da #N/D.
AND|Y|-|1|255|r|L|valor_lógico1;[valor_lógico2];…|VERDADERO si se cumplen todas.
OR|O|-|1|255|r|L|valor_lógico1;[valor_lógico2];…|VERDADERO si se cumple alguna.
XOR|XO|f|1|255|r|L|valor_lógico1;[valor_lógico2];…|VERDADERO si se cumple un número impar.
NOT|NO|-|1|1|e|L|valor_lógico|Lo contrario.
TRUE|VERDADERO|-|0|0|e|L||El valor VERDADERO.
FALSE|FALSO|-|0|0|e|L||El valor FALSO.
SWITCH|CAMBIAR|f|3|254|e|L|expresión;valor1;resultado1;…;[predeterminado]|El resultado del primer valor que coincide.
LET|LET|f|3|253|m|L|nombre1;valor1;…;cálculo|Da nombre a valores para usarlos en el cálculo.
LAMBDA|LAMBDA|f|1|254|m|L|[parámetro1];…;cálculo|Función propia, con sus parámetros y lo que calcula.
ISBLANK|ESBLANCO|-|1|1|e|I|valor|VERDADERO si está vacía.
ISERROR|ESERROR|-|1|1|e|I|valor|VERDADERO si es un error.
ISERR|ESERR|-|1|1|e|I|valor|VERDADERO si es un error que no es #N/D.
ISNA|ESNOD|-|1|1|e|I|valor|VERDADERO si es #N/D.
ISNUMBER|ESNUMERO|-|1|1|e|I|valor|VERDADERO si es un número.
ISTEXT|ESTEXTO|-|1|1|e|I|valor|VERDADERO si es un texto.
ISNONTEXT|ESNOTEXTO|-|1|1|e|I|valor|VERDADERO si no es un texto.
ISLOGICAL|ESLOGICO|-|1|1|e|I|valor|VERDADERO si es VERDADERO o FALSO.
ISREF|ESREF|-|1|1|r|I|valor|VERDADERO si es una referencia.
ISFORMULA|ESFORMULA|f|1|1|r|I|ref|VERDADERO si la celda tiene una fórmula.
ISEVEN|ES.PAR|-|1|1|e|I|número|VERDADERO si es par.
ISODD|ES.IMPAR|-|1|1|e|I|número|VERDADERO si es impar.
NA|NOD|-|0|0|e|I||El error #N/D.
N|N|-|1|1|e|I|valor|El valor como número.
TYPE|TIPO|-|1|1|r|I|valor|Tipo de valor: 1 número, 2 texto, 4 lógico, 16 error, 64 matriz.
ERROR.TYPE|TIPO.DE.ERROR|-|1|1|e|I|valor_de_error|Número del error.
CELL|CELDA|-|1|2|r|I|tipo_de_info;[ref]|Dato de una celda: \"fila\", \"columna\", \"direccion\", \"contenido\"…
SHEET|HOJA|f|0|1|r|I|[valor]|Número de la hoja.
SHEETS|HOJAS|f|0|1|r|I|[ref]|Número de hojas.
PMT|PAGO|-|3|5|e|$|tasa;nper;va;[vf];[tipo]|Cuota de un préstamo.
IPMT|PAGOINT|-|4|6|e|$|tasa;período;nper;va;[vf];[tipo]|Intereses de una cuota.
PPMT|PAGOPRIN|-|4|6|e|$|tasa;período;nper;va;[vf];[tipo]|Capital de una cuota.
CUMIPMT|PAGO.INT.ENTRE|-|6|6|e|$|tasa;nper;va;período_inicial;período_final;tipo|Intereses pagados entre dos períodos.
CUMPRINC|PAGO.PRINC.ENTRE|-|6|6|e|$|tasa;nper;va;período_inicial;período_final;tipo|Capital pagado entre dos períodos.
ISPMT|INT.PAGO.DIR|-|4|4|e|$|tasa;período;nper;va|Intereses de un período con amortización constante.
FV|VF|-|3|5|e|$|tasa;nper;pago;[va];[tipo]|Valor futuro de una inversión.
PV|VA|-|3|5|e|$|tasa;nper;pago;[vf];[tipo]|Valor actual de una inversión.
NPER|NPER|-|3|5|e|$|tasa;pago;va;[vf];[tipo]|Número de pagos.
RATE|TASA|-|3|6|e|$|nper;pago;va;[vf];[tipo];[estimar]|Tipo de interés por período.
NPV|VNA|-|2|255|r|$|tasa;valor1;[valor2];…|Valor neto actual de unos pagos periódicos.
IRR|TIR|-|1|2|1|$|valores;[estimar]|Tasa interna de retorno.
MIRR|TIRM|-|3|3|1|$|valores;tasa_financiamiento;tasa_reinversión|Tasa interna de retorno modificada.
XNPV|VNA.NO.PER|-|3|3|r|$|tasa;valores;fechas|Valor neto actual de pagos en fechas cualesquiera.
XIRR|TIR.NO.PER|-|2|3|r|$|valores;fechas;[estimar]|Tasa interna de retorno de pagos en fechas cualesquiera.
EFFECT|INT.EFECTIVO|-|2|2|e|$|int_nominal;núm_per_año|Interés efectivo anual.
NOMINAL|TASA.NOMINAL|-|2|2|e|$|tasa_efectiva;núm_per_año|Interés nominal anual.
PDURATION|P.DURACION|f|3|3|e|$|tasa;va;vf|Períodos para llegar a un valor.
RRI|RRI|f|3|3|e|$|nper;va;vf|Interés equivalente al crecimiento de una inversión.
FVSCHEDULE|VF.PLAN|-|2|2|r|$|capital;plan|Valor futuro con tipos de interés variables.
SLN|SLN|-|3|3|e|$|costo;valor_residual;vida|Amortización lineal.
SYD|SYD|-|4|4|e|$|costo;valor_residual;vida;período|Amortización por suma de dígitos.
DB|DB|-|4|5|e|$|costo;valor_residual;vida;período;[mes]|Amortización por saldo fijo.
DDB|DDB|-|4|5|e|$|costo;valor_residual;vida;período;[factor]|Amortización por doble saldo decreciente.
VDB|DVS|-|5|7|e|$|costo;valor_residual;vida;período_inicial;período_final;[factor];[sin_cambios]|Amortización por saldo decreciente entre dos períodos.
DSUM|BDSUMA|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Suma de un campo en las filas que cumplen los criterios.
DCOUNT|BDCONTAR|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Cuenta los números de un campo en las filas que cumplen los criterios.
DCOUNTA|BDCONTARA|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Cuenta lo que no está vacío en las filas que cumplen los criterios.
DAVERAGE|BDPROMEDIO|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Media de un campo en las filas que cumplen los criterios.
DMAX|BDMAX|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|El mayor de un campo en las filas que cumplen los criterios.
DMIN|BDMIN|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|El menor de un campo en las filas que cumplen los criterios.
DGET|BDEXTRAER|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|El único valor de un campo que cumple los criterios.
CONVERT|CONVERTIR|-|3|3|e|G|número;de_unidad;a_unidad|Cambia de unidad de medida.
DEC2BIN|DEC.A.BIN|-|1|2|e|G|número;[caracteres]|Decimal a binario.
BIN2DEC|BIN.A.DEC|-|1|1|e|G|número|Binario a decimal.
DEC2HEX|DEC.A.HEX|-|1|2|e|G|número;[caracteres]|Decimal a hexadecimal.
HEX2DEC|HEX.A.DEC|-|1|1|e|G|número|Hexadecimal a decimal.
DEC2OCT|DEC.A.OCT|-|1|2|e|G|número;[caracteres]|Decimal a octal.
OCT2DEC|OCT.A.DEC|-|1|1|e|G|número|Octal a decimal.
ACOTH|ACOTH|f|1|1|e|M|número|Cotangente hiperbólica inversa.
CSCH|CSCH|f|1|1|e|M|número|Cosecante hiperbólica.
SECH|SECH|f|1|1|e|M|número|Secante hiperbólica.
ROUNDSIG|REDONDEAR.PRECISION|l|2|2|e|M|número;cifras|Redondea a las cifras significativas indicadas.
SERIESSUM|SUMA.SERIES|-|4|4|r|M|x;n;m;coeficientes|Suma de una serie de potencias.
MDETERM|MDETERM|-|1|1|m|M|matriz|Determinante de una matriz.
MINVERSE|MINVERSA|-|1|1|m|M|matriz|Matriz inversa.
MMULT|MMULT|-|2|2|m|M|matriz1;matriz2|Producto de dos matrices.
MUNIT|MUNITARIA|f|1|1|e|M|dimensión|Matriz identidad del tamaño indicado.
RAND.NV|ALEATORIO.NV|l|0|0|e|M||Número al azar entre 0 y 1 que no cambia al recalcular.
RANDBETWEEN.NV|ALEATORIO.ENTRE.NV|l|2|2|e|M|inferior;superior|Entero al azar entre dos números que no cambia al recalcular.
RAWSUBTRACT|RESTA.BRUTO|l|2|255|e|M|minuendo;sustraendo1;[sustraendo2];…|Resta sin quitar el ruido del redondeo.
PERCENTOF|PORCENTAJEDE|f|2|2|m|M|subconjunto;todo|Qué parte del total suma un subconjunto.
COLOR|COLOR|l|3|4|e|M|rojo;verde;azul;[alfa]|Número de un color según sus componentes.
BETA.DIST|DISTR.BETA.N|f|4|6|e|E|x;alfa;beta;acumulado;[A];[B]|Distribución beta.
BETA.INV|INV.BETA.N|f|3|5|e|E|probabilidad;alfa;beta;[A];[B]|Inversa de la distribución beta acumulada.
BETADIST|DISTR.BETA|-|3|6|e|E|x;alfa;beta;[A];[B];[acumulado]|Distribución beta acumulada.
BETAINV|DISTR.BETA.INV|-|3|5|e|E|probabilidad;alfa;beta;[A];[B]|Inversa de la distribución beta acumulada.
BINOM.DIST.RANGE|DISTR.BINOM.SERIE|f|3|4|e|E|ensayos;prob_éxito;núm_éxito;[núm_éxito2]|Probabilidad de que los aciertos estén en un intervalo.
BINOM.INV|INV.BINOM|f|3|3|e|E|ensayos;prob_éxito;alfa|Menor número de aciertos cuya probabilidad acumulada llega al criterio.
CRITBINOM|BINOM.CRIT|-|3|3|e|E|ensayos;prob_éxito;alfa|Menor número de aciertos cuya probabilidad acumulada llega al criterio.
CHIDIST|DISTR.CHI|-|2|2|e|E|x;grados_de_libertad|Cola derecha de la distribución chi cuadrado.
CHIINV|PRUEBA.CHI.INV|-|2|2|e|E|probabilidad;grados_de_libertad|Inversa de la cola derecha de la distribución chi cuadrado.
CHISQ.DIST|DISTR.CHICUAD|f|3|3|e|E|x;grados_de_libertad;acumulado|Distribución chi cuadrado.
CHISQ.DIST.RT|DISTR.CHICUAD.CD|f|2|2|e|E|x;grados_de_libertad|Cola derecha de la distribución chi cuadrado.
CHISQ.INV|INV.CHICUAD|f|2|2|e|E|probabilidad;grados_de_libertad|Inversa de la distribución chi cuadrado.
CHISQ.INV.RT|INV.CHICUAD.CD|f|2|2|e|E|probabilidad;grados_de_libertad|Inversa de la cola derecha de la distribución chi cuadrado.
CHISQ.TEST|PRUEBA.CHICUAD|f|2|2|m|E|rango_actual;rango_esperado|Prueba de independencia chi cuadrado.
CHISQDIST|CHISQDIST|-|2|3|e|E|x;grados_de_libertad;[acumulado]|Distribución chi cuadrado.
CHISQINV|CHISQINV|-|2|2|e|E|probabilidad;grados_de_libertad|Inversa de la distribución chi cuadrado.
CHITEST|PRUEBA.CHI|-|2|2|m|E|rango_actual;rango_esperado|Prueba de independencia chi cuadrado.
CONFIDENCE.T|INTERVALO.CONFIANZA.T|f|3|3|e|E|alfa;desv_estándar;tamaño|Intervalo de confianza de la media con la distribución t.
F.DIST|DIST.F|f|3|4|e|E|x;grados_de_libertad1;grados_de_libertad2;[acumulado]|Distribución F.
F.DIST.RT|DISTR.F.CD|f|3|3|e|E|x;grados_de_libertad1;grados_de_libertad2|Cola derecha de la distribución F.
F.INV|F.INV|f|3|3|e|E|probabilidad;grados_de_libertad1;grados_de_libertad2|Inversa de la distribución F.
F.INV.RT|INV.F.CD|f|3|3|e|E|probabilidad;grados_de_libertad1;grados_de_libertad2|Inversa de la cola derecha de la distribución F.
F.TEST|PRUEBA.F.N|f|2|2|m|E|matriz1;matriz2|Probabilidad de que dos muestras tengan la misma varianza.
FDIST|DISTR.F|-|3|3|e|E|x;grados_de_libertad1;grados_de_libertad2|Cola derecha de la distribución F.
FINV|DISTR.F.INV|-|3|3|e|E|probabilidad;grados_de_libertad1;grados_de_libertad2|Inversa de la cola derecha de la distribución F.
FTEST|PRUEBA.F|-|2|2|m|E|matriz1;matriz2|Probabilidad de que dos muestras tengan la misma varianza.
FISHER|FISHER|-|1|1|e|E|x|Transformación de Fisher.
FISHERINV|PRUEBA.FISHER.INV|-|1|1|e|E|y|Inversa de la transformación de Fisher.
FORECAST.ETS|PRONOSTICO.ETS.SUM|f|3|6|m|E|fecha_objetivo;valores;escala_de_tiempo;[estacionalidad];[completar_datos];[agregación]|Valor futuro por suavizado exponencial, con tendencia y estaciones.
FORECAST.ETS.CONFINT|PRONOSTICO.ETS.PI.SUM|f|3|7|m|E|fecha_objetivo;valores;escala_de_tiempo;[nivel_confianza];[estacionalidad];[completar_datos];[agregación]|Margen de confianza de un valor futuro por suavizado exponencial.
FORECAST.ETS.SEASONALITY|PRONOSTICO.ETS.ESTACIONALIDAD|f|2|4|m|E|valores;escala_de_tiempo;[completar_datos];[agregación]|Longitud del patrón que se repite en los datos.
FORECAST.ETS.STAT|PRONOSTICO.ETS.ESTADISTICA.SUM|f|3|6|m|E|valores;escala_de_tiempo;tipo_de_estadística;[estacionalidad];[completar_datos];[agregación]|Constantes y errores del suavizado exponencial.
FORECAST.ETS.MULT|PRONOSTICO.ETS.MULT|l|3|6|m|E|fecha_objetivo;valores;escala_de_tiempo;[estacionalidad];[completar_datos];[agregación]|Como PRONOSTICO.ETS.SUM, con estaciones que multiplican en vez de sumar.
FORECAST.ETS.PI.MULT|PRONOSTICO.ETS.PI.MULT|l|3|7|m|E|fecha_objetivo;valores;escala_de_tiempo;[nivel_confianza];[estacionalidad];[completar_datos];[agregación]|Margen de confianza con estaciones que multiplican.
FORECAST.ETS.STAT.MULT|PRONOSTICO.ETS.ESTADISTICA.MULT|l|3|6|m|E|valores;escala_de_tiempo;tipo_de_estadística;[estacionalidad];[completar_datos];[agregación]|Constantes y errores con estaciones que multiplican.
FOURIER|FOURIER|l|2|5|m|E|matriz;agrupada_por_columnas;[inversa];[polar];[magnitud_mínima]|Transformada discreta de Fourier.
GAMMA|GAMMA|f|1|1|e|E|número|Función gamma.
GAMMA.DIST|DISTR.GAMMA.N|f|4|4|e|E|x;alfa;beta;acumulado|Distribución gamma.
GAMMA.INV|INV.GAMMA|f|3|3|e|E|probabilidad;alfa;beta|Inversa de la distribución gamma acumulada.
GAMMADIST|DISTR.GAMMA|-|3|4|e|E|x;alfa;beta;[acumulado]|Distribución gamma.
GAMMAINV|DISTR.GAMMA.INV|-|3|3|e|E|probabilidad;alfa;beta|Inversa de la distribución gamma acumulada.
GAMMALN|GAMMA.LN|-|1|1|e|E|x|Logaritmo natural de la función gamma.
GAMMALN.PRECISE|GAMMA.LN.EXACTO|f|1|1|e|E|x|Logaritmo natural de la función gamma.
GAUSS|GAUSS|f|1|1|e|E|z|Probabilidad de estar entre la media y z desviaciones.
GROWTH|CRECIMIENTO|-|1|4|m|E|conocido_y;[conocido_x];[nueva_matriz_x];[constante]|Valores de una tendencia exponencial.
HYPGEOM.DIST|DISTR.HIPERGEOM.N|f|5|5|e|E|muestra_éxito;núm_de_muestra;población_éxito;núm_de_población;acumulado|Distribución hipergeométrica.
HYPGEOMDIST|DISTR.HIPERGEOM|-|4|5|e|E|muestra_éxito;núm_de_muestra;población_éxito;núm_de_población;[acumulado]|Distribución hipergeométrica.
LINEST|ESTIMACION.LINEAL|-|1|4|m|E|conocido_y;[conocido_x];[constante];[estadística]|Recta o plano que mejor se ajusta a los datos.
LOGEST|ESTIMACION.LOGARITMICA|-|1|4|m|E|conocido_y;[conocido_x];[constante];[estadística]|Curva exponencial que mejor se ajusta a los datos.
LOGINV|INV.LOG|-|1|3|e|E|probabilidad;[media];[desv_estándar]|Inversa de la distribución logarítmico-normal.
LOGNORM.DIST|DISTR.LOGNORM|f|4|4|e|E|x;media;desv_estándar;acumulado|Distribución logarítmico-normal.
LOGNORM.INV|INV.LOGNORM|f|3|3|e|E|probabilidad;media;desv_estándar|Inversa de la distribución logarítmico-normal.
LOGNORMDIST|DISTR.LOG.NORM|-|1|4|e|E|x;[media];[desv_estándar];[acumulado]|Distribución logarítmico-normal acumulada.
NEGBINOM.DIST|NEGBINOM.DIST|f|4|4|e|E|núm_fracasos;núm_éxitos;prob_éxito;acumulado|Distribución binomial negativa.
NEGBINOMDIST|NEGBINOMDIST|-|3|3|e|E|núm_fracasos;núm_éxitos;prob_éxito|Distribución binomial negativa.
PHI|FI|f|1|1|e|E|x|Densidad de la distribución normal estándar.
PROB|PROBABILIDAD|-|3|4|m|E|rango_x;rango_probabilidad;límite_inf;[límite_sup]|Probabilidad de que un valor esté entre dos límites.
SKEW.P|COEFICIENTE.ASIMETRIA.P|f|1|255|r|E|número1;[número2];…|Asimetría de toda la población.
T.DIST|DISTR.T.N|f|3|3|e|E|x;grados_de_libertad;acumulado|Distribución t de Student.
T.DIST.2T|DISTR.T.2C|f|2|2|e|E|x;grados_de_libertad|Las dos colas de la distribución t de Student.
T.DIST.RT|DISTR.T.CD|f|2|2|e|E|x;grados_de_libertad|Cola derecha de la distribución t de Student.
T.INV|INV.T|f|2|2|e|E|probabilidad;grados_de_libertad|Inversa de la distribución t de Student.
T.INV.2T|INV.T.2C|f|2|2|e|E|probabilidad;grados_de_libertad|Inversa de las dos colas de la distribución t de Student.
T.TEST|PRUEBA.T.N|f|4|4|m|E|matriz1;matriz2;colas;tipo|Probabilidad de que dos muestras tengan la misma media.
TDIST|DISTR.T|-|3|3|e|E|x;grados_de_libertad;colas|Una o las dos colas de la distribución t de Student.
TINV|DISTR.T.INV|-|2|2|e|E|probabilidad;grados_de_libertad|Inversa de las dos colas de la distribución t de Student.
TTEST|PRUEBA.T|-|4|4|m|E|matriz1;matriz2;colas;tipo|Probabilidad de que dos muestras tengan la misma media.
WEIBULL|DIST.WEIBULL|-|4|4|e|E|x;alfa;beta;acumulado|Distribución de Weibull.
WEIBULL.DIST|DISTR.WEIBULL|f|4|4|e|E|x;alfa;beta;acumulado|Distribución de Weibull.
Z.TEST|PRUEBA.Z.N|f|2|3|m|E|matriz;x;[sigma]|Probabilidad de una media mayor que la de la muestra.
ZTEST|PRUEBA.Z|-|2|3|m|E|matriz;x;[sigma]|Probabilidad de una media mayor que la de la muestra.
EXPAND|EXPANDIR|f|1|4|m|B|matriz;[filas];[columnas];[rellenar_con]|Amplía una matriz hasta el tamaño indicado.
WRAPCOLS|AJUSTARCOLS|f|2|3|m|B|vector;núm_por_columna;[rellenar_con]|Reparte una fila o columna en varias columnas.
WRAPROWS|AJUSTARFILAS|f|2|3|m|B|vector;núm_por_fila;[rellenar_con]|Reparte una fila o columna en varias filas.
TRIMRANGE|RECORTARRANGO|f|1|3|m|B|rango;[recortar_filas];[recortar_columnas]|Quita las filas y columnas vacías de los bordes.
ASC|ASC|-|1|1|e|T|texto|Pasa los caracteres anchos asiáticos a ancho normal.
JIS|JIS|-|1|1|e|T|texto|Pasa los caracteres a los anchos asiáticos.
ARRAYTOTEXT|MATRIZATEXTO|f|1|2|m|T|matriz;[formato]|Los valores de una matriz en un texto.
BAHTTEXT|TEXTOBAHT|-|1|1|e|T|número|Un importe en baht escrito en tailandés.
ENCODEURL|URLCODIF|f|1|1|e|T|texto|Texto preparado para una dirección web.
FINDB|ENCONTRARB|-|2|3|e|T|texto_buscado;dentro_del_texto;[núm_inicial]|Como ENCONTRAR, contando los caracteres asiáticos como dos.
SEARCHB|HALLARB|-|2|3|e|T|texto_buscado;dentro_del_texto;[núm_inicial]|Como HALLAR, contando los caracteres asiáticos como dos.
LEFTB|IZQUIERDAB|-|1|2|e|T|texto;[núm_bytes]|Como IZQUIERDA, contando los caracteres asiáticos como dos.
RIGHTB|DERECHAB|-|1|2|e|T|texto;[núm_bytes]|Como DERECHA, contando los caracteres asiáticos como dos.
MIDB|EXTRAEB|-|3|3|e|T|texto;posición_inicial;núm_bytes|Como EXTRAE, contando los caracteres asiáticos como dos.
LENB|LARGOB|-|1|1|e|T|texto|Como LARGO, contando los caracteres asiáticos como dos.
REPLACEB|REEMPLAZARB|-|4|4|e|T|texto_original;núm_inicial;núm_bytes;texto_nuevo|Como REEMPLAZAR, contando los caracteres asiáticos como dos.
REGEX|EXP.REG|l|2|4|e|T|texto;expresión;[reemplazo];[indicadores_u_ocurrencia]|Busca o reemplaza con una expresión regular.
REGEXTEST|REGEXTEST|f|2|3|e|T|texto;patrón;[ignora_mayúsculas]|Dice si algo del texto coincide con una expresión regular.
REGEXEXTRACT|REGEXEXTRACT|f|2|4|e|T|texto;patrón;[modo];[ignora_mayúsculas]|Lo que coincide con una expresión regular.
REGEXREPLACE|REGEXREPLACE|f|3|5|e|T|texto;patrón;reemplazo;[ocurrencia];[ignora_mayúsculas]|Cambia lo que coincide con una expresión regular.
ROT13|ROT13|-|1|1|e|T|texto|Cambia cada letra por la que está trece puestos después.
DAYSINMONTH|DIASENMES|-|1|1|e|F|fecha|Días que tiene el mes de una fecha.
DAYSINYEAR|DIASENAÑO|-|1|1|e|F|fecha|Días que tiene el año de una fecha.
EASTERSUNDAY|DOMINGOPASCUA|o|1|1|e|F|año|Fecha del domingo de Pascua.
ISLEAPYEAR|ESAÑOBISIESTO|-|1|1|e|F|fecha|1 si el año de la fecha es bisiesto y 0 si no.
MONTHS|MESES|-|3|3|e|F|fecha_inicial;fecha_final;tipo|Meses entre dos fechas.
WEEKS|SEMANAS|-|3|3|e|F|fecha_inicial;fecha_final;tipo|Semanas entre dos fechas.
YEARS|AÑOS|-|3|3|e|F|fecha_inicial;fecha_final;tipo|Años entre dos fechas.
WEEKSINYEAR|SEMANASENAÑO|-|1|1|e|F|fecha|Semanas que tiene el año de una fecha.
MAP|MAP|f|2|255|m|L|matriz1;[matriz2];…;función|Aplica una función a cada valor.
REDUCE|REDUCE|f|3|3|m|L|valor_inicial;matriz;función|Reduce una matriz a un valor, acumulando con una función.
SCAN|SCAN|f|3|3|m|L|valor_inicial;matriz;función|Como REDUCE, con todos los valores intermedios.
BYROW|BYROW|f|2|2|m|L|matriz;función|Aplica una función a cada fila.
BYCOL|BYCOL|f|2|2|m|L|matriz;función|Aplica una función a cada columna.
MAKEARRAY|MAKEARRAY|f|3|3|m|L|filas;columnas;función|Matriz calculada con una función de la fila y la columna.
ISOMITTED|ISOMITTED|f|1|1|r|I|argumento|Dice si falta un argumento opcional de LAMBDA.
ERRORTYPE|TIPO.DE.ERROR.OOO|o|1|1|r|I|referencia|Número interno del error de una celda.
INFO|INFO|-|1|1|e|I|tipo|Información del programa y del sistema.
WEBSERVICE|SERVICIOWEB|f|1|1|x|I|url|Datos de una dirección web.
FILTERXML|XMLFILTRO|f|2|2|x|I|xml;xpath|Datos de un texto XML.
ACCRINT|INT.ACUM|-|6|8|e|$|emisión;primer_interés;liquidación;tasa;par;frecuencia;[base];[método_calc]|Interés acumulado de un valor con pagos periódicos.
ACCRINTM|INT.ACUM.V|-|3|5|e|$|emisión;liquidación;tasa;[par];[base]|Interés acumulado de un valor que paga al vencer.
AMORDEGRC|AMORTIZ.PROGRE|-|6|7|e|$|costo;fecha_compra;primer_período;valor_residual;período;tasa;[base]|Amortización decreciente del sistema francés.
AMORLINC|AMORTIZ.LIN|-|6|7|e|$|costo;fecha_compra;primer_período;valor_residual;período;tasa;[base]|Amortización lineal del sistema francés.
COUPDAYBS|CUPON.DIAS.L1|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Días del período del cupón antes de la liquidación.
COUPDAYS|CUPON.DIAS|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Días del período del cupón en que cae la liquidación.
COUPDAYSNC|CUPON.DIAS.L2|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Días desde la liquidación hasta el siguiente cupón.
COUPNCD|CUPON.FECHA.L2|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Fecha del siguiente cupón tras la liquidación.
COUPNUM|CUPON.NUM|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Cupones que quedan por pagar.
COUPPCD|CUPON.FECHA.L1|-|3|4|e|$|liquidación;vencimiento;frecuencia;[base]|Fecha del cupón anterior a la liquidación.
DISC|TASA.DESC|-|4|5|e|$|liquidación;vencimiento;precio;rescate;[base]|Tasa de descuento de un valor.
DOLLARDE|MONEDA.DEC|-|2|2|e|$|dólar_fraccional;fracción|Precio en fracciones, como decimal.
DOLLARFR|MONEDA.FRAC|-|2|2|e|$|dólar_decimal;fracción|Precio decimal, en fracciones.
DURATION|DURACION|-|5|6|e|$|liquidación;vencimiento;cupón;rendimiento;frecuencia;[base]|Duración de Macaulay de un bono, en años.
MDURATION|DURACION.MODIF|-|5|6|e|$|liquidación;vencimiento;cupón;rendimiento;frecuencia;[base]|Duración modificada de un bono.
INTRATE|TASA.INT|-|4|5|e|$|liquidación;vencimiento;inversión;rescate;[base]|Tasa de interés de un valor invertido por completo.
ODDFPRICE|PRECIO.PER.IRREGULAR.1|-|8|9|e|$|liquidación;vencimiento;emisión;primer_cupón;tasa;rendimiento;rescate;frecuencia;[base]|Precio de un bono cuyo primer período es irregular.
ODDFYIELD|RENDTO.PER.IRREGULAR.1|-|8|9|e|$|liquidación;vencimiento;emisión;primer_cupón;tasa;precio;rescate;frecuencia;[base]|Rendimiento de un bono cuyo primer período es irregular.
ODDLPRICE|PRECIO.PER.IRREGULAR.2|-|7|8|e|$|liquidación;vencimiento;último_interés;tasa;rendimiento;rescate;frecuencia;[base]|Precio de un bono cuyo último período es irregular.
ODDLYIELD|RENDTO.PER.IRREGULAR.2|-|7|8|e|$|liquidación;vencimiento;último_interés;tasa;precio;rescate;frecuencia;[base]|Rendimiento de un bono cuyo último período es irregular.
PRICE|PRECIO|-|6|7|e|$|liquidación;vencimiento;tasa;rendimiento;rescate;frecuencia;[base]|Precio de un bono por cada 100 de valor nominal.
PRICEDISC|PRECIO.DESCUENTO|-|4|5|e|$|liquidación;vencimiento;descuento;rescate;[base]|Precio de un valor con descuento.
PRICEMAT|PRECIO.VENCIMIENTO|-|5|6|e|$|liquidación;vencimiento;emisión;tasa;rendimiento;[base]|Precio de un valor que paga el interés al vencer.
RECEIVED|CANTIDAD.RECIBIDA|-|4|5|e|$|liquidación;vencimiento;inversión;descuento;[base]|Lo que se recibe al vencer un valor invertido por completo.
TBILLEQ|LETRA.DE.TES.EQV.A.BONO|-|3|3|e|$|liquidación;vencimiento;descuento|Rendimiento de una letra del Tesoro como si fuera un bono.
TBILLPRICE|LETRA.DE.TES.PRECIO|-|3|3|e|$|liquidación;vencimiento;descuento|Precio de una letra del Tesoro.
TBILLYIELD|LETRA.DE.TES.RENDTO|-|3|3|e|$|liquidación;vencimiento;precio|Rendimiento de una letra del Tesoro.
YIELD|RENDTO|-|6|7|e|$|liquidación;vencimiento;tasa;precio;rescate;frecuencia;[base]|Rendimiento de un bono con pagos periódicos.
YIELDDISC|RENDTO.DESC|-|4|5|e|$|liquidación;vencimiento;precio;rescate;[base]|Rendimiento anual de un valor con descuento.
YIELDMAT|RENDTO.VENCTO|-|5|6|e|$|liquidación;vencimiento;emisión;tasa;precio;[base]|Rendimiento anual de un valor que paga el interés al vencer.
DPRODUCT|BDPRODUCTO|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Multiplica los valores de las filas que cumplen los criterios.
DSTDEV|BDDESVEST|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Desviación típica de una muestra de las filas que cumplen los criterios.
DSTDEVP|BDDESVESTP|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Desviación típica de todas las filas que cumplen los criterios.
DVAR|BDVAR|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Varianza de una muestra de las filas que cumplen los criterios.
DVARP|BDVARP|-|3|3|r|D|base_de_datos;nombre_de_campo;criterios|Varianza de todas las filas que cumplen los criterios.
BESSELI|BESSELI|-|2|2|e|G|x;n|Función de Bessel modificada In(x).
BESSELJ|BESSELJ|-|2|2|e|G|x;n|Función de Bessel Jn(x).
BESSELK|BESSELK|-|2|2|e|G|x;n|Función de Bessel modificada Kn(x).
BESSELY|BESSELY|-|2|2|e|G|x;n|Función de Bessel Yn(x).
BIN2HEX|BIN.A.HEX|-|1|2|e|G|número;[cifras]|De binario a hexadecimal.
BIN2OCT|BIN.A.OCT|-|1|2|e|G|número;[cifras]|De binario a octal.
HEX2BIN|HEX.A.BIN|-|1|2|e|G|número;[cifras]|De hexadecimal a binario.
HEX2OCT|HEX.A.OCT|-|1|2|e|G|número;[cifras]|De hexadecimal a octal.
OCT2BIN|OCT.A.BIN|-|1|2|e|G|número;[cifras]|De octal a binario.
OCT2HEX|OCT.A.HEX|-|1|2|e|G|número;[cifras]|De octal a hexadecimal.
BITAND|BIT.Y|f|2|2|e|G|número1;número2|Y bit a bit.
BITOR|BIT.O|f|2|2|e|G|número1;número2|O bit a bit.
BITXOR|BIT.XO|f|2|2|e|G|número1;número2|O exclusivo bit a bit.
BITLSHIFT|BIT.DESPLIZQDA|f|2|2|e|G|número;desplazamiento|Desplaza los bits a la izquierda.
BITRSHIFT|BIT.DESPLDCHA|f|2|2|e|G|número;desplazamiento|Desplaza los bits a la derecha.
COMPLEX|COMPLEJO|-|2|3|e|G|núm_real;i_núm;[sufijo]|Número complejo a partir de sus dos partes.
DELTA|DELTA|-|1|2|e|G|número1;[número2]|1 si los dos números son iguales y 0 si no.
GESTEP|MAYOR.O.IGUAL|-|1|2|e|G|número;[paso]|1 si el número llega al umbral y 0 si no.
ERF|FUN.ERROR|-|1|2|e|G|límite_inferior;[límite_superior]|Función de error entre dos límites.
ERF.PRECISE|FUN.ERROR.EXACTO|f|1|1|e|G|x|Función de error entre cero y el límite.
ERFC|FUN.ERROR.COMPL|-|1|1|e|G|x|Función de error complementaria.
ERFC.PRECISE|FUN.ERROR.COMPL.EXACTO|f|1|1|e|G|x|Función de error complementaria.
EUROCONVERT|EUROCONVERT|-|3|5|e|G|número;origen;destino;[precisión_total];[precisión_triangulación]|Cambia entre el euro y las monedas que sustituyó.
IMABS|IM.ABS|-|1|1|e|G|inúmero|Módulo de un número complejo.
IMAGINARY|IMAGINARIO|-|1|1|e|G|inúmero|Parte imaginaria de un número complejo.
IMARGUMENT|IM.ANGULO|-|1|1|e|G|inúmero|Ángulo de un número complejo, en radianes.
IMCONJUGATE|IM.CONJUGADA|-|1|1|e|G|inúmero|Conjugado de un número complejo.
IMCOS|IM.COS|-|1|1|e|G|inúmero|Coseno de un número complejo.
IMCOSH|IM.COSH|f|1|1|e|G|inúmero|Coseno hiperbólico de un número complejo.
IMCOT|IM.COT|f|1|1|e|G|inúmero|Cotangente de un número complejo.
IMCSC|IM.CSC|f|1|1|e|G|inúmero|Cosecante de un número complejo.
IMCSCH|IM.CSCH|f|1|1|e|G|inúmero|Cosecante hiperbólica de un número complejo.
IMDIV|IM.DIV|-|2|2|e|G|inúmero1;inúmero2|Cociente de dos números complejos.
IMEXP|IM.EXP|-|1|1|e|G|inúmero|e elevado a un número complejo.
IMLN|IM.LN|-|1|1|e|G|inúmero|Logaritmo natural de un número complejo.
IMLOG10|IM.LOG10|-|1|1|e|G|inúmero|Logaritmo en base 10 de un número complejo.
IMLOG2|IM.LOG2|-|1|1|e|G|inúmero|Logaritmo en base 2 de un número complejo.
IMPOWER|IM.POT|-|2|2|e|G|inúmero;número|Un número complejo elevado a otro real.
IMPRODUCT|IM.PRODUCT|-|1|255|r|G|inúmero1;[inúmero2];…|Producto de números complejos.
IMREAL|IM.REAL|-|1|1|e|G|inúmero|Parte real de un número complejo.
IMSEC|IM.SEC|f|1|1|e|G|inúmero|Secante de un número complejo.
IMSECH|IM.SECH|f|1|1|e|G|inúmero|Secante hiperbólica de un número complejo.
IMSIN|IM.SENO|-|1|1|e|G|inúmero|Seno de un número complejo.
IMSINH|IM.SENOH|f|1|1|e|G|inúmero|Seno hiperbólico de un número complejo.
IMSQRT|IM.RAIZ2|-|1|1|e|G|inúmero|Raíz cuadrada de un número complejo.
IMSUB|IM.SUSTR|-|2|2|e|G|inúmero1;inúmero2|Diferencia de dos números complejos.
IMSUM|IM.SUM|-|1|255|r|G|inúmero1;[inúmero2];…|Suma de números complejos.
IMTAN|IM.TAN|f|1|1|e|G|inúmero|Tangente de un número complejo.";

/// A function of the catalog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Function {
    /// Place in the table, for the per-language name tables.
    id: usize,
    pub english: &'static str,
    pub es_name: &'static str,
    /// What goes in front in the file: `_xlfn.` in those from Excel 2010 onwards.
    pub prefix: &'static str,
    pub min: usize,
    pub max: usize,
    pub kind: char,
    pub category: char,
    /// Arguments separated by `;`; optional ones in brackets.
    pub syntax: &'static str,
    pub help: &'static str,
}
impl Function {
    /// It can be computed.
    pub fn calculable(&self) -> bool {
        self.kind != 'x'
    }
    /// Name as the locale writes it: `SUMA`, `SUM`, `SOMME`... or the English one, if those were chosen.
    pub fn name(&self) -> &'static str {
        if english_names() {
            return self.english;
        }
        self.name_in(ooxml::regional::current().language)
    }
    /// Name in that language; the English one where LibreOffice has none.
    pub fn name_in(&self, l: Language) -> &'static str {
        match l {
            Language::En => self.english,
            Language::Es => self.es_name,
            l => local_names(l).names.get(self.id).copied().unwrap_or(self.english),
        }
    }
    /// Arguments separated by `;`, named in that language.
    pub fn syntax_in(&self, l: Language) -> &'static str {
        if l == Language::Es { self.syntax } else { crate::help::texts(self.id, l).0 }
    }
    /// What it does, in that language.
    pub fn help_in(&self, l: Language) -> &'static str {
        if l == Language::Es { self.help } else { crate::help::texts(self.id, l).1 }
    }
    /// Arguments in the language of the locale.
    pub fn local_syntax(&self) -> &'static str {
        self.syntax_in(ooxml::regional::current().language)
    }
    pub fn local_help(&self) -> &'static str {
        self.help_in(ooxml::regional::current().language)
    }
    /// Separate arguments, to show which one is being typed.
    pub fn arguments(&self) -> Vec<&'static str> {
        let s = self.local_syntax();
        if s.is_empty() { vec![] } else { s.split(';').collect() }
    }
    /// Which of the arguments is number `i` (from zero): the repeating ones (`…`) are extended.
    pub fn current_argument(&self, i: usize) -> Option<usize> {
        // The Spanish list decides: every language has the same shape.
        let a: Vec<&str> = if self.syntax.is_empty() { vec![] } else { self.syntax.split(';').collect() };
        if a.is_empty() {
            return None;
        }
        if i < a.len() && a[i] != "…" {
            return Some(i);
        }
        // With «…» the group that starts at the first numbered argument is repeated.
        let k = a.iter().position(|x| *x == "…")?;
        let p = a[..k].iter().position(|x| x.trim_end_matches(']').ends_with('1'))?;
        let root = |x: &str| x.trim_matches(['[', ']']).trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
        // «número1;[número2];…» is a single one that repeats: the last one.
        if a[p..k].iter().all(|x| root(x) == root(a[p])) {
            return Some(k - 1);
        }
        Some(p + (i - p) % (k - p))
    }
}

/// The functions are called in English in formulas whatever the locale is; separators and the rest
/// are still its own. What was typed with the names of the locale is understood just the same.
static ENGLISH: AtomicBool = AtomicBool::new(false);
thread_local! {
    static ENGLISH_HERE: Cell<Option<bool>> = const { Cell::new(None) };
}
pub fn english_names() -> bool {
    ENGLISH_HERE.with(Cell::get).unwrap_or_else(|| ENGLISH.load(Relaxed))
}
/// For the whole process: what the app decides at start and on Preferences.
pub fn set_english_names(on: bool) {
    ENGLISH.store(on, Relaxed);
}
/// Only for this thread (tests run in parallel); `None` follows the process again.
pub fn set_english_for_thread(on: Option<bool>) {
    ENGLISH_HERE.with(|h| h.set(on));
}

struct Index {
    every: Vec<Function>,
    english: HashMap<&'static str, usize>,
    /// In upper case and without accents.
    es_name: HashMap<String, usize>,
}

fn index() -> &'static Index {
    static I: OnceLock<Index> = OnceLock::new();
    I.get_or_init(|| {
        let every: Vec<Function> = TABLE
            .lines()
            .filter_map(|l| {
                let p: Vec<&'static str> = l.split('|').collect();
                let [english, es_name, prefix, min, max, kind, category, syntax, help] = p[..] else { return None };
                Some(Function {
                    id: 0,
                    english,
                    es_name,
                    prefix: match prefix {
                        "f" => "_xlfn.",
                        "w" => "_xlfn._xlws.",
                        "l" => "_xlfn.ORG.LIBREOFFICE.",
                        "o" => "_xlfn.ORG.OPENOFFICE.",
                        _ => "",
                    },
                    min: min.parse().ok()?,
                    max: max.parse().ok()?,
                    kind: kind.chars().next()?,
                    category: category.chars().next()?,
                    syntax,
                    help,
                })
            })
            .enumerate()
            .map(|(id, f)| Function { id, ..f })
            .collect();
        let english = every.iter().enumerate().map(|(i, f)| (f.english, i)).collect();
        let es_name = every.iter().enumerate().map(|(i, f)| (strip_accents(f.es_name), i)).collect();
        Index { every, english, es_name }
    })
}

/// Upper case without accents, so names can be typed either way (`Ñ` stays: AÑO is not ANO).
pub(crate) fn strip_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Á' | 'á' | 'À' | 'à' | 'Â' | 'â' | 'Ä' | 'ä' | 'Ã' | 'ã' => 'A',
            'É' | 'é' | 'È' | 'è' | 'Ê' | 'ê' | 'Ë' | 'ë' => 'E',
            'Í' | 'í' | 'Ì' | 'ì' | 'Î' | 'î' | 'Ï' | 'ï' => 'I',
            'Ó' | 'ó' | 'Ò' | 'ò' | 'Ô' | 'ô' | 'Ö' | 'ö' | 'Õ' | 'õ' => 'O',
            'Ú' | 'ú' | 'Ù' | 'ù' | 'Û' | 'û' | 'Ü' | 'ü' => 'U',
            'Ç' | 'ç' | 'Ć' | 'ć' => 'C',
            'Ą' | 'ą' => 'A',
            'Ę' | 'ę' => 'E',
            'Ł' | 'ł' => 'L',
            'Ń' | 'ń' => 'N',
            'Ś' | 'ś' => 'S',
            'Ź' | 'ź' | 'Ż' | 'ż' => 'Z',
            c => c.to_uppercase().next().unwrap_or(c),
        })
        .collect()
}

/// Function names of one language other than Spanish and English: by table place, and
/// the place by name (upper case, without accents).
struct LocalNames {
    names: Vec<&'static str>,
    by_name: HashMap<String, usize>,
}
/// A table of `names`, that `build.rs` deflates. For what is made of it once and kept.
macro_rules! packed {
    ($f:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/names-", $f, ".z")).as_slice()
    };
}
pub(crate) use packed;
pub(crate) fn unpacked(z: &[u8]) -> &'static str {
    let mut s = String::with_capacity(4 * z.len());
    // It is in the program itself: it cannot be wrong.
    let _ = std::io::Read::read_to_string(&mut flate2::read::DeflateDecoder::new(z), &mut s);
    s.leak()
}

fn local_names(l: Language) -> &'static LocalNames {
    static T: [OnceLock<LocalNames>; 10] = [const { OnceLock::new() }; 10];
    let (k, source) = match l {
        Language::Fr => (0, packed!("fr")),
        Language::De => (1, packed!("de")),
        Language::It => (2, packed!("it")),
        Language::Pt => (3, packed!("pt")),
        Language::PtBr => (4, packed!("pt-BR")),
        Language::Gl => (6, packed!("gl")),
        Language::Eu => (7, packed!("eu")),
        Language::Nl => (8, packed!("nl")),
        Language::Pl => (9, packed!("pl")),
        Language::Ca | Language::Es | Language::En => (5, packed!("ca")),
    };
    T[k].get_or_init(|| {
        let i = index();
        let mut names: Vec<&'static str> = i.every.iter().map(|f| f.english).collect();
        // The third, where there is one: its name in Excel, understood when it is typed.
        let mut others = vec![];
        for l in unpacked(source).lines().filter(|l| !l.starts_with('#')) {
            let mut p = l.split('|');
            if let (Some(k), Some(local)) = (p.next().and_then(|en| i.english.get(en)), p.next()) {
                names[*k] = local;
                others.extend(p.next().map(|n| (strip_accents(n), *k)));
            }
        }
        let mut by_name: HashMap<String, usize> = others.into_iter().collect();
        by_name.extend(names.iter().enumerate().map(|(k, n)| (strip_accents(n), k)));
        LocalNames { names, by_name }
    })
}

/// A function as it is written in a file: `_xlfn.STDEV.S`. Excel does not know the newer ones by their name alone.
pub fn in_file(n: &str) -> String {
    format!("{}{n}", by_en_name(n).map_or("", |f| f.prefix))
}
/// By its name in the file, without prefixes and in upper case.
pub fn by_en_name(n: &str) -> Option<&'static Function> {
    let i = index();
    i.english.get(n).map(|k| &i.every[*k])
}
/// By its Spanish name, with or without accents.
pub fn by_es_name(n: &str) -> Option<&'static Function> {
    let i = index();
    i.es_name.get(&strip_accents(n)).map(|k| &i.every[*k])
}
/// By the name the locale uses (with or without accents), or the file's English name;
/// only English in the English locales.
pub fn by_locale_name(n: &str) -> Option<&'static Function> {
    by_name(n, ooxml::regional::current())
}
/// By its name in any of the languages.
pub(crate) fn in_any_language(n: &str) -> Option<&'static Function> {
    use Language::*;
    let u = strip_accents(n);
    let i = index();
    let of = |l| local_names(l).by_name.get(&u).map(|k| &i.every[*k]);
    by_es_name(&u).or_else(|| [Fr, De, It, Pt, PtBr, Gl, Eu, Nl, Pl, Ca].into_iter().find_map(of))
}
/// [`by_locale_name`] with those conventions.
pub fn by_name(n: &str, cv: &ooxml::regional::Conventions) -> Option<&'static Function> {
    let u = n.to_uppercase();
    let mut u = u.as_str();
    while let Some(r) = ["_XLFN.", "_XLWS.", "ORG.LIBREOFFICE.", "ORG.OPENOFFICE."].iter().find_map(|p| u.strip_prefix(p)) {
        u = r;
    }
    // What is shown in English is read so first: a name may be that of another one in the locale.
    if let Some(f) = by_en_name(u).filter(|_| english_names()) {
        return Some(f);
    }
    match cv.language {
        Language::En => by_en_name(u),
        Language::Es => by_es_name(u).or_else(|| by_en_name(u)),
        l => {
            let i = index();
            let f = local_names(l).by_name.get(&strip_accents(u)).map(|k| &i.every[*k]).or_else(|| by_en_name(u));
            // Those of the other program people know there.
            f.or_else(|| by_es_name(u).filter(|_| matches!(l, Language::Gl | Language::Eu)))
        }
    }
}
/// All of them, in table order.
pub fn every() -> &'static [Function] {
    &index().every
}

/// The most used ones, first in the list of suggestions.
const POPULAR: &[&str] = &[
    "SUM", "IF", "AVERAGE", "COUNT", "COUNTA", "VLOOKUP", "MAX", "MIN", "ROUND", "SUMIF", "COUNTIF", "IFERROR", "AND", "OR", "TODAY", "NOW", "CONCATENATE", "LEFT", "RIGHT", "MID", "LEN",
    "TEXT", "DATE", "YEAR", "MONTH", "DAY", "INDEX", "MATCH", "XLOOKUP", "SUMIFS", "COUNTIFS", "AVERAGEIF", "SUMPRODUCT", "INT", "ABS", "MOD", "TRIM", "UPPER", "LOWER", "SUBSTITUTE",
    "SUBTOTAL", "ROUNDUP", "ROUNDDOWN", "NETWORKDAYS", "WEEKDAY", "EOMONTH", "EDATE", "DATEDIF", "PMT", "RANK", "LARGE", "SMALL", "MEDIAN", "STDEV", "FIND", "SEARCH", "VALUE",
    "HLOOKUP", "OFFSET", "INDIRECT", "ROW", "COLUMN", "ISBLANK", "ISERROR", "ISNUMBER", "NOT", "IFS", "SWITCH", "FILTER", "SORT", "UNIQUE", "TEXTJOIN", "CONCAT", "RAND", "RANDBETWEEN",
];

/// Functions that start with `p` (with or without accents) in the locale's language:
/// the most used first.
pub fn suggestions(p: &str, max: usize) -> Vec<&'static Function> {
    let p = strip_accents(p);
    if p.is_empty() {
        return vec![];
    }
    let l = ooxml::regional::current().language;
    let mut v: Vec<(usize, usize, &'static Function)> = every()
        .iter()
        .enumerate()
        .filter(|(_, f)| f.calculable() && if l == Language::En || english_names() { f.english.starts_with(&p) } else { strip_accents(f.name_in(l)).starts_with(&p) })
        .map(|(i, f)| (POPULAR.iter().position(|x| *x == f.english).unwrap_or(usize::MAX), i, f))
        .collect();
    v.light_sort_by_key(|x| (x.0, x.1));
    v.into_iter().take(max).map(|x| x.2).collect()
}

/// Function inside whose parentheses the end of `t` (what is typed up to the cursor) is,
/// and in which argument, from zero.
pub fn open_call(t: &str) -> Option<(&'static Function, usize)> {
    let sep = ooxml::regional::current().separator;
    let mut stack: Vec<(Option<&'static Function>, usize)> = vec![];
    let (mut quotes, mut sheet, mut braces) = (false, false, 0);
    let mut name = String::new();
    for c in t.chars() {
        if quotes {
            quotes = c != '"';
            continue;
        }
        if sheet {
            sheet = c != '\'';
            continue;
        }
        match c {
            '"' => quotes = true,
            '\'' => sheet = true,
            '{' => braces += 1,
            '}' => braces -= 1,
            '(' => {
                let f = by_locale_name(&name);
                stack.push((f, 0));
                if stack.len() > 200 {
                    return None;
                }
            }
            ')' => {
                stack.pop();
            }
            // `;` always separates arguments too, as in LibreOffice.
            c if (c == sep || c == ';') && braces <= 0 => {
                if let Some(p) = stack.last_mut() {
                    p.1 += 1;
                }
            }
            _ => {}
        }
        // `·`: Catalan names like CEL·LA.
        if c.is_alphanumeric() || matches!(c, '.' | '_' | '·') {
            name.push(c);
        } else {
            name.clear();
        }
    }
    stack.into_iter().rev().find_map(|(f, i)| Some((f?, i)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn well_formed_table() {
        let n = TABLE.lines().count();
        assert_eq!(every().len(), n, "alguna línea no se entiende");
        assert_eq!(index().english.len(), n, "nombre en inglés repetido");
        assert_eq!(index().es_name.len(), n, "nombre en español repetido");
        let mut bad = vec![];
        for f in every() {
            assert!(f.min <= f.max && f.max <= 255, "{}", f.english);
            assert!("erm123x".contains(f.kind), "{}", f.english);
            assert!(f.help.ends_with('.') || f.help.ends_with('…'), "{}", f.english);
            let fixed = f.arguments().iter().filter(|a| !a.starts_with('[')).count();
            if !(fixed == f.min && f.arguments().len() == f.max || f.syntax.contains('…')) {
                bad.push(f.english);
            }
        }
        assert!(bad.is_empty(), "sintaxis que no casa con el número de argumentos: {bad:?}");
    }
    #[test]
    fn current_argument_index() {
        let s = by_es_name("suma").unwrap();
        assert_eq!((s.current_argument(0), s.current_argument(1), s.current_argument(2), s.current_argument(7)), (Some(0), Some(1), Some(1), Some(1)));
        let s = by_es_name("SUMAR.SI.CONJUNTO").unwrap();
        assert_eq!((s.current_argument(0), s.current_argument(2), s.current_argument(3), s.current_argument(4)), (Some(0), Some(2), Some(1), Some(2)));
        let s = by_es_name("si").unwrap();
        assert_eq!(s.current_argument(2), Some(2));
        assert_eq!(by_es_name("año").unwrap().english, "YEAR");
        assert_eq!(by_es_name("indice").unwrap().english, "INDEX");
    }
    #[test]
    fn suggest_and_continue() {
        let n = |p: &str| suggestions(p, 4).iter().map(|f| f.es_name).collect::<Vec<_>>();
        assert_eq!(n("su"), ["SUMA", "SUMAR.SI", "SUMAR.SI.CONJUNTO", "SUMAPRODUCTO"]);
        assert_eq!(n("bus"), ["BUSCARV", "BUSCARX", "BUSCARH", "BUSCAR"]);
        assert_eq!(n("añ"), ["AÑO", "AÑOS"]);
        assert_eq!(n("indi"), ["INDICE", "INDIRECTO"]);
        assert!(n("").is_empty() && n("zzz").is_empty());
        let a = |t: &str| open_call(t).map(|(f, i)| (f.es_name, i));
        assert_eq!(a("=SUMA(A1;"), Some(("SUMA", 1)));
        assert_eq!(a("=SI(A1>0;SUMA(B1:B3);"), Some(("SI", 2)));
        assert_eq!(a("=SI(A1>0;SUMA(B1:B3"), Some(("SUMA", 0)));
        assert_eq!(a("=SI(\"a;(b\";(1"), Some(("SI", 1)));
        assert_eq!(a("=SUMA({1;2};"), Some(("SUMA", 1)));
        assert_eq!(a("=1+2"), None);
        assert_eq!(a("=NADA(1;"), None);
        assert_eq!(a("=año(hoy()"), Some(("AÑO", 0)));
    }
}
