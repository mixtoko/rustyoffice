//! A workbook with the charts of Office 2016 as Excel leaves them: where the data is, each chart has
//! the name of a hidden name that says it, and nothing of what the cells had.

/// `parts` are those of an XLSX, by name. Returns how many names there are now.
pub fn like_excel(parts: &mut [(String, Vec<u8>)]) -> usize {
    let mut names = String::new();
    let mut n = 0;
    for (_, b) in parts.iter_mut().filter(|p| p.0.to_lowercase().starts_with("xl/charts/chartex")) {
        let s = String::from_utf8(std::mem::take(b)).unwrap();
        let mut o = String::new();
        let mut rest = &s[..];
        while let Some(i) = rest.find("<cx:f") {
            let from = i + rest[i..].find('>').unwrap() + 1;
            let to = from + rest[from..].find("</cx:f>").unwrap();
            o += &rest[..from];
            o += &format!("_xlchart.v1.{n}</cx:f>");
            names += &format!("<definedName name=\"_xlchart.v1.{n}\" hidden=\"1\">{}</definedName>", &rest[from..to]);
            n += 1;
            rest = &rest[to + "</cx:f>".len()..];
            // Its points, up to the end of the dimension.
            let data = ["</cx:strDim>", "</cx:numDim>"].iter().filter_map(|e| rest.find(e)).min();
            if let Some(end) = data.filter(|e| rest.starts_with("<cx:lvl") && !rest[..*e].contains("<cx:f")) {
                rest = &rest[end..];
            }
        }
        *b = (o + rest).into_bytes();
    }
    let (_, b) = parts.iter_mut().find(|p| p.0 == "xl/workbook.xml").unwrap();
    let mut s = String::from_utf8(std::mem::take(b)).unwrap();
    match s.find("</definedNames>") {
        Some(i) => s.insert_str(i, &names),
        None => {
            let i = s.find("</sheets>").unwrap() + "</sheets>".len();
            s.insert_str(i, &format!("<definedNames>{names}</definedNames>"));
        }
    }
    *b = s.into_bytes();
    n
}
