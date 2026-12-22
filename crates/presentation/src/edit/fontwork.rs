//! Fontwork: shapes whose text is bent along a text warp, as Insert > Fontwork makes them, and
//! the warp of a shape changed by its handles.
use super::*;
use super::frame::BODY_ORDER;
use render::fontwork::Style;


/// The paint of a gallery style, as the properties of a run (outline, fill, shadow).
fn run_paint(s: &Style, a: &str) -> String {
    let rgb = |c: u32| format!("<{a}:srgbClr val=\"{:06X}\"/>", c & 0xFF_FFFF);
    let mut o = String::new();
    if let Some(c) = s.outline {
        o += &format!("<{a}:ln w=\"9525\"><{a}:solidFill>{}</{a}:solidFill></{a}:ln>", rgb(c));
    }
    if s.fill.0 == s.fill.1 {
        o += &format!("<{a}:solidFill>{}</{a}:solidFill>", rgb(s.fill.0));
    } else {
        o += &format!("<{a}:gradFill rotWithShape=\"1\"><{a}:gsLst><{a}:gs pos=\"0\">{}</{a}:gs><{a}:gs pos=\"100000\">{}</{a}:gs></{a}:gsLst><{a}:lin ang=\"5400000\" scaled=\"0\"/></{a}:gradFill>", rgb(s.fill.0), rgb(s.fill.1));
    }
    if s.shadow {
        o += &format!("<{a}:effectLst><{a}:outerShdw blurRad=\"25400\" dist=\"50800\" dir=\"2700000\" algn=\"tl\" rotWithShape=\"0\"><{a}:srgbClr val=\"000000\"><{a}:alpha val=\"40000\"/></{a}:srgbClr></{a}:outerShdw></{a}:effectLst>");
    }
    o
}

impl Editor {
    /// The fontwork shape shown as plain text, to type in it; `None` bends them all.
    pub fn set_flat(&mut self, id: Option<u32>) {
        self.reader.flat = id;
    }
    pub fn flat(&self) -> Option<u32> {
        self.reader.flat
    }
    /// A new fontwork shape with `text` in the gallery style `s`, in the box `c`.
    pub fn insert_fontwork(&mut self, i: usize, s: &Style, text: &str, c: [f32; 4]) -> R<u32> {
        let lang = crate::text_language();
        if !render::fontwork::is_warp(s.preset) {
            return Err("no es un estilo de Fontwork".into());
        }
        let xf = xfrm_xml(c);
        let text: String = text.chars().filter(|c| !c.is_control()).take(render::fontwork::MAX_CHARS).collect();
        let text = if text.trim().is_empty() { "Fontwork".to_string() } else { text };
        // Along a path the letters keep their size: as large as the path is long. Between two
        // paths they are stretched, and the size only matters for the gaps between lines.
        let length = match s.preset {
            "textArchUp" | "textArchDown" | "textButton" => std::f32::consts::FRAC_PI_4 * (c[2] + c[3]),
            "textCircle" => std::f32::consts::FRAC_PI_2 * (c[2] + c[3]) * 0.8,
            _ => 0.,
        };
        let size = if length > 0. { (length / (text.chars().count().max(1) as f32 * 0.62)).min(c[3] * 0.5).clamp(8., 200.) } else { 44. };
        let sz = (size * 100.).round() as i64;
        self.put(i, |p, a, _, n| {
            let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
            let paint = run_paint(s, a);
            let rpr = |tag: &str, inner: &str| format!("<{a}:{tag} lang=\"{lang}\" sz=\"{sz}\" b=\"1\" dirty=\"0\">{paint}{inner}</{a}:{tag}>");
            let font = format!("<{a}:latin typeface=\"Liberation Sans\"/>");
            format!(
                "<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"Fontwork {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{xf}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom><{a}:noFill/></{p}:spPr><{p}:txBody><{a}:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\" rtlCol=\"0\"><{a}:prstTxWarp prst=\"{}\"><{a}:avLst/></{a}:prstTxWarp><{a}:noAutofit/></{a}:bodyPr><{a}:lstStyle/><{a}:p><{a}:pPr algn=\"ctr\"/><{a}:r>{}<{a}:t>{}</{a}:t></{a}:r>{}</{a}:p></{p}:txBody></{p}:sp>",
                s.preset,
                rpr("rPr", &font),
                ooxml::tree::escape(&text),
                rpr("endParaRPr", &font)
            )
        })
    }
    /// Changes how the text of shape `id` is bent: `preset` with these adjust values, or plain
    /// text with `None`.
    pub fn set_warp(&mut self, i: usize, id: u32, preset: Option<&str>, adj: &[(String, f64)]) -> R<()> {
        if preset.is_some_and(|p| !render::fontwork::is_warp(p)) {
            return Err("no es un estilo de Fontwork".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let body = Self::body(&mut x.0, id, 0)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let Some(mut tx) = x.0.root.find(body).cloned() else { return Err("esta forma no tiene texto".into()) };
            if tx.child("bodyPr").is_none() {
                let b = x.0.new(&format!("{pa}:bodyPr"));
                tx.children.insert(0, Child::E(b));
            }
            let warp = preset.map(|p| {
                let gds: String = adj.iter().filter(|a| a.1.is_finite()).take(8).map(|(k, v)| format!("<{pa}:gd name=\"{}\" fmla=\"val {}\"/>", ooxml::tree::escape(k), v.round() as i64)).collect();
                x.0.from_text(&format!("<{pa}:prstTxWarp prst=\"{p}\"><{pa}:avLst>{gds}</{pa}:avLst></{pa}:prstTxWarp>"))
            });
            let b = tx.child_mut("bodyPr").expect("bodyPr");
            b.remove("prstTxWarp");
            if let Some(w) = warp {
                insert(b, w, BODY_ORDER);
            }
            if let Some(t) = x.0.root.find_mut(body) {
                *t = tx;
            }
            Ok(())
        })
    }
}
