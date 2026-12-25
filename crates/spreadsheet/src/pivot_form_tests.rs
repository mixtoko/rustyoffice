use super::super::tests::{grid, workbook, SALES};
use super::super::{compute, Data, Function};
use super::*;
use crate::edit::Editor;
use crate::pivot_edit::Target;
use crate::{Range, Workbook};

fn def(shape: Shape) -> Definition {
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    (d.rows, d.values) = (vec![0, 1], vec![Data::new(2, Function::Sum)]);
    d.form.shape = shape;
    d
}
fn rows(l: &Workbook, d: &Definition) -> Vec<String> {
    grid(&compute(l, d).unwrap()).iter().map(|r| r.join("|")).collect()
}
fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let b = e.bytes(l).unwrap();
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b, false).unwrap())
}

#[test]
fn compact() {
    let (l, _) = workbook(SALES);
    let mut d = def(Shape::Compact);
    assert_eq!(rows(&l, &d), ["Etiquetas de fila|Suma de Ventas", "Este|7", "Uvas|7", "Norte|16", "Peras|11", "Uvas|5", "Sur|23", "Kiwis|3", "Peras|20", "Total general|46"]);
    let c = compute(&l, &d).unwrap();
    let far = |f: u32| c.cells.iter().find(|x| (x.0, x.1) == (f, 0)).unwrap().3;
    assert_eq!((c.header, far(1).indent, far(1).bold, far(2).indent, far(2).bold), ((1, 1, 1), Some(0), true, Some(1), false));
    assert_eq!((c.labels[&(1, 0)].0, c.labels[&(2, 0)].0), (0, 1));
    // Below, the item has nothing in its row; without subtotals either.
    d.form.top = false;
    assert_eq!(rows(&l, &d)[1..5], ["Este|", "Uvas|7", "Este Total|7", "Norte|"]);
    d.form.subtotal = false;
    assert_eq!(rows(&l, &d)[1..5], ["Este|", "Uvas|7", "Norte|", "Peras|11"]);
    // Folded it is a row with its value.
    d.collapsed.insert(0, ["norte".to_string()].into());
    assert_eq!(rows(&l, &d)[1..5], ["Este|", "Uvas|7", "Norte|16", "Sur|"]);
    // The names of the columns are one too, and so are those somebody wrote.
    (d.rows, d.columns) = (vec![0], vec![1]);
    d.collapsed.clear();
    assert_eq!(rows(&l, &d)[..3], ["Suma de Ventas|Etiquetas de columna|||", "Etiquetas de fila|Kiwis|Peras|Uvas|Total general", "Este|||7|7"]);
    d.captions = Captions { rows: Some("Zona".into()), columns: Some("Fruta".into()), total: Some("Todo".into()) };
    assert_eq!(rows(&l, &d)[..2], ["Suma de Ventas|Fruta|||", "Zona|Kiwis|Peras|Uvas|Todo"]);
}

#[test]
fn outline_repeated_and_blank() {
    let (l, _) = workbook(SALES);
    let mut d = def(Shape::Outline);
    assert_eq!(rows(&l, &d)[..5], ["Región|Producto|Suma de Ventas", "Este||7", "|Uvas|7", "Norte||16", "|Peras|11"]);
    (d.form.repeat, d.form.blank) = (true, true);
    assert_eq!(rows(&l, &d)[1..7], ["Este||7", "Este|Uvas|7", "||", "Norte||16", "Norte|Peras|11", "Norte|Uvas|5"]);
    assert_eq!(rows(&l, &d)[7..], ["||", "Sur||23", "Sur|Kiwis|3", "Sur|Peras|20", "||", "Total general||46"]);
    d.form.shape = Shape::Tabular;
    assert_eq!(rows(&l, &d)[1..7], ["Este|Uvas|7", "Este Total||7", "||", "Norte|Peras|11", "Norte|Uvas|5", "Norte Total||16"]);
    // The outer labels are also in the empty rows of the inner items.
    d.rows = vec![0, 1, 3];
    assert_eq!(rows(&l, &d)[1..6], ["Este|Uvas|(vacío)|7", "Este|Uvas Total||7", "Este|||", "Este Total|||7", "|||"]);
    // Three fields, the first alone in its column and the others together.
    d.forms.insert(1, Form { shape: Shape::Compact, ..Form::default() });
    d.form.blank = false;
    assert_eq!(rows(&l, &d)[..5], ["Región|Producto|Suma de Ventas", "Este|Uvas|7", "Este|(vacío)|7", "Este Total||7", "Norte|Peras|11"]);
}

/// The row over several values can be hidden, as in the tables that Excel makes now.
#[test]
fn without_the_row_of_the_values() {
    let (l, _) = workbook(SALES);
    let mut d = def(Shape::Compact);
    d.values.push(Data::new(3, Function::Count));
    assert_eq!(rows(&l, &d)[..2], ["|Valores|", "Etiquetas de fila|Suma de Ventas|Cuenta de Unidades"]);
    d.values_row = false;
    assert_eq!(rows(&l, &d)[..2], ["Etiquetas de fila|Suma de Ventas|Cuenta de Unidades", "Este|7|"]);
    assert_eq!(compute(&l, &d).unwrap().header, (0, 1, 1));
}

#[test]
fn saved_and_read_again() {
    let (mut l, mut e) = workbook(SALES);
    let mut all = vec![];
    for shape in Shape::ALL {
        for k in 0..16 {
            let mut d = def(shape);
            d.form = Form { shape, subtotal: k & 1 > 0, top: k & 2 > 0, repeat: k & 4 > 0, blank: k & 8 > 0 };
            all.push(d);
        }
    }
    // One field that is not as the others, and a column with two levels.
    let mut d = def(Shape::Compact);
    (d.rows, d.columns) = (vec![1], vec![0, 3]);
    all.push(d);
    let mut d = def(Shape::Outline);
    d.forms.insert(1, Form { subtotal: false, ..d.form });
    d.rows = vec![0, 1, 3];
    d.captions.total = Some("Todo".into());
    all.push(d);
    e.create_pivot(&mut l, &all[0], Target::Cell(0, 0, 6)).unwrap();
    let seen = |l: &Workbook| (0..40).map(|f| (6..14).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>()).collect::<Vec<_>>();
    for d in &all {
        e.change_pivot(&mut l, 0, 0, d).unwrap();
        let was = seen(&l);
        let (mut l2, mut e2) = reread(&mut e, &l);
        assert_eq!(&e2.read_pivot(&l2, 0, 0).unwrap(), d);
        // Refreshed it is the same, with what each row is of.
        e2.refresh_pivot(&mut l2, 0, 0).unwrap();
        assert_eq!(seen(&l2), was);
        assert_eq!(&e2.read_pivot(&l2, 0, 0).unwrap(), d);
        let part = |e: &mut Editor| String::from_utf8(e.package.part("xl/pivotTables/pivotTable1.xml").unwrap()).unwrap();
        let (a, b) = (part(&mut e), part(&mut e2));
        assert!(a.contains("<rowItems ") && a == b, "{a}\n{b}");
    }
    for d in all.iter().rev().skip(1) {
        e.undo(&mut l, false).unwrap();
        assert_eq!(&e.read_pivot(&l, 0, 0).unwrap(), d);
    }
}

/// As Excel writes them.
#[test]
fn what_each_row_is_of() {
    let (mut l, mut e) = workbook(SALES);
    let mut d = def(Shape::Compact);
    (d.form.top, d.form.blank) = (false, true);
    d.hidden.insert(0, ["sur".to_string()].into());
    d.columns = vec![3];
    d.hidden.insert(3, ["1".to_string(), "3".into(), "".into()].into());
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let mut x = String::from_utf8(e.package.part("xl/pivotTables/pivotTable1.xml").unwrap()).unwrap();
    x = x[x.find("<rowItems").unwrap()..x.find("</colItems>").unwrap()].to_string();
    assert_eq!(x, "<rowItems count=\"5\"><i><x v=\"1\"/></i><i r=\"1\"><x v=\"1\"/></i><i t=\"default\"><x v=\"1\"/></i><i t=\"blank\"><x v=\"1\"/></i><i t=\"grand\"><x/></i></rowItems>\
        <colFields count=\"1\"><field x=\"3\"/></colFields><colItems count=\"2\"><i><x v=\"4\"/></i><i t=\"grand\"><x/></i>");
    d.values.push(Data::new(3, Function::Count));
    d.columns.clear();
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    let x = String::from_utf8(e.package.part("xl/pivotTables/pivotTable1.xml").unwrap()).unwrap();
    assert!(x.contains("<colItems count=\"2\"><i><x/></i><i i=\"1\"><x v=\"1\"/></i></colItems>"), "{x}");
}

/// What is asked of a table is found in all the forms.
#[test]
fn values_are_found() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(Shape::Tabular), Target::Cell(0, 10, 0)).unwrap();
    for shape in Shape::ALL {
        for (top, repeat, blank) in [(true, false, false), (false, true, false), (true, true, true)] {
            let mut d = def(shape);
            (d.form.top, d.form.repeat, d.form.blank) = (top, repeat, blank);
            e.change_pivot(&mut l, 0, 0, &d).unwrap();
            let (l2, _) = reread(&mut e, &l);
            for l in [&l, &l2] {
                let ask = |f: &str| crate::eval::Ctx::new(l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile(&format!("GETPIVOTDATA(\"Ventas\",A11{f})")).unwrap()).unwrap();
                let n = crate::eval::Value::Num;
                assert_eq!((ask(""), ask(",\"Región\",\"Sur\""), ask(",\"Región\",\"Norte\",\"Producto\",\"Peras\"")), (n(46.), n(23.), n(11.)), "{:?}", d.form);
            }
        }
    }
}

/// Rows of the source with new items: a refreshed table still knows what its rows are of.
#[test]
fn new_items_after_refreshing() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(Shape::Compact), Target::Cell(0, 0, 6)).unwrap();
    e.write(&mut l, 0, vec![(3, 0, "Centro".into())]).unwrap();
    e.refresh_pivot(&mut l, 0, 0).unwrap();
    assert_eq!((l.visible(&l.sheets[0], 1, 6), l.visible(&l.sheets[0], 2, 6)), ("Centro".into(), "Uvas".into()));
    assert_eq!(l.sheets[0].pivot_layouts.len(), 1);
    assert_eq!(e.read_pivot(&l, 0, 0).unwrap(), def(Shape::Compact));
}
