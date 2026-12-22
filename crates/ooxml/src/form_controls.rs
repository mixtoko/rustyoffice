//! The form controls of a sheet (check boxes, buttons, lists…). Their box and what they say are in
//! the VML drawing the sheet shares with its notes; from Excel 2010 on, what they do is also in a
//! part of each one (`ctrlProp`), which is the one that counts.
use crate::xml::Node;
use crate::{Error, Package, Relationships};

/// Controls of a sheet that are read, and letters of each one.
pub const MAX: usize = 2_000;
const MAX_TEXT: usize = 2_000;
/// Letters of a formula or a name that say something.
const MAX_FORMULA: usize = 1_000;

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
    pub printed: bool,
    /// Of an option button: the box it is in (its place in the list and one more), or zero, and
    /// its place among those that are with it, from 1. They all have the same link.
    pub group: u32,
    pub order: u32,
    /// The name of its shape, and its part if it has one.
    pub id: String,
    pub part: Option<String>,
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
    }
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
fn any(b: &[u8]) -> bool {
    const KEY: &[u8] = b"ObjectType=";
    b.windows(KEY.len()).enumerate().filter(|x| x.1 == KEY).any(|(i, _)| b.get(i + KEY.len() + 1..).is_some_and(|t| !t.starts_with(b"Note")))
}

/// Reads the controls of the drawing `part` of a sheet. `own` are the relationships of the sheet
/// and `list` its `controls`, if it has them.
pub fn read(q: &mut Package, part: &str, own: &Relationships, list: Option<&Node>) -> Result<Vec<Control>, Error> {
    let b = q.part(part)?;
    if !any(&b) {
        return Ok(vec![]);
    }
    let mut b = well_formed(b);
    if let Some(s) = std::str::from_utf8(&b).ok().filter(|s| s.contains("<br/>")) {
        b = s.replace("<br/>", &BREAK.to_string()).into_bytes();
    }
    let n = Node::read(&b)?;
    let mut v = vec![];
    for e in n.all_items("shape") {
        let Some(d) = e.child("ClientData") else { continue };
        let Some(kind) = d.attr("ObjectType").and_then(kind) else { continue };
        if v.len() >= MAX || e.attr("style").is_some_and(|s| s.replace(' ', "").contains("visibility:hidden")) {
            continue;
        }
        let text = |k: &str| d.child(k).map(|x| x.text.trim()).filter(|t| t.len() <= MAX_FORMULA).unwrap_or_default().to_string();
        let number = |k: &str| text(k).parse::<i32>().unwrap_or(0);
        let mut anchor = [0; 8];
        let a: Vec<u32> = text("Anchor").split(',').filter_map(|x| x.trim().parse::<i64>().ok()).map(|x| x.clamp(0, 1 << 20) as u32).collect();
        if a.len() != 8 {
            continue;
        }
        anchor.copy_from_slice(&a);
        let mut says = String::new();
        if let Some(t) = e.child("textbox") {
            words(t, &mut says);
        }
        // The lines of the file are not those of the text.
        let says = says.split(BREAK).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n").trim().chars().take(MAX_TEXT).collect();
        v.push(Control {
            kind,
            anchor,
            text: says,
            state: State::read(&text("Checked")),
            link: text("FmlaLink"),
            source: text("FmlaRange"),
            chosen: number("Sel").max(0) as u32,
            value: [number("Val"), number("Min"), number("Max")],
            printed: !text("PrintObject").eq_ignore_ascii_case("false"),
            group: 0,
            order: 0,
            id: e.attr("id").filter(|i| i.len() <= MAX_FORMULA).unwrap_or_default().to_string(),
            part: None,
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
