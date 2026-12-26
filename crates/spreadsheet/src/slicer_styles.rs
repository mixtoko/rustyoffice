//! Slicer styles a workbook brings besides the built-in ones, and new ones made from a colour.
use crate::clip_table::escape;
use crate::edit::{Editor, R};
use crate::slicers::Settings;
use crate::slicers_edit::{add_extension, M};
use crate::styles::{Dxf, Styles};
use crate::stylize::Sheets;
use crate::Workbook;
use ooxml::theme::Color;
use ooxml::xml::Node;
use std::collections::HashSet;

const X14: &str = crate::slicers::X14;
/// Extensions of the styles part: the formats of the buttons, and the styles that use them.
const DXFS: &str = "{46F421CA-312F-682f-3DD2-61675219B42D}";
const STYLES: &str = "{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}";
const MAX_STYLES: usize = 500;

/// How a style of the workbook paints a slicer. What is `None`, it does not say.
#[derive(Clone, Debug, Default)]
pub struct SlicerStyle {
    pub name: String,
    pub whole: Option<Dxf>,
    pub header: Option<Dxf>,
    /// Buttons that are chosen or not, with data or without.
    pub on: Option<Dxf>,
    pub off: Option<Dxf>,
    pub on_empty: Option<Dxf>,
    pub off_empty: Option<Dxf>,
}

pub(crate) fn read(e: &Styles, n: &Node) -> Vec<SlicerStyle> {
    let ext = |uri: &str| n.child("extLst").and_then(|x| x.children.iter().find(|x| x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(uri))));
    let Some(list) = ext(STYLES).and_then(|x| x.child("slicerStyles")) else { return vec![] };
    let formats: Vec<Dxf> = ext(DXFS).and_then(|x| x.child("dxfs")).map(|x| x.children.iter().map(|d| e.read_dxf(d)).collect()).unwrap_or_default();
    // The frame and the title are in the list of table styles, under the same name.
    let whole: Vec<&Node> = n.child("tableStyles").map(|x| x.all_items("tableStyle").collect()).unwrap_or_default();
    list.all_items("slicerStyle")
        .take(MAX_STYLES)
        .filter_map(|s| {
            let name = s.attr("name")?.to_string();
            let own = |t: &str| s.child("slicerStyleElements").and_then(|x| x.all_items("slicerStyleElement").find(|x| x.attr("type") == Some(t))).and_then(|x| formats.get(x.num::<usize>("dxfId")?).cloned());
            let table = whole.iter().find(|t| t.attr("name") == Some(&name));
            let of = |t: &str| table.and_then(|x| x.all_items("tableStyleElement").find(|x| x.attr("type") == Some(t))).and_then(|x| e.dxf.get(x.num::<usize>("dxfId")?).cloned());
            Some(SlicerStyle {
                whole: of("wholeTable"),
                header: of("headerRow"),
                on: own("selectedItemWithData"),
                off: own("unselectedItemWithData"),
                on_empty: own("selectedItemWithNoData"),
                off_empty: own("unselectedItemWithNoData"),
                name,
            })
        })
        .collect()
}

/// A colour nearer to white.
pub fn lighten(c: Color, k: f32) -> Color {
    [16, 8, 0].iter().fold(0, |o, s| {
        let v = (c >> s & 255) as f32;
        o | ((v + (255. - v) * k) as u32) << s
    })
}
/// The letters that are read best on that background.
pub fn letters_on(c: Color) -> Color {
    let l = [(16, 0.299), (8, 0.587), (0, 0.114)].iter().map(|(s, k)| (c >> s & 255) as f32 * k).sum::<f32>();
    if l > 150. { 0x202020 } else { 0xFFFFFF }
}

impl Sheets {
    /// A new style with the buttons that are chosen in that colour.
    fn slicer_style(&mut self, name: &str, color: Color) -> R<()> {
        let color = ooxml::theme::picked::plain(color);
        let p = match self.tree.root.prefix() {
            "" => String::new(),
            p => format!("{p}:"),
        };
        let edge = |c: Color| ["left", "right", "top", "bottom"].map(|s| format!("<{p}{s} style=\"thin\"><{p}color rgb=\"FF{c:06X}\"/></{p}{s}>")).concat();
        let line = lighten(color, 0.4);
        let whole = self.tree.from_text(&format!("<{p}dxf><{p}font><{p}color rgb=\"FF202020\"/></{p}font><{p}border>{}</{p}border></{p}dxf>", edge(line)));
        let header = self.tree.from_text(&format!("<{p}dxf><{p}font><{p}b/><{p}color rgb=\"FF202020\"/></{p}font><{p}border><{p}bottom style=\"thin\"><{p}color rgb=\"FF{line:06X}\"/></{p}bottom></{p}border></{p}dxf>"));
        let (whole, header) = (self.add_dxf(whole)?, self.add_dxf(header)?);
        self.add_table_style(&format!("<{p}tableStyle name=\"{}\" pivot=\"0\" table=\"0\" count=\"2\"><{p}tableStyleElement type=\"wholeTable\" dxfId=\"{whole}\"/><{p}tableStyleElement type=\"headerRow\" dxfId=\"{header}\"/></{p}tableStyle>", escape(name)));
        let first = self.tree.root.child("extLst").and_then(|x| x.elems().find(|x| x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(DXFS)))).and_then(|x| x.child("dxfs")).map_or(0, |x| x.elems().count());
        let grey = 0x959595;
        let kinds = [
            ("unselectedItemWithData", 0xFFFFFF, 0x202020, 0xCCCCCC),
            ("selectedItemWithData", color, letters_on(color), line),
            ("unselectedItemWithNoData", 0xFFFFFF, grey, 0xE0E0E0),
            ("selectedItemWithNoData", lighten(color, 0.7), grey, line),
        ];
        let mut elements = String::new();
        for (k, (kind, back, letters, border)) in kinds.into_iter().enumerate() {
            let x = format!("<dxf xmlns=\"{M}\"><font><color rgb=\"FF{letters:06X}\"/></font><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{back:06X}\"/><bgColor rgb=\"FF{back:06X}\"/></patternFill></fill><border>{}</border></dxf>", edge(border).replace(&format!("<{p}"), "<").replace(&format!("</{p}"), "</"));
            add_extension(&mut self.tree, DXFS, ("x14", X14), "dxfs", &x);
            elements += &format!("<x14:slicerStyleElement type=\"{kind}\" dxfId=\"{}\"/>", first + k);
        }
        add_extension(&mut self.tree, STYLES, ("x14", X14), "slicerStyles", &format!("<x14:slicerStyle xmlns:x14=\"{X14}\" name=\"{}\"><x14:slicerStyleElements>{elements}</x14:slicerStyleElements></x14:slicerStyle>", escape(name)));
        for x in self.tree.root.child_mut("extLst").into_iter().flat_map(|x| x.elems_mut()) {
            if let Some(l) = x.child_mut("dxfs") {
                let n = l.elems().count();
                l.set_attr("count", &n.to_string());
            }
            if let Some(l) = x.child_mut("slicerStyles") {
                if l.attr("defaultSlicerStyle").is_none() {
                    l.set_attr("defaultSlicerStyle", crate::slicers::DEFAULT_STYLE);
                }
            }
        }
        self.forget_said();
        self.is_modified = true;
        Ok(())
    }
}

impl Editor {
    /// Changes a slicer and gives it a style of its own made from a colour, named `base` and a number.
    pub fn paint_slicer(&mut self, l: &mut Workbook, i: usize, o: usize, new: &Settings, base: &str, color: Color) -> R<()> {
        self.whole(l, (i, crate::Range::single(0, 0)), |e, l| {
            let used: HashSet<String> = l.styles.slicer_styles.iter().map(|s| s.name.to_lowercase()).collect();
            let name = (1..).map(|n| format!("{base} {n}")).find(|n| !used.contains(&n.to_lowercase())).unwrap_or_default();
            e.with_dxfs(l, |t| t.slicer_style(&name, color).map(|_| 0))?;
            let new = Settings { style: Some(name), ..new.clone() };
            e.unrecorded(|e| e.change_slicer(l, i, o, &new))
        })
    }
}
