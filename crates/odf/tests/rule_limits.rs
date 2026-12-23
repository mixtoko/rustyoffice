//! The limits chosen for colour scales, data bars and icon sets come back the same from ODS.
use spreadsheet::rules::{AxisPlace, Bar, Definition, Limit, NewRule, RuleSource};
use spreadsheet::{edit::Editor, Range, Workbook};

fn read(b: Vec<u8>) -> (Editor, Workbook) {
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (Editor::from_package(q).unwrap(), l)
}

#[test]
fn limits_through_ods() {
    let (mut e, mut l) = read(spreadsheet::blank::template("Hoja1").write().unwrap());
    e.write(&mut l, 0, (0..5).map(|f| (f, 0, (f * 10).to_string())).collect()).unwrap();
    let def = |kind: &str| Definition { kind: kind.into(), ..Default::default() };
    let v = vec![
        Definition { colors: vec![0xFF0000, 0xFFFF00, 0x00FF00], limits: vec![Limit::new("num", "5"), Limit::new("percentile", "40"), Limit::new("formula", "$A$4+1")], ..def("colorScale") },
        Definition { colors: vec![0x638EC6], limits: vec![Limit::new("num", "-10"), Limit::new("percent", "90")], bar: Some(Bar { negative: 0x112233, axis: 0x445566, place: AxisPlace::Middle, gradient: false, length: [5., 80.], ..Default::default() }), icon_only: true, ..def("dataBar") },
        Definition { colors: vec![0x638EC6], limits: vec![Limit::new("autoMin", ""), Limit::new("autoMax", "")], bar: Some(Bar::default()), ..def("dataBar") },
        Definition { icons: "3Flags".into(), limits: vec![Limit::new("percent", "0"), Limit::new("num", "20"), Limit { past: true, ..Limit::new("num", "30") }], ..def("iconSet") },
    ];
    let rules = v.iter().map(|d| NewRule { ranges: vec![Range::read("A1:A5").unwrap()], source: RuleSource::New(d.clone(), None) }).collect();
    e.conditional(&mut l, 0, rules).unwrap();
    let ods = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
    let (_, back) = read(odf::sheets::to_xlsx(&ods).unwrap().bytes);
    let got = &back.sheets[0].conditional;
    assert_eq!(got.len(), v.len());
    for (d, c) in v.iter().zip(got) {
        assert_eq!((&c.def.kind, &c.def.limits, &c.def.bar, c.def.icon_only, &c.def.colors), (&d.kind, &d.limits, &d.bar, d.icon_only, &d.colors));
    }
}
