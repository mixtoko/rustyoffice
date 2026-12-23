/// An XLSX with a control of each kind, some of them with their cells.
pub fn controls_sample() -> Vec<u8> {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kinds = [
        ("Checkbox", "Pagado & más", "<x:FmlaLink>$F$1</x:FmlaLink><x:Checked>1</x:Checked>"),
        ("Checkbox", "Sin celda", ""),
        ("Radio", "A", "<x:FmlaLink>$F$2</x:FmlaLink>"),
        ("Radio", "B", "<x:Checked>1</x:Checked>"),
        ("Button", "Ejecutar", ""),
        ("Label", "Una etiqueta", ""),
        ("GBox", "Grupo", ""),
        ("Drop", "", "<x:FmlaRange>$F$4:$F$6</x:FmlaRange><x:FmlaLink>$F$3</x:FmlaLink><x:Sel>3</x:Sel>"),
        ("List", "", "<x:FmlaRange>$F$4:$F$6</x:FmlaRange><x:Sel>2</x:Sel>"),
        ("Spin", "", "<x:Val>1</x:Val><x:Max>9</x:Max>"),
        ("Scroll", "", "<x:Val>5</x:Val><x:Min>1</x:Min><x:Max>10</x:Max>"),
    ];
    let shapes: String = kinds
        .iter()
        .enumerate()
        .map(|(i, (kind, text, more))| {
            let text = text.replace('&', "&amp;");
            format!("<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t201\" style=\"position:absolute;z-index:{}\"><v:textbox><div><font face=\"Tahoma\">{text}</font></div></v:textbox><x:ClientData ObjectType=\"{kind}\"><x:Anchor>1, 5, {}, 2, 3, 20, {}, 2</x:Anchor>{more}</x:ClientData></v:shape>", 1025 + i, i + 1, i * 3, i * 3 + 2)
        })
        .collect();
    let mut q = spreadsheet::blank::template("Hoja1");
    let mut put = |p: &str, a: &str, b: String| {
        let s = String::from_utf8(q.part(p).unwrap()).unwrap();
        assert!(s.contains(a), "{p}");
        q.set(p, s.replacen(a, &b, 1).into_bytes());
    };
    let text = |c: &str, t: &str| format!("<c r=\"{c}\" t=\"inlineStr\"><is><t>{t}</t></is></c>");
    put("xl/worksheets/sheet1.xml", "<sheetData/>", format!("<sheetData><row r=\"1\"><c r=\"F1\" t=\"b\"><v>1</v></c></row><row r=\"2\"><c r=\"F2\"><v>2</v></c></row><row r=\"3\"><c r=\"F3\"><v>3</v></c></row><row r=\"4\">{}</row><row r=\"5\">{}</row><row r=\"6\">{}</row></sheetData>", text("F4", "uno"), text("F5", "dos"), text("F6", "tres")));
    put("xl/worksheets/sheet1.xml", "</worksheet>", format!("<legacyDrawing xmlns:r=\"{R}\" r:id=\"v\"/></worksheet>"));
    put("[Content_Types].xml", "</Types>", "<Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/></Types>".into());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/vmlDrawing1.vml\"/></Relationships>").into_bytes());
    q.set("xl/drawings/vmlDrawing1.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><v:shapetype id=\"_x0000_t201\" coordsize=\"21600,21600\" o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\"/>{shapes}</xml>").into_bytes());
    q.write().unwrap()
}
