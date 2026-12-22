"""Calculates many formulas with RustyOffice and with LibreOffice and shows the differences.
Usage: python3 -I compare_formulas.py VOLCAR FOLDER [-v]   (VOLCAR = target/release/examples/dump)
The formulas are those below and those in formula_idioms.txt, one per line, with the reason after a tab
when the difference is known."""
import csv, subprocess, sys, zipfile, pathlib, re, html
volcar, d = sys.argv[1], pathlib.Path(sys.argv[2])
NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
T = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
datos = [  # A number, B text, C date, D mixed
    (3, 'pera', 45292, 10), (7.5, 'Manzana', 45350, 'x'), (-2, 'uva', 45410.75, True), (12, 'pera', 45500, 4),
    (0, 'kiwi', 45657, None), (7.5, 'melón', 45658, 2.25), (100, 'PERA', 45000, 'y'), (1.005, 'limón', 44986, -8)]
F = r'''SUM(A1:A8)|AVERAGE(A1:A8)|COUNT(A1:D8)|COUNTA(A1:D8)|COUNTBLANK(A1:D9)|MAX(A:A)|MIN(A1:A8)|PRODUCT(A1:A4)|MEDIAN(A1:A8)|MODE(A1:A8)
STDEV(A1:A8)|STDEVP(A1:A8)|VAR(A1:A8)|VARP(A1:A8)|LARGE(A1:A8,2)|SMALL(A1:A8,3)|RANK(7.5,A1:A8)|RANK(7.5,A1:A8,1)|PERCENTILE(A1:A8,0.3)|QUARTILE(A1:A8,3)
COUNTIF(B1:B8,"pera")|COUNTIF(B1:B8,"*a")|COUNTIF(A1:A8,">3")|COUNTIF(A1:A8,"<>7.5")|COUNTIF(D1:D8,"")|COUNTIF(D1:D8,"<>")|SUMIF(B1:B8,"pera",A1:A8)|SUMIF(A1:A8,">0")|AVERAGEIF(B1:B8,"p*",A1:A8)|COUNTIFS(B1:B8,"pera",A1:A8,">5")
SUMIFS(A1:A8,B1:B8,"pera",A1:A8,">5")|AVERAGEIFS(A1:A8,A1:A8,">0",A1:A8,"<20")|_xlfn.MAXIFS(A1:A8,B1:B8,"pera")|_xlfn.MINIFS(A1:A8,B1:B8,"pera")|SUMPRODUCT(A1:A8,A1:A8)|SUMPRODUCT((B1:B8="pera")*A1:A8)|SUMPRODUCT((MONTH(C1:C8)=1)*1)|SUMPRODUCT(--(A1:A8>3))|SUBTOTAL(9,A1:A8)|SUBTOTAL(103,B1:B8)
VLOOKUP("uva",B1:C8,2,FALSE)|VLOOKUP("nada",B1:C8,2,FALSE)|VLOOKUP("m*",B1:C8,1,FALSE)|HLOOKUP(3,A1:D3,2,FALSE)|MATCH("kiwi",B1:B8,0)|MATCH(5,H1:H5,1)|MATCH(5,I1:I5,-1)|INDEX(A1:D8,2,2)|INDEX(B1:B8,3)|SUM(INDEX(A1:D8,0,1))
LOOKUP(25,H1:H5,I1:I5)|LOOKUP(25,H1:I5)|VLOOKUP(35,H1:I5,2)|SUM(OFFSET(A1,1,0,3,1))|OFFSET(A1,2,1)|INDIRECT("B"&2)|SUM(INDIRECT("A1:A3"))|CHOOSE(2,"a","b")|ROWS(A1:C5)|COLUMNS(A1:C5)
ROUND(2.5,0)|ROUND(-2.5,0)|ROUND(1.005,2)|ROUND(1234,-2)|ROUNDUP(1.21,1)|ROUNDUP(-1.21,1)|ROUNDDOWN(-1.29,1)|TRUNC(-3.7)|INT(-3.7)|MOD(-7,3)
MOD(7,-3)|QUOTIENT(-7,2)|POWER(2,10)|2^-1|-2^2|SQRT(2)|SQRT(-1)|EXP(1)|LN(10)|LOG(8,2)
LOG10(1000)|PI()|SIN(1)|COS(1)|TAN(1)|ATAN2(1,2)|DEGREES(PI())|RADIANS(180)|FACT(5)|COMBIN(6,2)
GCD(12,18)|LCM(4,6)|CEILING(7.2,2)|FLOOR(7.2,2)|CEILING(-7.2,-2)|FLOOR(-7.2,-2)|CEILING(-7.2,2)|FLOOR(-7.2,2)|_xlfn.CEILING.MATH(-7.2)|_xlfn.FLOOR.MATH(-7.2)
MROUND(10,3)|MROUND(-10,3)|EVEN(3)|ODD(-2)|EVEN(-1)|SIGN(-4)|ABS(-4)|SUMSQ(1,2,3)|1/0|0.1+0.2-0.3
DATE(2024,2,30)|DATE(2024,14,1)|DATE(2024,1,-5)|YEAR(C2)|MONTH(C2)|DAY(C2)|WEEKDAY(C2)|WEEKDAY(C2,2)|WEEKNUM(C5)|WEEKNUM(C5,2)
_xlfn.ISOWEEKNUM(C5)|EDATE(45322,1)|EOMONTH(C1,1)|EDATE(C1,-13)|_xlfn.DAYS(C2,C1)|DAYS360(C1,C5)|DATEDIF(C1,C5,"m")|DATEDIF(C7,C5,"y")|DATEDIF(C7,C5,"ym")|YEARFRAC(C1,C4)
YEARFRAC(C7,C5,1)|YEARFRAC(C1,C4,3)|HOUR(C3)|MINUTE(0.52)|SECOND(0.5234)|TIME(14,30,15)|NETWORKDAYS(C1,C2)|WORKDAY(C1,10)|WORKDAY(C1,-10)|NETWORKDAYS(C1,C2,C1)
LEFT(B2,3)|RIGHT(B2,3)|MID(B2,2,3)|LEN(B6)|UPPER(B6)|LOWER(B7)|PROPER("hola QUE tal")|TRIM("  a   b ")|FIND("a",B2)|FIND("a",B2,3)
SEARCH("AN",B2)|SEARCH("m?n",B2)|REPLACE(B2,2,3,"--")|SUBSTITUTE(B2,"a","o")|SUBSTITUTE(B2,"a","o",2)|REPT("ab",3)|CONCATENATE(B1,"-",A1)|_xlfn.CONCAT(B1:B3)|_xlfn.TEXTJOIN(", ",TRUE,B1:B3,"",D5)|EXACT("a","A")
CHAR(65)|CODE("ñ")|CODE("€")|VALUE("12")|N("a")|T(3)|B1&A2|FIXED(1234.567,1)|FIXED(1234.567,1,TRUE)|ADDRESS(2,3)
ADDRESS(2,3,4)|IF(A1>2,"si","no")|IF(D5,1,2)|IF(A1>5,1)|IFERROR(1/0,"e")|_xlfn.IFNA(NA(),"n")|_xlfn.IFS(A1>5,1,A1>2,2)|_xlfn.SWITCH(A1,1,"a",3,"b","c")|AND(A1>1,A2>1)|OR(A1>5,A2>5)
NOT(TRUE)|_xlfn.XOR(TRUE,TRUE,TRUE)|ISBLANK(D5)|ISNUMBER(A1)|ISTEXT(B1)|ISERROR(1/0)|ISERR(NA())|ISNA(NA())|ISLOGICAL(D3)|ISEVEN(4)
PMT(0.05/12,360,200000)|FV(0.04,10,-100,-1000)|PV(0.05,10,-100)|NPER(0.01,-100,5000)|RATE(48,-200,8000)|IPMT(0.01,3,12,1000)|PPMT(0.01,3,12,1000)|NPV(0.1,A1:A4)|IRR(G1:G5)|EFFECT(0.05,12)
NOMINAL(0.05,12)|CORREL(H1:H5,I1:I5)|SLOPE(I1:I5,H1:H5)|INTERCEPT(I1:I5,H1:H5)|FORECAST(60,I1:I5,H1:H5)|SUM({1,2;3,4})|"a"<"B"|TRUE>5|A1=3|B1="PERA"
SUM(Otra!A1:A3)|Otra!A1*2|doble*2|SUM(zona)|SUM(1:1)|SUM(A1,"2",TRUE)|COUNT(1,"2",TRUE,"a")|MAX("a",1)|A1+D5|A1&D5
A1%|10%+1|5=5=TRUE|ROW()|COLUMN()|ROW(B3)|AVERAGE(D5)|MATCH("zz",B1:B8,0)|SUM(A1:A3,C1)|DATE(1900,1,1)
SQRTPI(2)|SINH(1)|COSH(1)|TANH(0.5)|ASINH(2)|ACOSH(2)|ATANH(0.5)|_xlfn.COT(1)|_xlfn.CSC(1)|_xlfn.SEC(1)
_xlfn.ACOT(2)|_xlfn.COTH(2)|FACTDOUBLE(7)|_xlfn.COMBINA(4,3)|PERMUT(6,2)|_xlfn.PERMUTATIONA(3,2)|_xlfn.CEILING.PRECISE(-4.3,2)|_xlfn.FLOOR.PRECISE(-4.3,2)|ROMAN(1999)|ROMAN(1999,4)
ROMAN(499,1)|_xlfn.ARABIC("MCMXCIX")|_xlfn.BASE(255,16,4)|_xlfn.DECIMAL("FF",16)|MULTINOMIAL(2,3,4)|SUMX2MY2(H1:H5,I1:I5)|SUMX2PY2(H1:H5,I1:I5)|SUMXMY2(H1:H5,I1:I5)|ACOSH(0.5)|ATANH(1)
_xlfn.AGGREGATE(9,6,A1:A8)|_xlfn.AGGREGATE(14,6,A1:A8,2)|_xlfn.AGGREGATE(1,4,A1:A8)|_xlfn.AGGREGATE(12,6,A1:A8)|_xlfn.AGGREGATE(16,6,A1:A8,0.4)|_xlfn.AGGREGATE(3,6,B1:B8)|ROUNDUP(-1.5,0)|TRUNC(1234.567,-2)|_xlfn.CEILING.MATH(4.2,2,1)|_xlfn.FLOOR.MATH(-4.2,2,1)
AVERAGEA(A1:D3)|MAXA(D1:D8)|MINA(D1:D8)|STDEVA(D1:D8)|STDEVPA(D1:D8)|VARA(D1:D8)|VARPA(D1:D8)|AVEDEV(A1:A8)|DEVSQ(A1:A8)|GEOMEAN(H1:H5)
HARMEAN(H1:H5)|GEOMEAN(A1:A8)|TRIMMEAN(A1:A8,0.3)|KURT(A1:A8)|SKEW(A1:A8)|_xlfn.PERCENTILE.EXC(A1:A8,0.3)|_xlfn.QUARTILE.EXC(A1:A8,1)|_xlfn.PERCENTILE.EXC(A1:A8,0.05)|PERCENTRANK(A1:A8,7.5)|_xlfn.PERCENTRANK.INC(A1:A8,5)
_xlfn.PERCENTRANK.EXC(A1:A8,5)|PERCENTRANK(A1:A8,200)|_xlfn.RANK.AVG(7.5,A1:A8)|_xlfn.RANK.AVG(7.5,A1:A8,1)|PEARSON(H1:H5,I1:I5)|RSQ(I1:I5,H1:H5)|STEYX(I1:I5,H1:H5)|COVAR(H1:H5,I1:I5)|_xlfn.COVARIANCE.S(H1:H5,I1:I5)|_xlfn.COVARIANCE.P(H1:H5,I1:I5)
_xlfn.FORECAST.LINEAR(60,I1:I5,H1:H5)|STANDARDIZE(5,3,2)|_xlfn.NORM.DIST(1.5,1,2,TRUE)|_xlfn.NORM.DIST(1.5,1,2,FALSE)|_xlfn.NORM.S.DIST(-1.2,TRUE)|_xlfn.NORM.INV(0.3,10,2)|_xlfn.NORM.S.INV(0.975)|NORMSDIST(2)|NORMSINV(0.01)|NORMDIST(3,1,0,TRUE)
_xlfn.BINOM.DIST(3,10,0.3,FALSE)|_xlfn.BINOM.DIST(3,10,0.3,TRUE)|_xlfn.POISSON.DIST(4,2.5,TRUE)|POISSON(4,2.5,FALSE)|_xlfn.EXPON.DIST(1,2,TRUE)|EXPONDIST(1,2,FALSE)|_xlfn.CONFIDENCE.NORM(0.05,2.5,50)|NORMSINV(1)|_xlfn.MODE.SNGL(A1:A8)|_xlfn.STDEV.S(A1:A8)
_xlfn.VAR.P(A1:A8)|_xlfn.PERCENTILE.INC(A1:A8,0.9)|_xlfn.QUARTILE.INC(A1:A8,1)|_xlfn.RANK.EQ(12,A1:A8)|SUM(FREQUENCY(A1:A8,{0,5,10}))|INDEX(FREQUENCY(A1:A8,{0,5,10}),2)|INDEX(_xlfn.MODE.MULT(1,2,2,3,3),2)|INDEX(TREND(I1:I5,H1:H5,{60,70}),2)|ROWS(FREQUENCY(A1:A8,{0,5,10}))|SUM(TREND(I1:I5))
SUM(_xlfn._xlws.FILTER(A1:A8,A1:A8>5))|ROWS(_xlfn._xlws.FILTER(A1:A8,B1:B8="pera"))|INDEX(_xlfn._xlws.SORT(A1:A8),1)|INDEX(_xlfn._xlws.SORT(A1:A8,1,-1),2)|INDEX(_xlfn._xlws.SORT(B1:B8),3)|ROWS(_xlfn.UNIQUE(B1:B8))|INDEX(_xlfn.UNIQUE(A1:A8),3)|SUM(_xlfn.SEQUENCE(4,3,2,0.5))|COLUMNS(_xlfn.SEQUENCE(4,3))|INDEX(_xlfn.SORTBY(B1:B8,A1:A8,-1),1)
SUM(_xlfn.VSTACK(A1:A3,H1:H2))|ROWS(_xlfn.HSTACK(A1:A3,H1:H5))|SUM(_xlfn.TAKE(A1:A8,3))|SUM(_xlfn.DROP(A1:A8,-2))|SUM(_xlfn.TOCOL(A1:B3,3))|COUNTA(_xlfn.TOROW(D1:D8,1))|SUM(_xlfn.CHOOSECOLS(G1:I5,1,-1))|SUM(_xlfn.CHOOSEROWS(G1:I5,2))|SUM(TRANSPOSE(H1:H5))|_xlfn._xlws.FILTER(A1:A8,A1:A8>1000)
_xlfn.NUMBERVALUE("1.234,5")|_xlfn.NUMBERVALUE("1,234.5",".",",")|_xlfn.NUMBERVALUE("12%")|_xlfn.UNICHAR(8364)|_xlfn.UNICODE("ñ")|DOLLAR(1234.567)|DOLLAR(-1234.567,1)|_xlfn.TEXTBEFORE("a-b-c","-")|_xlfn.TEXTBEFORE("a-b-c","-",-1)|_xlfn.TEXTAFTER("a-b-c","-",2)
_xlfn.TEXTAFTER("a-b-c","x")|_xlfn.TEXTAFTER("a-b-c","x",,,,"no")|_xlfn.TEXTBEFORE("aXb","x",,1)|INDEX(_xlfn.TEXTSPLIT("a,b;c,d",",",";"),2,1)|COLUMNS(_xlfn.TEXTSPLIT("a,b,,c",",",,TRUE))|_xlfn.VALUETOTEXT("hola",1)|TEXT(1234.5,"#.##0,00")|TEXT(C1,"dd/mm/aaaa")|TEXT(0.25,"0%")|FIXED(-1234.5,-2)
NETWORKDAYS.INTL(C1,C2,11)|NETWORKDAYS.INTL(C1,C2,"0000011")|NETWORKDAYS.INTL(C1,C2,7,C1)|WORKDAY.INTL(C1,10,2)|WORKDAY.INTL(C1,-5,"1000001")|DATEDIF(C7,C5,"md")|DATEDIF(C1,C4,"yd")|DATEDIF(C1,C2,"d")|DATEDIF(45322,45351,"md")|DAYS360(C1,C5,TRUE)
_xlfn.LET(_xlpm.x,5,_xlpm.y,_xlpm.x*2,_xlpm.x+_xlpm.y)|_xlfn.LET(_xlpm.r,A1:A8,SUM(_xlpm.r))|_xlfn.LET(_xlpm.s,_xlfn.SEQUENCE(3),SUM(_xlpm.s*2))|ISREF(A1)|ISREF(5)|TYPE(A1:A3)|TYPE("a")|TYPE(TRUE)|TYPE(1/0)|ERROR.TYPE(1/0)
_xlfn.SHEET()|_xlfn.SHEETS()|_xlfn.SHEET(Otra!A1)|CELL("row",B5)|CELL("col",B5)|CELL("address",B5)|CELL("contents",A2)|CELL("type",B1)|AREAS(A1:B2)|SQRT(-1)
CUMIPMT(0.09/12,360,125000,13,24,0)|CUMPRINC(0.09/12,360,125000,13,24,0)|CUMIPMT(0.01,12,1000,1,12,1)|ISPMT(0.1,1,3,8000000)|_xlfn.PDURATION(0.025,2000,2200)|_xlfn.RRI(96,10000,11000)|SLN(30000,7500,10)|SYD(30000,7500,10,1)|DB(1000000,100000,6,1,7)|DB(1000000,100000,6,7,7)
DDB(2400,300,10,1)|DDB(2400,300,10,10)|VDB(2400,300,10,0,1)|VDB(2400,300,10,6,10)|VDB(2400,300,10,0,0.875,1.5)|MIRR(G1:G5,0.1,0.12)|XNPV(0.09,G1:G5,C1:C5)|XIRR(G1:G5,C1:C5)|FVSCHEDULE(1,{0.09,0.11,0.1})|INDEX(A1:A3,5)
DSUM(M1:O6,"Cantidad",Q1:R3)|DCOUNT(M1:O6,"Precio",Q1:R3)|DCOUNTA(M1:O6,1,Q1:R3)|DAVERAGE(M1:O6,"Precio",Q1:R3)|DMAX(M1:O6,"Cantidad",Q1:R2)|DMIN(M1:O6,"Cantidad",Q1:R3)|DGET(M1:O6,"Precio",Q1:R2)|DGET(M1:O6,"Precio",Q1:R3)|"a"+1|VLOOKUP(99,H1:I5,2,FALSE)
DEC2BIN(10)|DEC2BIN(-3)|DEC2HEX(255,4)|HEX2DEC("FF")|BIN2DEC("1111111111")|DEC2OCT(64)|OCT2DEC("777")|DEC2BIN(600)|_xlfn.XLOOKUP("uva",B1:B8,A1:A8)|_xlfn.XMATCH(12,A1:A8)
_xlfn.ACOTH(2)|_xlfn.CSCH(1)|_xlfn.SECH(1)|SERIESSUM(0.5,1,2,{1,2,3})|MDETERM({1,2;3,4})|INDEX(MINVERSE({1,2;3,4}),2,1)|INDEX(MMULT({1,2;3,4},{5,6;7,8}),2,1)|SUM(MMULT(H1:I3,G1:H2))|SUM(_xlfn.MUNIT(4))|MDETERM(H1:I3)
_xlfn.ORG.LIBREOFFICE.ROUNDSIG(1234.567,3)|_xlfn.ORG.LIBREOFFICE.ROUNDSIG(-0.0012345,2)|_xlfn.ORG.LIBREOFFICE.RAWSUBTRACT(10,1,2.5)|_xlfn.ORG.LIBREOFFICE.COLOR(255,128,0)|_xlfn.ORG.LIBREOFFICE.COLOR(1,2,3,4)|MINVERSE({1,2;2,4})|MMULT({1,2},{3,4})
_xlfn.BETA.DIST(0.4,2,3,TRUE)|_xlfn.BETA.DIST(0.4,2,3,FALSE)|_xlfn.BETA.DIST(2,8,10,TRUE,1,3)|_xlfn.BETA.INV(0.3,2,3)|_xlfn.BETA.INV(0.685470581,8,10,1,3)|BETADIST(0.4,2,3)|BETADIST(2,8,10,1,3)|BETAINV(0.3,2,3)|_xlfn.BINOM.DIST.RANGE(60,0.75,48)|_xlfn.BINOM.DIST.RANGE(60,0.75,45,50)
_xlfn.BINOM.INV(6,0.5,0.75)|CRITBINOM(100,0.3,0.9)|CHIDIST(18.307,10)|CHIINV(0.05,10)|_xlfn.CHISQ.DIST(0.5,1,TRUE)|_xlfn.CHISQ.DIST(2,3,FALSE)|_xlfn.CHISQ.DIST.RT(18.307,10)|_xlfn.CHISQ.INV(0.93,1)|_xlfn.CHISQ.INV.RT(0.05,10)|_xlfn.CHISQ.TEST(H1:H5,I1:I5)
CHISQDIST(3,4)|CHISQDIST(3,4,FALSE)|CHISQINV(0.4,5)|CHITEST(H1:I4,{11,8;19,9;31,4;39,4})|_xlfn.CONFIDENCE.T(0.05,1,50)|_xlfn.F.DIST(15.2069,6,4,TRUE)|_xlfn.F.DIST(1.5,6,4,FALSE)|_xlfn.F.DIST.RT(15.2069,6,4)|_xlfn.F.INV(0.01,6,4)|_xlfn.F.INV.RT(0.01,6,4)
_xlfn.F.TEST(H1:H5,I1:I5)|FDIST(1.5,6,4)|FINV(0.3,6,4)|FTEST(A1:A8,H1:H5)|FISHER(0.75)|FISHERINV(0.97)|FISHER(1)|_xlfn.GAMMA(4.5)|_xlfn.GAMMA(-1.5)|_xlfn.GAMMA(0)
_xlfn.GAMMA.DIST(10.1,9,2,FALSE)|_xlfn.GAMMA.DIST(10.1,9,2,TRUE)|_xlfn.GAMMA.INV(0.068094,9,2)|GAMMADIST(10.1,9,2,TRUE)|GAMMAINV(0.5,3,4)|GAMMALN(4)|GAMMALN(4.5)|_xlfn.GAMMALN.PRECISE(4.5)|_xlfn.GAUSS(2)|GAMMALN(-1)
_xlfn.HYPGEOM.DIST(1,4,8,20,TRUE)|_xlfn.HYPGEOM.DIST(1,4,8,20,FALSE)|HYPGEOMDIST(2,5,8,20)|HYPGEOMDIST(6,5,8,20)|LOGINV(0.3,2,1.5)|_xlfn.LOGNORM.DIST(4,3.5,1.2,TRUE)|_xlfn.LOGNORM.DIST(4,3.5,1.2,FALSE)|_xlfn.LOGNORM.INV(0.3,3.5,1.2)|LOGNORMDIST(4,3.5,1.2)|_xlfn.NEGBINOM.DIST(10,5,0.25,TRUE)
_xlfn.NEGBINOM.DIST(10,5,0.25,FALSE)|NEGBINOMDIST(10,5,0.25)|_xlfn.PHI(0.75)|PROB({0,1,2,3},{0.2,0.3,0.1,0.4},2)|PROB({0,1,2,3},{0.2,0.3,0.1,0.4},1,3)|PROB({0,1},{0.2,0.3},1)|_xlfn.SKEW.P(A1:A8)|_xlfn.T.DIST(1.5,10,TRUE)|_xlfn.T.DIST(-1.5,10,TRUE)|_xlfn.T.DIST(1.5,10,FALSE)
_xlfn.T.DIST.2T(1.96,60)|_xlfn.T.DIST.RT(1.96,60)|_xlfn.T.INV(0.75,2)|_xlfn.T.INV(0.1,7)|_xlfn.T.INV.2T(0.05,60)|_xlfn.T.TEST(H1:H5,I1:I5,2,1)|_xlfn.T.TEST(H1:H5,I1:I5,1,2)|_xlfn.T.TEST(H1:H5,I1:I5,2,3)|TDIST(1.96,60,2)|TDIST(1.96,60,1)
TINV(0.05,60)|TTEST(A1:A8,H1:H5,2,3)|WEIBULL(105,20,100,TRUE)|WEIBULL(105,20,100,FALSE)|_xlfn.WEIBULL.DIST(2,3,4,TRUE)|_xlfn.Z.TEST(A1:A8,4)|ZTEST(A1:A8,4,3)|_xlfn.T.DIST.2T(-1,5)|TDIST(1,5,3)|_xlfn.BETA.DIST(4,2,3,TRUE)
INDEX(LINEST(I1:I5,H1:H5),1)|INDEX(LINEST(I1:I5,H1:H5),2)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),2,1)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),2,2)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),3,1)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),3,2)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),4,1)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),4,2)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),5,1)|INDEX(LINEST(I1:I5,H1:H5,TRUE,TRUE),5,2)
INDEX(LINEST(G1:G5,H1:I5,TRUE,TRUE),1,1)|INDEX(LINEST(G1:G5,H1:I5,TRUE,TRUE),1,3)|INDEX(LINEST(G1:G5,H1:I5,TRUE,TRUE),2,2)|INDEX(LINEST(G1:G5,H1:I5,TRUE,TRUE),4,1)|INDEX(LINEST(I1:I5,H1:H5,FALSE),1)|INDEX(LOGEST(I1:I5,H1:H5),1)|INDEX(LOGEST(I1:I5,H1:H5),2)|INDEX(LOGEST(I1:I5,H1:H5,TRUE,TRUE),3,1)|INDEX(GROWTH(I1:I5,H1:H5,{60,70}),2)|SUM(GROWTH(I1:I5))
INDEX(LINEST(I1:I5),1)|INDEX(TREND(G1:G5,H1:I5,{60,2}),1)|INDEX(GROWTH(I1:I5,H1:H5,{60;70},FALSE),1)|SUM(_xlfn.ORG.LIBREOFFICE.FOURIER(H1:H4,TRUE))|INDEX(_xlfn.ORG.LIBREOFFICE.FOURIER(H1:H5,TRUE),2,1)|INDEX(_xlfn.ORG.LIBREOFFICE.FOURIER(H1:H5,TRUE),2,2)|INDEX(_xlfn.ORG.LIBREOFFICE.FOURIER(H1:I5,TRUE,TRUE),3,1)|INDEX(_xlfn.ORG.LIBREOFFICE.FOURIER(H1:H5,TRUE,FALSE,TRUE),2,1)
SUM(_xlfn.EXPAND(H1:H3,4,2,1))|INDEX(_xlfn.EXPAND(H1:H3,4),4)|INDEX(_xlfn.WRAPROWS(H1:H5,2),2,1)|INDEX(_xlfn.WRAPCOLS(H1:H5,2),1,2)|INDEX(_xlfn.WRAPROWS(H1:H5,2),3,2)|INDEX(_xlfn.WRAPCOLS(H1:H5,2,"z"),2,3)|ROWS(_xlfn.WRAPROWS(H1:H5,2))
ASC("ＡＢＣ１２")|JIS("ABC 12")|ASC("ガギ")|JIS("ｶﾞｷﾞ")|BAHTTEXT(1234.5)|BAHTTEXT(21)|BAHTTEXT(-1000000)|_xlfn.ENCODEURL("a b&ñ/€")|LENB("aガb")|LEFTB("aガb",2)
LEFTB("aガb",3)|RIGHTB("aガb",3)|MIDB("aガb",2,2)|FINDB("b","aガb")|SEARCHB("B","aガb")|REPLACEB("aガb",2,2,"zz")|_xlfn.ORG.LIBREOFFICE.REGEX("abc123def456","[0-9]+")|_xlfn.ORG.LIBREOFFICE.REGEX("abc123def456","[0-9]+","#")|_xlfn.ORG.LIBREOFFICE.REGEX("abc123def456","[0-9]+","#","g")|_xlfn.ORG.LIBREOFFICE.REGEX("abc123def456","[0-9]+",,2)
_xlfn.ORG.LIBREOFFICE.REGEX("abc123","([a-z]+)([0-9]+)","$2-$1")|_xlfn.ORG.LIBREOFFICE.REGEX("abc","x")|_xlfn.ORG.LIBREOFFICE.REGEX("ABC","(?i)b")|ROT13("Hola Mundo")|DAYSINMONTH(C2)|DAYSINYEAR(C2)|ISLEAPYEAR(C2)|WEEKSINYEAR(C2)|MONTHS(C1,C5,0)|MONTHS(C1,C5,1)
WEEKS(C1,C5,0)|WEEKS(C1,C5,1)|YEARS(C7,C5,0)|YEARS(C7,C5,1)|_xlfn.ORG.OPENOFFICE.EASTERSUNDAY(2025)|_xlfn.ORG.OPENOFFICE.EASTERSUNDAY(24)|MONTHS(C5,C1,0)|WEEKS(C5,C1,0)|INFO("numfile")|INFO("recalc")
ACCRINT(39508,39691,39569,0.1,1000,2,0)|ACCRINT(39508,39691,39569,0.1,1000,2,1)|ACCRINT(39508,39691,40000,0.1,1000,4,3)|ACCRINTM(39539,39614,0.1,1000,3)|ACCRINTM(39539,39614,0.1,1000,0)|AMORDEGRC(2400,39679,39813,300,1,0.15,1)|AMORDEGRC(2400,39679,39813,300,4,0.15,1)|AMORLINC(2400,39679,39813,300,1,0.15,1)|AMORLINC(2400,39679,39813,300,0,0.15,1)|AMORLINC(2400,39679,39813,300,6,0.15,3)
COUPDAYBS(40568,40862,2,1)|COUPDAYBS(40568,40862,4,0)|COUPDAYS(40568,40862,2,1)|COUPDAYS(40568,40862,2,3)|COUPDAYSNC(40568,40862,2,1)|COUPDAYSNC(40568,40862,4,2)|COUPNCD(40568,40862,2,1)|COUPNUM(39107,39767,2,1)|COUPPCD(40568,40862,2,1)|COUPNUM(40862,40568,2,1)
DISC(43282,54788,97.975,100,1)|DISC(39107,39248,97.975,100,0)|DOLLARDE(1.02,16)|DOLLARDE(1.1,32)|DOLLARFR(1.125,16)|DOLLARFR(1.125,32)|DURATION(43282,54058,0.08,0.09,2,1)|MDURATION(39448,42370,0.08,0.09,2,1)|INTRATE(39493,39583,1000000,1014420,2)|DOLLARDE(1.02,-1)
ODDLPRICE(39485,39614,39370,0.0375,0.0405,100,2,0)|ODDLYIELD(39558,39614,39440,0.0375,99.875,100,2,0)|PRICE(39493,43054,0.0575,0.065,100,2,0)|PRICE(39493,43054,0.0575,0.065,100,1,1)|PRICE(39493,43054,0.0575,0.065,100,4,3)|PRICEDISC(39494,39508,0.0525,100,2)|PRICEMAT(39493,39551,39397,0.061,0.061,0)|RECEIVED(39493,39583,1000000,0.0575,2)|PRICE(39493,39583,0.0575,0.065,100,2,0)|PRICE(39493,43054,-1,0.065,100,2,0)
TBILLEQ(39538,39600,0.0914)|TBILLPRICE(39538,39600,0.09)|TBILLYIELD(39538,39600,98.45)|YIELD(39493,42689,0.0575,95.04287,100,2,0)|YIELD(39493,42689,0.0575,95.04287,100,1,3)|YIELDDISC(39494,39508,99.795,100,2)|YIELDMAT(39522,39755,39394,0.0625,100.0123,0)|YIELD(39493,39600,0.0575,99,100,2,0)|TBILLPRICE(39538,40000,0.09)|YIELD(39493,42689,0.0575,-5,100,2,0)
DPRODUCT(M1:O6,"Cantidad",Q1:R3)|DSTDEV(M1:O6,"Cantidad",Q1:R3)|DSTDEVP(M1:O6,"Cantidad",Q1:R3)|DVAR(M1:O6,"Precio",Q1:R3)|DVARP(M1:O6,"Precio",Q1:R3)|DSTDEV(M1:O6,"Cantidad",Q1:R2)
BESSELI(1.5,1)|BESSELI(30,2)|BESSELJ(1.9,2)|BESSELJ(40,5)|BESSELJ(-1.9,1)|BESSELK(1.5,1)|BESSELK(8,3)|BESSELY(2.5,1)|BESSELY(30,0)|BESSELJ(1,-1)
BIN2HEX("11111011",4)|BIN2HEX("1111111111")|BIN2OCT("1001",3)|HEX2BIN("F",8)|HEX2BIN("FFFFFFFFFF")|HEX2OCT("3B4E")|OCT2BIN("7",3)|OCT2HEX("100",4)|HEX2BIN("FFF")|BIN2HEX("12")
_xlfn.BITAND(13,25)|_xlfn.BITOR(23,10)|_xlfn.BITXOR(5,3)|_xlfn.BITLSHIFT(4,2)|_xlfn.BITRSHIFT(13,2)|_xlfn.BITLSHIFT(4,-1)|_xlfn.BITAND(-1,2)|DELTA(5,4)|DELTA(5,5)|GESTEP(5,4)
COMPLEX(3,4)|COMPLEX(0,1)|COMPLEX(1,-1,"j")|COMPLEX(1,0)|COMPLEX(1,2,"k")|ERF(0.745)|ERF(0.5,1)|_xlfn.ERF.PRECISE(1)|ERFC(1)|_xlfn.ERFC.PRECISE(2)
IMABS("5+12i")|IMAGINARY("3+4i")|IMARGUMENT("3+4i")|IMCONJUGATE("3+4i")|IMCOS("1+i")|_xlfn.IMCOSH("4+3i")|_xlfn.IMCOT("4+3i")|_xlfn.IMCSC("4+3i")|_xlfn.IMCSCH("4+3i")|IMDIV("-238+240i","10+24i")
IMEXP("1+i")|IMLN("3+4i")|IMLOG10("3+4i")|IMLOG2("3+4i")|IMPOWER("2+3i",3)|IMPRODUCT("3+4i","5-3i")|IMPRODUCT("1+2i",30)|IMREAL("6-9i")|_xlfn.IMSEC("4+3i")|_xlfn.IMSECH("4+3i")
IMSIN("4+3i")|_xlfn.IMSINH("4+3i")|IMSQRT("1+i")|IMSUB("13+4i","5+3i")|IMSUM("3+4i","5-3i")|_xlfn.IMTAN("4+3i")|IMREAL("hola")|IMDIV("1+i","0")|IMLN("0")|IMSUM("1+2j","3+j")
CONVERT(1,"lbm","kg")|CONVERT(68,"F","C")|CONVERT(300,"K","F")|CONVERT(100,"km","mi")|CONVERT(1,"gal","l")|CONVERT(1,"HP","W")|CONVERT(1,"atm","Pa")|CONVERT(1,"cal","J")|CONVERT(1,"yr","day")|CONVERT(1,"kn","m/s")
CONVERT(1,"ft","sec")|CONVERT(1,"Mibyte","bit")|CONVERT(1,"ha","m2")|CONVERT(1,"T","ga")|CONVERT(1,"ang","nm")|CONVERT(1,"Nmi","m")|CONVERT(1,"tsp","ml")|CONVERT(1,"stone","g")|CONVERT(1,"ly","km")|CONVERT(5,"dyn","N")
EUROCONVERT(100,"ESP","EUR")|EUROCONVERT(1,"EUR","DEM")|EUROCONVERT(100,"FRF","DEM",TRUE)|EUROCONVERT(100,"FRF","DEM",FALSE,3)|EUROCONVERT(1,"XXX","EUR")
_xlfn.FORECAST.ETS(60,I1:I5,H1:H5,1)|_xlfn.FORECAST.ETS(70,G1:G5,H1:H5,1)|_xlfn.FORECAST.ETS.SEASONALITY(I1:I5,H1:H5)|_xlfn.FORECAST.ETS.CONFINT(60,I1:I5,H1:H5,0.95,1)|_xlfn.FORECAST.ETS.STAT(I1:I5,H1:H5,1,1)|_xlfn.FORECAST.ETS(60,I1:I5,H1:H5,-1)|_xlfn.ORG.OPENOFFICE.ERRORTYPE(K7)'''
bd = [('Producto', 'Cantidad', 'Precio'), ('pera', 10, 2), ('uva', 5, 3), ('pera', 7, 2.5), ('kiwi', 3, 4), ('uva', 8, 3)]
crit = [('Producto', 'Cantidad'), ('pera', '>6'), ('uva', None)]
formulas = [x for l in F.splitlines() for x in l.split('|')]
idioms = [x.split('\t') for x in pathlib.Path(__file__).with_name('formula_idioms.txt').read_text(encoding='utf-8').splitlines()]
formulas += [x[0] for x in idioms if x[0] not in formulas]
def celda(r, v):
    if v is None: return ''
    if v is True: return f'<c r="{r}" t="b"><v>1</v></c>'
    if isinstance(v, str): return f'<c r="{r}" t="inlineStr"><is><t>{v}</t></is></c>'
    return f'<c r="{r}"><v>{v}</v></c>'
# LibreOffice does not read these names as Excel writes them: it gets its own.
def para_lo(f):
    f = re.sub(r'_xlfn\.(IM[A-Z]+\()', r'\1', f)
    return f.replace('_xlfn.BINOM.DIST.RANGE(', 'B(').replace('BAHTTEXT(', '_xlfn.BAHTTEXT(')
def filas_con(formulas):
  filas = []
  flujo, hs, is_ = [-100, 30, 40, 50, 20], [10, 20, 30, 40, 50], [9, 8, 5, 3, 1]
  for i in range(max(len(formulas), 8)):
      c = ''
      if i < 8: c += ''.join(celda('ABCD'[k] + str(i + 1), v) for k, v in enumerate(datos[i]))
      if i < 5: c += celda(f'G{i+1}', flujo[i]) + celda(f'H{i+1}', hs[i]) + celda(f'I{i+1}', is_[i])
      if i < len(formulas): c += f'<c r="K{i+1}"><f>{html.escape(formulas[i], quote=False)}</f></c>'
      if i < len(bd): c += ''.join(celda('MNO'[k] + str(i + 1), v) for k, v in enumerate(bd[i]))
      if i < len(crit): c += ''.join(celda('QR'[k] + str(i + 1), html.escape(v) if isinstance(v, str) else v) for k, v in enumerate(crit[i]))
      filas.append(f'<row r="{i+1}">{c}</row>')
  return ''.join(filas)
def escribe(x, formulas):
  with zipfile.ZipFile(x, 'w') as z:
      z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
      R = '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
      z.writestr('_rels/.rels', f'{R}<Relationship Id="a" Type="{T}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
      z.writestr('xl/workbook.xml', f'<workbook {NS} xmlns:r="{T}"><sheets><sheet name="Datos" sheetId="1" r:id="a"/><sheet name="Otra" sheetId="2" r:id="b"/></sheets><definedNames><definedName name="doble">Datos!$A$1*2</definedName><definedName name="zona">Otra!$A$1:$A$3</definedName></definedNames></workbook>')
      z.writestr('xl/_rels/workbook.xml.rels', f'{R}<Relationship Id="a" Type="{T}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="b" Type="{T}/worksheet" Target="worksheets/sheet2.xml"/></Relationships>')
      z.writestr('xl/worksheets/sheet1.xml', f'<worksheet {NS}><sheetData>{filas_con(formulas)}</sheetData></worksheet>')
      z.writestr('xl/worksheets/sheet2.xml', f'<worksheet {NS}><sheetData><row r="1"><c r="A1"><v>5</v></c></row><row r="2"><c r="A2"><v>6</v></c></row><row r="3"><c r="A3"><v>7</v></c></row></sheetData></worksheet>')
x, y = d / 'formulas.xlsx', d / 'ours.xlsx'
escribe(x, [para_lo(f) for f in formulas])
escribe(y, formulas)
subprocess.run(['soffice', f'-env:UserInstallation=file://{d}/perfil', '--headless', '--convert-to', 'csv:Text - txt - csv (StarCalc):44,34,76,1,,3082,false,true,false,false,false,1', '--outdir', str(d), str(x)], check=True, capture_output=True, timeout=120)
subprocess.run([volcar, str(y), str(d)], check=True, capture_output=True)
lo = {i: r for i, r in enumerate(csv.reader(open(next(d.glob('formulas-*.csv')), encoding='utf-8')))}
of = {i: r for i, r in enumerate(csv.reader(open(d / '0.csv', encoding='utf-8')))}
def n(s):
    s = s.strip()
    # LibreOffice formats the result: percentages, dates and times.
    if s.endswith('%'):
        x = n(s[:-1])
        return None if x is None else x / 100
    m = re.fullmatch(r'(\d\d)/(\d\d)/(\d{4})', s)
    if s in ('00/01/1900', '29/02/1900'): return None  # only in Excel's calendar
    if m:
        import datetime
        d = (datetime.date(int(m[3]), int(m[2]), int(m[1])) - datetime.date(1899, 12, 30)).days
        return float(d - (d < 61))  # Excel counts a 29-2-1900 that never existed
    m = re.fullmatch(r'(\d+):(\d\d)(?::(\d\d))?', s)
    if m:
        return (int(m[1]) * 3600 + int(m[2]) * 60 + int(m[3] or 0)) / 86400
    # A complex number: the parts, with the decimal comma of the locale or without it.
    m = re.fullmatch(r'(-?[\d.,E+-]*?\d)([+-][\d.,]*(?:E[+-]\d+)?)([ij])', s)
    if m: return complex(n(m[1]) or 0, n(m[2] + '1' * (len(m[2]) == 1)) or 0)
    try: return float(s.replace('.', '').replace(',', '.').replace('E+', 'e') if s.count('.') and s.count(',') else s.replace(',', '.').replace('E+', 'e'))
    except ValueError: return None
# LibreOffice's own error codes and their Excel equivalent (as RustyOffice's es-ES output shows them).
ERR = {'Err:502': '#¡NUM!', 'Err:504': '#¡VALOR!', 'Err:533': '#¡CALC!'}
# Known differences: RustyOffice does what Excel does, since Excel is what wrote the file.
SABIDAS = {
    'COUNT(A1:D8)': 'LibreOffice counts TRUE as a number; Excel does not',
    'MROUND(-10,3)': 'Excel gives #NUM! with different signs; LibreOffice rounds',
    'WEEKNUM(C5)': 'Excel counts 31-12-2024 as week 53; LibreOffice, as week 1',
    'WEEKNUM(C5,2)': 'Excel counts 31-12-2024 as week 53; LibreOffice, as week 1',
    'CODE("ñ")': 'Excel uses Windows-1252; LibreOffice, the first UTF-8 byte',
    'CODE("€")': 'Excel uses Windows-1252; LibreOffice, the first UTF-8 byte',
    'TRUE>5': 'Excel ranks logical values above numbers',
    'SUM(A1,"2",TRUE)': 'Excel converts arguments typed by hand',
    'MAX("a",1)': 'Excel gives #VALUE!; LibreOffice, Err:504',
    'PERCENTRANK(A1:A8,200)': 'Excel gives #N/A outside the range',
    'NORMSINV(1)': 'Excel gives #NUM!',
    '_xlfn.PERCENTRANK.EXC(A1:A8,5)': 'Excel truncates to 3 digits (0.493); LibreOffice rounds',
    '_xlfn.PERCENTILE.EXC(A1:A8,0.05)': 'Excel gives #NUM!',
    '_xlfn.NUMBERVALUE("1.234,5")': 'Excel takes the separators from the locale (Spanish); LibreOffice, from the document',
    '_xlfn.VALUETOTEXT("hola",1)': 'LibreOffice does not have it',
    'TYPE(A1:A3)': 'Excel gives 64 (array); LibreOffice, #VALUE!',
    'TYPE(TRUE)': 'LibreOffice stores logical values as numbers',
    'COUNTIF(A1:A8,"<>7.5")': 'criterion with a decimal point: depends on the locale of whoever wrote it, not calculated',
    'MDETERM(H1:I3)': 'Excel gives #VALUE! when it is not square',
    'MMULT({1,2},{3,4})': 'Excel gives #VALUE! when the sizes do not match',
    'PROB({0,1},{0.2,0.3},1)': 'Excel gives #NUM! when the probabilities do not add up to 1',
    'JIS("ABC 12")': 'Excel widens the space too',
    'TBILLPRICE(39538,40000,0.09)': 'Excel gives #NUM! with more than a year',
    'COMPLEX(1,2,"k")': 'Excel gives #VALUE!',
    'EUROCONVERT(1,"XXX","EUR")': 'Excel gives #VALUE!',
    'CONVERT(1,"ft","sec")': 'Excel gives #N/A when the units do not measure the same',
    '_xlfn.FORECAST.ETS.CONFINT(60,I1:I5,H1:H5,0.95,1)': 'LibreOffice estimates it with random numbers; the formula is exact',
    **{f'CONVERT(1,"{a}","{b}")': 'the exact definition of the unit, as Excel; LibreOffice has fewer digits'
       for a, b in (('lbm', 'kg'), ('HP', 'W'), ('atm', 'Pa'), ('cal', 'J'), ('stone', 'g'), ('ly', 'km'))},
}
SABIDAS.update(x for x in idioms if len(x) == 2)
dif = sab = 0
for i, f in enumerate(formulas):
    a, b = lo[i][10], of[i][10]
    a = ERR.get(a, a)
    x1, x2 = n(a), n(b)
    if a == b or x1 is not None and x2 is not None and abs(x1 - x2) <= (2e-6 if 'E+' in b else 1e-8) * max(1, abs(x1)): continue
    if f in SABIDAS:
        sab += 1
        if '-v' in sys.argv: print(f'{f:50} known: {SABIDAS[f]}')
        continue
    dif += 1
    print(f'{f:50} LibreOffice {a!r:28} RustyOffice {b!r}')
print(f'{len(formulas)} formulas, {dif} differences, {sab} known (-v shows them)')
