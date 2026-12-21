"""Writes pivots.ods and pivots.xlsx with LibreOffice: a source sheet and pivot tables of several
kinds. Usage: python3 pivots.py OUTDIR PROFILEDIR"""
import subprocess, sys, time, uno
from com.sun.star.beans import PropertyValue
from com.sun.star.sheet.DataPilotFieldOrientation import ROW, COLUMN, PAGE, DATA
from com.sun.star.sheet.GeneralFunction import SUM, COUNT, AVERAGE
from com.sun.star.table import CellRangeAddress, CellAddress

out, prof = sys.argv[1], sys.argv[2]
p = subprocess.Popen(["timeout", "100", "soffice", f"-env:UserInstallation=file://{prof}", "--headless", "--norestore",
                      "--accept=pipe,name=pivots;urp;"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
ctx = uno.getComponentContext()
res = ctx.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", ctx)
for _ in range(80):
    try:
        c = res.resolve("uno:pipe,name=pivots;urp;StarOffice.ComponentContext")
        break
    except Exception:
        time.sleep(.5)
desk = c.ServiceManager.createInstanceWithContext("com.sun.star.frame.Desktop", c)
P = lambda n, v: PropertyValue(Name=n, Value=v)
d = desk.loadComponentFromURL("private:factory/scalc", "_blank", 0, (P("Hidden", True),))
s = d.Sheets.getByIndex(0)
s.Name = "Data"
head = ["Region", "Product", "Year", "Date", "Units", "Sales"]
rows = [head]
R, Q = ["North", "South", "East"], ["Pears", "Kiwis", "Plums", "Figs"]
for i in range(24):
    rows.append([R[i * 7 % 3], Q[i * 5 % 4], 2024 + i % 3, 45300 + i * 17, i % 5 + 1, (i * 37 % 90) + 10.5])
s.getCellRangeByName("A1:F25").setDataArray(tuple(tuple(r) for r in rows))
en = uno.createUnoStruct("com.sun.star.lang.Locale", "en", "US", "")
key = d.NumberFormats.queryKey("YYYY-MM-DD", en, False)
if key < 0:
    key = d.NumberFormats.addNew("YYYY-MM-DD", en)
s.getCellRangeByName("D2:D25").NumberFormat = key
d.Sheets.insertNewByName("Pivots", 1)
t = d.Sheets.getByIndex(1)
T = t.DataPilotTables
SRC = CellRangeAddress(0, 0, 0, 5, 24)


def new(name, col, row, fields, prepare=None, **props):
    x = T.createDataPilotDescriptor()
    x.setSourceRange(SRC)
    for k, v in props.items():
        setattr(x, k, v)
    fs = x.DataPilotFields
    for n, o, fun in fields:
        f = fs.getByName(n)
        f.Orientation = o
        if fun is not None:
            f.Function = fun
    if prepare:
        prepare(fs)
    T.insertNewByName(name, CellAddress(1, col, row), x)


def one(fs):
    fs.getByName("Product").Items.getByName("Figs").IsHidden = True
    fs.getByName("Year").Items.getByName("2025").IsHidden = True
new("By region", 0, 0, [("Region", ROW, None), ("Product", ROW, None), ("Year", PAGE, None), ("Units", DATA, COUNT), ("Sales", DATA, SUM)], one)


def two(fs):
    r = uno.createUnoStruct("com.sun.star.sheet.DataPilotFieldReference")
    r.ReferenceType = 6  # percentage of the row
    fs.getByName("Sales").Reference = r
    q = fs.getByName("Product")
    q.SortInfo = uno.createUnoStruct("com.sun.star.sheet.DataPilotFieldSortInfo", "", False, 1)
    fs.getByName("Region").Items.getByName("East").ShowDetail = True
new("Shares", 6, 0, [("Product", ROW, None), ("Region", COLUMN, None), ("Sales", DATA, SUM)], two, ColumnGrand=False)
new("Averages", 0, 40, [("Product", ROW, None), ("Region", ROW, None), ("Year", COLUMN, None), ("Sales", DATA, AVERAGE)], None, RowGrand=False, ShowFilterButton=False)
new("Months", 6, 40, [("Date", ROW, None), ("Sales", DATA, SUM)])
f = T.getByName("Months").DataPilotFields.getByName("Date")
g = uno.createUnoStruct("com.sun.star.sheet.DataPilotFieldGroupInfo")
g.HasAutoStart = g.HasAutoEnd = True
g.HasDateValues = True
g.GroupBy = 16  # months
f.createDateGroup(g)
for n, f in (("ods", "calc8"), ("xlsx", "Calc MS Excel 2007 XML")):
    d.storeToURL(f"file://{out}/pivots.{n}", (P("FilterName", f),))
d.close(True)
try:
    desk.terminate()
except Exception:
    pass
p.wait(30)
