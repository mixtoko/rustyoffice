//! Todas las funciones que conoce Ábaco: nombre en el archivo y en español, argumentos y ayuda.
//! What is shown (name, arguments, help) follows the locale: [`Funcion::nombre`] and company.
use std::collections::HashMap;
use std::sync::OnceLock;

/// English arguments and help, one line per line of `TABLA`: `NAME|syntax|help`.
const TABLA_EN: &str = include_str!("catalogo_en.txt");

/// Una línea por función: inglés|español|prefijo|mín|máx|tipo|categoría|sintaxis|ayuda.
/// Prefijo con que se guarda: `-` ninguno, `f` `_xlfn.`, `w` `_xlfn._xlws.`.
/// Tipo de argumentos: `e` ninguno admite rangos, `r` todos, `m` también operaciones entre
/// rangos, una cifra los primeros; con `x`, Oficina no la calcula.
/// Categoría: M matemáticas, E estadística, B búsqueda, T texto, F fecha, L lógica,
/// I información, $ financieras, D bases de datos, G ingeniería.
const TABLA: &str = "\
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
GETPIVOTDATA|IMPORTARDATOSDINAMICOS|-|2|254|x|B|camp_datos;tabla_dinámica;[campo1];[elemento1];…|Dato de una tabla dinámica.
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
LAMBDA|LAMBDA|f|1|254|x|L|[parámetro1];…;cálculo|Función propia.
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
CONVERT|CONVERTIR|-|3|3|x|G|número;de_unidad;a_unidad|Cambia de unidad de medida.
DEC2BIN|DEC.A.BIN|-|1|2|e|G|número;[caracteres]|Decimal a binario.
BIN2DEC|BIN.A.DEC|-|1|1|e|G|número|Binario a decimal.
DEC2HEX|DEC.A.HEX|-|1|2|e|G|número;[caracteres]|Decimal a hexadecimal.
HEX2DEC|HEX.A.DEC|-|1|1|e|G|número|Hexadecimal a decimal.
DEC2OCT|DEC.A.OCT|-|1|2|e|G|número;[caracteres]|Decimal a octal.
OCT2DEC|OCT.A.DEC|-|1|1|e|G|número|Octal a decimal.";

/// Una función del catálogo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Funcion {
    pub ingles: &'static str,
    pub espanol: &'static str,
    /// Lo que va delante en el archivo: `_xlfn.` en las de Excel 2010 en adelante.
    pub prefijo: &'static str,
    pub min: usize,
    pub max: usize,
    pub tipo: char,
    pub categoria: char,
    /// Argumentos separados por `;`; los opcionales, entre corchetes.
    pub sintaxis: &'static str,
    pub ayuda: &'static str,
    pub sintaxis_en: &'static str,
    pub ayuda_en: &'static str,
}
impl Funcion {
    /// Se puede calcular.
    pub fn calculable(&self) -> bool {
        self.tipo != 'x'
    }
    /// Name as the locale writes it: `SUMA` or `SUM`.
    pub fn nombre(&self) -> &'static str {
        if ooxml::regional::actual().ingles { self.ingles } else { self.espanol }
    }
    /// Arguments separated by `;`, in the locale's language.
    pub fn sintaxis_local(&self) -> &'static str {
        if ooxml::regional::actual().ingles { self.sintaxis_en } else { self.sintaxis }
    }
    pub fn ayuda_local(&self) -> &'static str {
        if ooxml::regional::actual().ingles { self.ayuda_en } else { self.ayuda }
    }
    /// Argumentos sueltos, para enseñar cuál se está escribiendo.
    pub fn argumentos(&self) -> Vec<&'static str> {
        let s = self.sintaxis_local();
        if s.is_empty() { vec![] } else { s.split(';').collect() }
    }
    /// Cuál de los argumentos es el número `i` (desde cero): los que se repiten (`…`) se alargan.
    pub fn argumento_actual(&self, i: usize) -> Option<usize> {
        // The Spanish list decides: both languages have the same shape.
        let a: Vec<&str> = if self.sintaxis.is_empty() { vec![] } else { self.sintaxis.split(';').collect() };
        if a.is_empty() {
            return None;
        }
        if i < a.len() && a[i] != "…" {
            return Some(i);
        }
        // Con «…» se repite el grupo que empieza en el primer argumento numerado.
        let k = a.iter().position(|x| *x == "…")?;
        let p = a[..k].iter().position(|x| x.trim_end_matches(']').ends_with('1'))?;
        let raiz = |x: &str| x.trim_matches(['[', ']']).trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
        // «número1;[número2];…» es uno solo que se repite: el último.
        if a[p..k].iter().all(|x| raiz(x) == raiz(a[p])) {
            return Some(k - 1);
        }
        Some(p + (i - p) % (k - p))
    }
}

struct Indice {
    todas: Vec<Funcion>,
    ingles: HashMap<&'static str, usize>,
    /// En mayúsculas y sin tildes.
    espanol: HashMap<String, usize>,
}

fn indice() -> &'static Indice {
    static I: OnceLock<Indice> = OnceLock::new();
    I.get_or_init(|| {
        let en: HashMap<&'static str, (&'static str, &'static str)> = TABLA_EN
            .lines()
            .filter_map(|l| {
                let mut p = l.splitn(3, '|');
                Some((p.next()?, (p.next()?, p.next()?)))
            })
            .collect();
        let todas: Vec<Funcion> = TABLA
            .lines()
            .filter_map(|l| {
                let p: Vec<&'static str> = l.split('|').collect();
                let [ingles, espanol, prefijo, min, max, tipo, categoria, sintaxis, ayuda] = p[..] else { return None };
                let (sintaxis_en, ayuda_en) = en.get(ingles).copied().unwrap_or((sintaxis, ayuda));
                Some(Funcion {
                    ingles,
                    espanol,
                    prefijo: match prefijo {
                        "f" => "_xlfn.",
                        "w" => "_xlfn._xlws.",
                        _ => "",
                    },
                    min: min.parse().ok()?,
                    max: max.parse().ok()?,
                    tipo: tipo.chars().next()?,
                    categoria: categoria.chars().next()?,
                    sintaxis,
                    ayuda,
                    sintaxis_en,
                    ayuda_en,
                })
            })
            .collect();
        let ingles = todas.iter().enumerate().map(|(i, f)| (f.ingles, i)).collect();
        let espanol = todas.iter().enumerate().map(|(i, f)| (sin_tildes(f.espanol), i)).collect();
        Indice { todas, ingles, espanol }
    })
}

pub(crate) fn sin_tildes(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Á' | 'á' => 'A',
            'É' | 'é' => 'E',
            'Í' | 'í' => 'I',
            'Ó' | 'ó' => 'O',
            'Ú' | 'ú' | 'Ü' | 'ü' => 'U',
            c => c.to_uppercase().next().unwrap_or(c),
        })
        .collect()
}

/// Por su nombre en el archivo, sin prefijos y en mayúsculas.
pub fn por_ingles(n: &str) -> Option<&'static Funcion> {
    let i = indice();
    i.ingles.get(n).map(|k| &i.todas[*k])
}
/// Por su nombre en español, con o sin tildes.
pub fn por_espanol(n: &str) -> Option<&'static Funcion> {
    let i = indice();
    i.espanol.get(&sin_tildes(n)).map(|k| &i.todas[*k])
}
/// By the name the locale uses: Spanish (with or without accents) or the file's English
/// name in es-ES, which also takes English; only English in the English locales.
pub fn por_local(n: &str) -> Option<&'static Funcion> {
    por_nombre(n, ooxml::regional::actual())
}
/// [`por_local`] with those conventions.
pub fn por_nombre(n: &str, cv: &ooxml::regional::Convenciones) -> Option<&'static Funcion> {
    let u = n.to_uppercase();
    let mut u = u.as_str();
    while let Some(r) = u.strip_prefix("_XLFN.").or(u.strip_prefix("_XLWS.")) {
        u = r;
    }
    if cv.ingles { por_ingles(u) } else { por_espanol(u).or_else(|| por_ingles(u)) }
}
/// Todas, en el orden de la tabla.
pub fn todas() -> &'static [Funcion] {
    &indice().todas
}

/// Las más usadas, primero en la lista de sugerencias.
const POPULARES: &[&str] = &[
    "SUM", "IF", "AVERAGE", "COUNT", "COUNTA", "VLOOKUP", "MAX", "MIN", "ROUND", "SUMIF", "COUNTIF", "IFERROR", "AND", "OR", "TODAY", "NOW", "CONCATENATE", "LEFT", "RIGHT", "MID", "LEN",
    "TEXT", "DATE", "YEAR", "MONTH", "DAY", "INDEX", "MATCH", "XLOOKUP", "SUMIFS", "COUNTIFS", "AVERAGEIF", "SUMPRODUCT", "INT", "ABS", "MOD", "TRIM", "UPPER", "LOWER", "SUBSTITUTE",
    "SUBTOTAL", "ROUNDUP", "ROUNDDOWN", "NETWORKDAYS", "WEEKDAY", "EOMONTH", "EDATE", "DATEDIF", "PMT", "RANK", "LARGE", "SMALL", "MEDIAN", "STDEV", "FIND", "SEARCH", "VALUE",
    "HLOOKUP", "OFFSET", "INDIRECT", "ROW", "COLUMN", "ISBLANK", "ISERROR", "ISNUMBER", "NOT", "IFS", "SWITCH", "FILTER", "SORT", "UNIQUE", "TEXTJOIN", "CONCAT", "RAND", "RANDBETWEEN",
];

/// Funciones que empiezan por `p` (con o sin tildes) en la lengua de la configuración regional:
/// las más usadas primero.
pub fn sugerencias(p: &str, max: usize) -> Vec<&'static Funcion> {
    let p = sin_tildes(p);
    if p.is_empty() {
        return vec![];
    }
    let ingles = ooxml::regional::actual().ingles;
    let mut v: Vec<(usize, usize, &'static Funcion)> = todas()
        .iter()
        .enumerate()
        .filter(|(_, f)| f.calculable() && if ingles { f.ingles.starts_with(&p) } else { sin_tildes(f.espanol).starts_with(&p) })
        .map(|(i, f)| (POPULARES.iter().position(|x| *x == f.ingles).unwrap_or(usize::MAX), i, f))
        .collect();
    v.sort_by_key(|x| (x.0, x.1));
    v.into_iter().take(max).map(|x| x.2).collect()
}

/// Función dentro de cuyos paréntesis está el final de `t` (lo escrito hasta el cursor),
/// y en qué argumento, desde cero.
pub fn abierta(t: &str) -> Option<(&'static Funcion, usize)> {
    let sep = ooxml::regional::actual().separador;
    let mut pila: Vec<(Option<&'static Funcion>, usize)> = vec![];
    let (mut comillas, mut hoja, mut llaves) = (false, false, 0);
    let mut nombre = String::new();
    for c in t.chars() {
        if comillas {
            comillas = c != '"';
            continue;
        }
        if hoja {
            hoja = c != '\'';
            continue;
        }
        match c {
            '"' => comillas = true,
            '\'' => hoja = true,
            '{' => llaves += 1,
            '}' => llaves -= 1,
            '(' => {
                let f = por_local(&nombre);
                pila.push((f, 0));
                if pila.len() > 200 {
                    return None;
                }
            }
            ')' => {
                pila.pop();
            }
            // `;` always separates arguments too, as in LibreOffice.
            c if (c == sep || c == ';') && llaves <= 0 => {
                if let Some(p) = pila.last_mut() {
                    p.1 += 1;
                }
            }
            _ => {}
        }
        if c.is_alphanumeric() || matches!(c, '.' | '_') {
            nombre.push(c);
        } else {
            nombre.clear();
        }
    }
    pila.into_iter().rev().find_map(|(f, i)| Some((f?, i)))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn tabla_bien_formada() {
        let n = TABLA.lines().count();
        assert_eq!(todas().len(), n, "alguna línea no se entiende");
        assert_eq!(indice().ingles.len(), n, "nombre en inglés repetido");
        assert_eq!(indice().espanol.len(), n, "nombre en español repetido");
        let mut malas = vec![];
        for f in todas() {
            assert!(f.min <= f.max && f.max <= 255, "{}", f.ingles);
            assert!("erm123x".contains(f.tipo), "{}", f.ingles);
            assert!(f.ayuda.ends_with('.') || f.ayuda.ends_with('…'), "{}", f.ingles);
            let fijos = f.argumentos().iter().filter(|a| !a.starts_with('[')).count();
            if !(fijos == f.min && f.argumentos().len() == f.max || f.sintaxis.contains('…')) {
                malas.push(f.ingles);
            }
        }
        assert!(malas.is_empty(), "sintaxis que no casa con el número de argumentos: {malas:?}");
    }
    #[test]
    fn argumento_que_toca() {
        let s = por_espanol("suma").unwrap();
        assert_eq!((s.argumento_actual(0), s.argumento_actual(1), s.argumento_actual(2), s.argumento_actual(7)), (Some(0), Some(1), Some(1), Some(1)));
        let s = por_espanol("SUMAR.SI.CONJUNTO").unwrap();
        assert_eq!((s.argumento_actual(0), s.argumento_actual(2), s.argumento_actual(3), s.argumento_actual(4)), (Some(0), Some(2), Some(1), Some(2)));
        let s = por_espanol("si").unwrap();
        assert_eq!(s.argumento_actual(2), Some(2));
        assert_eq!(por_espanol("año").unwrap().ingles, "YEAR");
        assert_eq!(por_espanol("indice").unwrap().ingles, "INDEX");
    }
    #[test]
    fn sugerir_y_seguir() {
        let n = |p: &str| sugerencias(p, 4).iter().map(|f| f.espanol).collect::<Vec<_>>();
        assert_eq!(n("su"), ["SUMA", "SUMAR.SI", "SUMAR.SI.CONJUNTO", "SUMAPRODUCTO"]);
        assert_eq!(n("bus"), ["BUSCARV", "BUSCARX", "BUSCARH", "BUSCAR"]);
        assert_eq!(n("añ"), ["AÑO"]);
        assert_eq!(n("indi"), ["INDICE", "INDIRECTO"]);
        assert!(n("").is_empty() && n("zzz").is_empty());
        let a = |t: &str| abierta(t).map(|(f, i)| (f.espanol, i));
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
