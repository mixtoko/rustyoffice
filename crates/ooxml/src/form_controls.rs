//! The form controls of a sheet (check boxes, buttons, lists…). Their box and what they say are in
//! the VML drawing the sheet shares with its notes; from Excel 2010 on, what they do is also in a
//! part of each one (`ctrlProp`), which is the one that counts.
use crate::shared_parts::SharedParts;
use crate::xml::Node;
use crate::signature_line::SignatureLine;
use crate::{Error, Package, Relationships};

/// Controls of a sheet that are read, and letters of each one.
pub const MAX: usize = 2_000;
const MAX_TEXT: usize = 2_000;
/// Letters of a formula or a name that say something.
const MAX_FORMULA: usize = 1_000;
/// What the pictures of the lines to sign on of a sheet may take, all together.
const MAX_PICTURES: usize = 64 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Check,
    Radio,
    Button,
    Label,
    Group,
    List,
    Drop,
    Spin,
    Scroll,
    Edit,
    /// A document inside of the sheet (see [`crate::sheet_objects`]): its program is the text, and
    /// the file it is linked to, the link.
    Object,
    /// A line to sign on: `signature` says for whom.
    Signature,
}
impl Kind {
    /// Of those that are only a picture over the cells, which are not a control of a form.
    pub fn is_picture(self) -> bool {
        matches!(self, Kind::Object | Kind::Signature)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Off,
    On,
    Mixed,
}
impl State {
    /// As the drawing writes it, and as its part does.
    pub fn code(self) -> &'static str {
        ["0", "1", "2"][self as usize]
    }
    pub fn word(self) -> &'static str {
        ["Unchecked", "Checked", "Mixed"][self as usize]
    }
    fn read(s: &str) -> State {
        match s.trim() {
            "1" | "Checked" => State::On,
            "2" | "Mixed" => State::Mixed,
            _ => State::Off,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub kind: Kind,
    /// Column, pixels in it, row and pixels in it of its top left corner, and of the other one.
    pub anchor: [u32; 8],
    pub text: String,
    pub state: State,
    /// The cell it changes, and the cells with what a list has, as formulas.
    pub link: String,
    pub source: String,
    /// The one chosen in a list, from 1.
    pub chosen: u32,
    /// Value, least and most of a bar.
    pub value: [i32; 3],
    /// How much a bar moves with its arrows, and when pressed beside them.
    pub step: [i32; 2],
    /// A list where several can be chosen, and which ones are, from 1 and in order. Its cell does
    /// not say them.
    pub multi: bool,
    pub picked: Vec<u32>,
    pub printed: bool,
    /// Of an option button: the box it is in (its place in the list and one more), or zero, and
    /// its place among those that are with it, from 1. They all have the same link.
    pub group: u32,
    pub order: u32,
    /// The name of its shape, and its part if it has one.
    pub id: String,
    pub part: Option<String>,
    /// What is seen of an object.
    pub picture: Option<std::sync::Arc<Vec<u8>>>,
    pub signature: Option<Box<SignatureLine>>,
    /// The control of an ODS as it was there, for what is not said here.
    pub odf: String,
}
fn kind(s: &str) -> Option<Kind> {
    Some(match s {
        "Checkbox" | "CheckBox" => Kind::Check,
        "Radio" => Kind::Radio,
        "Button" => Kind::Button,
        "Label" => Kind::Label,
        "GBox" => Kind::Group,
        "List" => Kind::List,
        "Drop" => Kind::Drop,
        "Spin" => Kind::Spin,
        "Scroll" => Kind::Scroll,
        "Edit" | "EditBox" => Kind::Edit,
        _ => return None,
    })
}
/// How the drawing calls each kind.
pub fn word(k: Kind) -> &'static str {
    match k {
        Kind::Check => "Checkbox",
        Kind::Radio => "Radio",
        Kind::Button => "Button",
        Kind::Label => "Label",
        Kind::Group => "GBox",
        Kind::List => "List",
        Kind::Drop => "Drop",
        Kind::Spin => "Spin",
        Kind::Scroll => "Scroll",
        Kind::Edit => "Edit",
        Kind::Object | Kind::Signature => "Pict",
    }
}

impl Default for Control {
    fn default() -> Control {
        Control { kind: Kind::Check, anchor: [0; 8], text: String::new(), state: State::Off, link: String::new(), source: String::new(), chosen: 0, value: [0; 3], step: [1, 10], multi: false, picked: vec![], printed: true, group: 0, order: 0, id: String::new(), part: None, picture: None, signature: None, odf: String::new() }
    }
}
impl Control {
    pub fn horizontal(&self) -> bool {
        let a = self.anchor;
        // A column is some 64 pixels wide, and a row some 20 high.
        let long = |k: usize, n: i64| (i64::from(a[k + 4]) - i64::from(a[k])) * n + i64::from(a[k + 5]) - i64::from(a[k + 1]);
        self.kind == Kind::Scroll && long(0, 64) > long(2, 20)
    }
    /// What it has chosen, as its drawing and its part say it: the names there, the value, and
    /// what it is when it is not said, if that can be left out.
    pub fn values(&self) -> Vec<(&'static str, &'static str, String, &'static str)> {
        match self.kind {
            Kind::List | Kind::Drop if self.multi => vec![("MultiSel", "multiSel", picks_text(&self.picked), "")],
            Kind::List | Kind::Drop => vec![("Sel", "sel", self.chosen.to_string(), "0")],
            Kind::Spin | Kind::Scroll => {
                let [val, min, max] = self.value.map(|n| n.to_string());
                let [inc, page] = self.step.map(|n| n.to_string());
                // Always said: there is who takes a step that is not there for 0.
                vec![("Val", "val", val, ""), ("Min", "min", min, ""), ("Max", "max", max, ""), ("Inc", "inc", inc, ""), ("Page", "page", page, "")]
            }
            _ => vec![],
        }
    }
}
/// The most that can be chosen in a list: those that Excel lets it have.
pub const MAX_PICKED: usize = 32_767;
/// The ones chosen in a list, as they are written: `1, 3, 4`.
pub fn picks(s: &str) -> Vec<u32> {
    let v: std::collections::BTreeSet<u32> = s.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).filter(|n| (1..=1 << 20).contains(n)).take(MAX_PICKED).collect();
    v.into_iter().collect()
}
pub fn picks_text(v: &[u32]) -> String {
    v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
}
/// The kind all the shapes of the controls are of.
pub const SHAPE_TYPE: &str = "<v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t201\" coordsize=\"21600,21600\" o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path shadowok=\"f\" o:extrusionok=\"f\" strokeok=\"f\" fillok=\"f\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" shapetype=\"t\"/></v:shapetype>";
/// The text of a control in its drawing.
pub fn text_box(text: &str) -> String {
    format!("<div style=\"text-align:left\"><font face=\"Tahoma\" size=\"160\" color=\"auto\">{}</font></div>", crate::tree::escape(text).replace('\n', "<br/>"))
}
/// The shape of a control for a VML drawing, `z` in the order they are painted.
pub fn shape(c: &Control, id: &str, z: usize) -> String {
    use std::fmt::Write;
    let anchor = c.anchor.map(|x| x.to_string()).join(", ");
    let odf = if c.odf.is_empty() { String::new() } else { format!(" xmlns:ro=\"urn:rustyoffice:odf\" ro:form=\"{}\"", crate::tree::escape(&c.odf)) };
    let mut o = format!(
        "<v:shape id=\"{id}\"{odf} type=\"#_x0000_t201\" style=\"position:absolute;z-index:{z}\" stroked=\"f\" o:insetmode=\"auto\"><v:textbox style=\"mso-direction-alt:auto\">{}</v:textbox><x:ClientData ObjectType=\"{}\"><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoFill>False</x:AutoFill>",
        text_box(&c.text),
        word(c.kind)
    );
    let mut put = |k: &str, t: &str| {
        if !t.is_empty() {
            let _ = write!(o, "<x:{k}>{}</x:{k}>", crate::tree::escape(t));
        }
    };
    if !c.printed {
        put("PrintObject", "False");
    }
    if c.state != State::Off {
        put("Checked", c.state.code());
    }
    put("FmlaLink", &c.link);
    put("FmlaRange", &c.source);
    for (k, _, n, _) in c.values() {
        put(k, &n);
    }
    match c.kind {
        Kind::Drop => {
            put("DropStyle", "Combo");
            put("DropLines", "8");
        }
        Kind::List => put("SelType", if c.multi { "Multi" } else { "Single" }),
        _ => {}
    }
    if c.horizontal() {
        o.push_str("<x:Horiz/>");
    }
    if c.kind == Kind::Radio && c.order == 1 {
        o.push_str("<x:FirstButton/>");
    }
    o + "</x:ClientData></v:shape>"
}
/// A VML drawing as XML: Excel leaves its line breaks without closing.
pub fn well_formed(b: Vec<u8>) -> Vec<u8> {
    match std::str::from_utf8(&b) {
        Ok(s) if s.contains("<br>") => s.replace("<br>", "<br/>").into_bytes(),
        _ => b,
    }
}
/// The text of a box. Its line breaks come as [`BREAK`].
fn words(n: &Node, o: &mut String) {
    if o.len() < MAX_TEXT {
        o.push_str(&n.text);
        n.children.iter().for_each(|c| words(c, o));
    }
}
const BREAK: char = '\u{2028}';

/// Whether a drawing has something that is not a note: most have only notes, and are not read
/// for this.
pub fn has_controls(b: &[u8]) -> bool {
    const KEY: &[u8] = b"ObjectType=";
    b.windows(KEY.len()).enumerate().filter(|x| x.1 == KEY).any(|(i, _)| b.get(i + KEY.len() + 1..).is_some_and(|t| !t.starts_with(b"Note")))
}

/// Reads the controls of the drawing `part` of a sheet. `own` are the relationships of the sheet
/// and `list` its `controls`, if it has them.
pub fn read(q: &mut Package, part: &str, own: &Relationships, list: Option<&Node>) -> Result<Vec<Control>, Error> {
    let b = q.part(part)?;
    if !has_controls(&b) {
        return Ok(vec![]);
    }
    let mut b = well_formed(b);
    if let Some(s) = std::str::from_utf8(&b).ok().filter(|s| s.contains("<br/>")) {
        b = s.replace("<br/>", &BREAK.to_string()).into_bytes();
    }
    let n = Node::read(&b)?;
    let mut v = vec![];
    let mut pictures = None;
    for e in n.all_items("shape") {
        let Some(d) = e.child("ClientData") else { continue };
        let line = e.child("signatureline").and_then(|s| SignatureLine::from_vml(|k| s.attr(k).map(String::from))).map(Box::new);
        let Some(kind) = d.attr("ObjectType").and_then(kind).or(line.as_ref().map(|_| Kind::Signature)) else { continue };
        if v.len() >= MAX || e.attr("style").is_some_and(|s| s.replace(' ', "").contains("visibility:hidden")) {
            continue;
        }
        let text = |k: &str| d.child(k).map(|x| x.text.trim()).filter(|t| t.len() <= MAX_FORMULA).unwrap_or_default().to_string();
        let number_or = |k: &str, n: i32| text(k).parse::<i32>().unwrap_or(n);
        let number = |k: &str| number_or(k, 0);
        let mut anchor = [0; 8];
        let a: Vec<u32> = text("Anchor").split(',').filter_map(|x| x.trim().parse::<i64>().ok()).map(|x| x.clamp(0, 1 << 20) as u32).collect();
        if a.len() != 8 {
            continue;
        }
        anchor.copy_from_slice(&a);
        let mut picture = None;
        if line.is_some() {
            let (rels, seen) = pictures.get_or_insert_with(|| (q.relationships(part), SharedParts::new(MAX_PICTURES)));
            picture = e.child("imagedata").and_then(|i| rels.get(i.attr("relid")?)).filter(|r| !r.external).and_then(|r| seen.get(q, &r.target));
        }
        let mut says = String::new();
        if let Some(t) = e.child("textbox") {
            words(t, &mut says);
        }
        // The lines of the file are not those of the text.
        let says = says.split(BREAK).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n").trim().chars().take(MAX_TEXT).collect();
        // Without its picture, what it says is seen.
        let says = match &line {
            Some(l) if picture.is_none() => format!("X {}\n{}", l.name, l.title),
            _ => says,
        };
        v.push(Control {
            kind,
            anchor,
            text: says,
            state: State::read(&text("Checked")),
            link: text("FmlaLink"),
            source: text("FmlaRange"),
            chosen: number("Sel").max(0) as u32,
            value: [number("Val"), number("Min"), number("Max")],
            step: [number_or("Inc", 1), number_or("Page", 10)],
            multi: matches!(&*text("SelType"), "Multi" | "Extend"),
            picked: d.child("MultiSel").map(|x| picks(&x.text)).unwrap_or_default(),
            printed: !text("PrintObject").eq_ignore_ascii_case("false"),
            group: 0,
            order: 0,
            id: e.attr("id").filter(|i| i.len() <= MAX_FORMULA).unwrap_or_default().to_string(),
            part: None,
            picture,
            signature: line,
            odf: e.plain_attr("ro:form").unwrap_or_default().to_string(),
        });
    }
    let mut parts: std::collections::HashMap<String, &str> = Default::default();
    if let Some(l) = list {
        l.walk(&mut |c| {
            if let (true, Some(s), Some(r)) = (c.is("control"), c.attr("shapeId"), c.rel("id").and_then(|i| own.get(i)).filter(|r| !r.external && r.kind == "ctrlProp")) {
                if parts.len() < MAX {
                    parts.insert(format!("_x0000_s{s}"), &r.target);
                }
            }
        });
    }
    for c in &mut v {
        let Some(p) = parts.get(&c.id).filter(|p| q.exists(p)) else { continue };
        let Ok(n) = q.xml(p) else { continue };
        let text = |k: &str| n.attr(k).filter(|t| t.len() <= MAX_FORMULA).unwrap_or_default().trim_start_matches('=').to_string();
        c.part = Some(p.to_string());
        c.state = State::read(&text("checked"));
        (c.link, c.source) = (text("fmlaLink"), text("fmlaRange"));
        c.chosen = n.num("sel").unwrap_or(0);
        c.value = ["val", "min", "max"].map(|k| n.num(k).unwrap_or(0));
        c.step = [n.num("inc").unwrap_or(1), n.num("page").unwrap_or(10)];
        c.multi = matches!(n.attr("selType"), Some("multi" | "extended"));
        c.picked = n.attr("multiSel").map(picks).unwrap_or_default();
    }
    group(&mut v);
    Ok(v)
}

/// Says which option buttons go together: the ones inside of the same box, or the loose ones.
pub fn group(v: &mut [Control]) {
    let at = |c: &Control| {
        let a = c.anchor.map(u64::from);
        // Enough to compare: a cell weighs more than any pixels in it.
        [(a[0] << 21) + a[1], (a[2] << 21) + a[3], (a[4] << 21) + a[5], (a[6] << 21) + a[7]]
    };
    let boxes: Vec<(u32, [u64; 4])> = v.iter().zip(1..).filter(|c| c.0.kind == Kind::Group).map(|(c, i)| (i, at(c))).collect();
    let mut groups: std::collections::HashMap<u32, (u32, String)> = Default::default();
    for c in v.iter_mut().filter(|c| c.kind == Kind::Radio) {
        let a = at(c);
        let area = |b: &[u64; 4]| b[2].abs_diff(b[0]) as u128 * b[3].abs_diff(b[1]) as u128;
        // The smallest one, if they are one in another.
        c.group = boxes.iter().filter(|(_, b)| a[0] >= b[0] && a[1] >= b[1] && a[0] < b[2] && a[1] < b[3]).min_by_key(|x| area(&x.1)).map_or(0, |x| x.0);
        let g = groups.entry(c.group).or_default();
        g.0 += 1;
        c.order = g.0;
        if g.1.is_empty() {
            g.1.clone_from(&c.link);
        }
    }
    for c in v.iter_mut().filter(|c| c.kind == Kind::Radio) {
        c.link = groups[&c.group].1.clone();
    }
}

#[test]
fn a_drawing_with_controls() {
    let shape = |id: u32, kind: &str, at: &str, more: &str, text: &str| format!("<v:shape id=\"_x0000_s{id}\" style='position:absolute'><v:textbox><div style='text-align:left'><font face=\"Tahoma\">{text}</font></div></v:textbox><x:ClientData ObjectType=\"{kind}\"><x:Anchor>{at}</x:Anchor>{more}</x:ClientData></v:shape>");
    let radio = |id: u32, col: u32| shape(id, "Radio", &format!("{col}, 1, 2, 1, {}, 1, 3, 1", col + 1), if id == 7 { "<x:FmlaLink>C9</x:FmlaLink>" } else { "" }, "o");
    let s = format!(
        "<xml xmlns:v=\"v\" xmlns:x=\"x\">{}{}{}{}{}{}{}</xml>",
        shape(1, "Checkbox", "\n 1, 15, 2, 10, 3, 15, 6, 4", "<x:FmlaLink>$B$2</x:FmlaLink><x:Checked>1</x:Checked><x:PrintObject>False</x:PrintObject>", "Una\n  casilla<br>más"),
        shape(2, "Note", "1, 15, 2, 10, 3, 15, 6, 4", "", "nota"),
        shape(3, "Drop", "1, 15, 2", "", ""),
        shape(4, "GBox", "5, 0, 0, 0, 9, 0, 9, 0", "", "caja"),
        radio(5, 6),
        radio(6, 1),
        radio(7, 7)
    );
    let mut q = Package::new(&[]);
    q.set("d.vml", s.into_bytes());
    let v = read(&mut q, "d.vml", &Default::default(), None).unwrap();
    assert_eq!(v.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Check, Kind::Group, Kind::Radio, Kind::Radio, Kind::Radio]);
    let c = &v[0];
    assert_eq!((c.text.as_str(), c.state, c.link.as_str(), c.printed, c.anchor), ("Una casilla\nmás", State::On, "$B$2", false, [1, 15, 2, 10, 3, 15, 6, 4]));
    // A line of megabytes would be measured at each paint.
    q.set("d.vml", format!("<xml xmlns:v=\"v\" xmlns:x=\"x\">{}</xml>", shape(1, "Button", "1, 15, 2, 10, 3, 15, 6, 4", "", &"o".repeat(3_000_000))).into_bytes());
    assert_eq!(read(&mut q, "d.vml", &Default::default(), None).unwrap()[0].text.len(), MAX_TEXT);
    assert_eq!(v[2..].iter().map(|c| (c.group, c.order, c.link.as_str())).collect::<Vec<_>>(), [(2, 1, "C9"), (0, 1, ""), (2, 2, "C9")]);
}
