//! Page layout of a section: text in columns, and the colour of the pages.
use super::*;

const SECTPR_ORDER: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

/// What goes before `displayBackgroundShape` in the settings.
const BEFORE_BACKGROUND: &[&str] = &["writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries"];

impl Editor {
    pub(super) fn settings_part(&mut self) -> R<usize> {
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let p = match self.part_of("settings") {
            Some(p) => p,
            None => self.read_part("settings", "settings", &is_blank)?.0,
        };
        self.load_part(&p).ok_or_else(|| "no se pueden leer los ajustes".into())
    }
    /// Text of the cursor's section in `n` columns (1 to 4), with a gap of 1.25 cm.
    pub fn section_columns(&mut self, sel: Selection, n: u8) -> R<Selection> {
        let n = n.clamp(1, 4);
        self.in_section(sel, |e, s| {
            s.remove("cols");
            let c = e.e("cols", &[("space", "708"), ("num", &n.to_string())]);
            insert(s, c, SECTPR_ORDER);
            Ok(())
        })
    }
    /// Colour of all the pages; `None` leaves them white.
    pub fn page_color(&mut self, sel: Selection, color: Option<u32>) -> R<Selection> {
        // Other programs only show it with this setting.
        let settings = if color.is_some() { self.settings_part().ok() } else { None };
        self.step(sel, false, |e| {
            if let Some(i) = settings {
                let r = &e.others[i].tree.root;
                if r.child("displayBackgroundShape").is_none() && r.prefix() == e.pre {
                    let id = r.id;
                    let k = r.children.iter().rposition(|h| matches!(h, Child::E(x) if BEFORE_BACKGROUND.contains(&x.local()))).map_or(0, |k| k + 1);
                    let x = e.e("displayBackgroundShape", &[]);
                    e.subst(id, k, 0, vec![Child::E(x)]);
                }
            }
            let r = &e.tree.root;
            let id = r.id;
            let i = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("background")));
            let new: Vec<Child> = color.map(|c| Child::E(e.e("background", &[("color", &format!("{c:06X}"))]))).into_iter().collect();
            match i {
                Some(i) => e.subst(id, i, 1, new),
                None => {
                    if new.is_empty() {
                        return Ok(sel);
                    }
                    e.subst(id, 0, 0, new)
                }
            }
            Ok(sel)
        })
    }
}
