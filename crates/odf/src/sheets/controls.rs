//! The form controls over the cells. In an ODS each sheet has its forms first, with what each
//! control is and does, and a `draw:control` where it is seen; in an XLSX it is all in the VML
//! drawing that the notes use too.
use super::{escaped, formulas};
use ooxml::form_controls::{group, picks, picks_text, shape, Control, Kind, State, MAX, MAX_PICKED};
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

/// Those of the forms of a sheet, by the name that their drawings use, before knowing where they are.
pub type Forms = HashMap<String, Control>;

fn yes(n: &Node, k: &str) -> bool {
    n.attr(k) == Some("true")
}
/// The longest control that is kept as it was, and all those of a sheet.
pub(crate) const MAX_KEPT: usize = 1 << 16;
pub(crate) const MAX_ALL_KEPT: usize = 4 << 20;
/// What a control of a form has inside, and a form besides its controls. Not what it starts, nor its pictures.
const INSIDE: [&str; 17] = ["properties", "property", "list-property", "list-value", "option", "item", "column", "text", "textarea", "formatted-text", "checkbox", "listbox", "combobox", "number", "date", "time", "hidden"];

/// A control as it was, with only what is known of it; nothing if it is too long.
pub(crate) fn written(n: &Node, depth: usize, o: &mut String) {
    if o.len() > MAX_KEPT {
        return;
    }
    let _ = write!(o, "<form:{}", n.name);
    for (k, v) in n.attributes() {
        let known = k.split_once(':').is_some_and(|(p, k)| matches!(p, "form" | "office") && !matches!(k, "id" | "image-data" | "href") && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
        if known || matches!(k, "ro:chosen") {
            let _ = write!(o, " {k}=\"{}\"", escaped(v));
        }
    }
    o.push('>');
    n.children.iter().filter(|c| depth < 6 && INSIDE.contains(&&*c.name)).for_each(|c| written(c, depth + 1, o));
    let _ = write!(o, "{}</form:{}>", escaped(&n.text), n.name);
}
/// Reads the forms of a sheet.
pub fn read(forms: &Node) -> Forms {
    let mut v = Forms::new();
    let mut left = MAX_ALL_KEPT;
    forms.walk(&mut |n| {
        let kind = match &*n.name {
            "checkbox" => Kind::Check,
            "radio" => Kind::Radio,
            "button" => Kind::Button,
            "fixed-text" => Kind::Label,
            "frame" => Kind::Group,
            "listbox" if yes(n, "dropdown") => Kind::Drop,
            "listbox" => Kind::List,
            "combobox" => Kind::Drop,
            "image" => Kind::Button,
            "text" | "textarea" | "formatted-text" | "number" | "date" | "time" | "password" | "file" | "generic-control" | "grid" => Kind::Edit,
            "value-range" if n.attr("control-implementation").is_some_and(|c| c.ends_with("SpinButton")) => Kind::Spin,
            "value-range" => Kind::Scroll,
            _ => return,
        };
        let Some(id) = n.attr("id").filter(|_| v.len() < MAX) else { return };
        let address = |k: &str| n.attr(k).filter(|a| a.len() < 1000).and_then(|a| formulas::address_to_excel(a).ok()).unwrap_or_default();
        let number = |k: &str| n.attr(k).and_then(|x| x.trim().parse().ok()).unwrap_or(0);
        let state = match n.attr("current-state").or(n.attr("state")) {
            Some("checked") => State::On,
            Some("unknown") => State::Mixed,
            _ if yes(n, "current-selected") => State::On,
            _ => State::Off,
        };
        let chosen = n.all_items("option").position(|o| yes(o, "current-selected")).map(|i| i as u32 + 1).or_else(|| n.num("chosen")).unwrap_or(0);
        let control = Control {
            kind,
            anchor: [0; 8],
            // What is typed in one for a password is not to be seen.
            text: n.attr(if kind == Kind::Edit { "current-value" } else { "label" }).filter(|_| !n.is("password")).unwrap_or_default().chars().take(2_000).collect(),
            state,
            link: address("linked-cell"),
            source: address("source-cell-range"),
            chosen,
            value: [number(if n.attr("current-value").is_some() { "current-value" } else { "value" }), number("min-value"), number("max-value")],
            step: [("step-size", 1), ("page-step-size", 10)].map(|(k, usual)| if n.attr(k).is_some() { number(k) } else { usual }),
            multi: yes(n, "multiple"),
            picked: n.attr("chosen").filter(|_| yes(n, "multiple")).map(picks).unwrap_or_else(|| n.all_items("option").zip(1..).filter(|o| yes(o.0, "current-selected")).map(|o| o.1).take(MAX_PICKED).collect()),
            printed: true,
            group: 0,
            order: 0,
            id: String::new(),
            part: None,
            picture: None,
            signature: None,
            odf: String::new(),
        };
        let mut odf = String::new();
        written(n, 0, &mut odf);
        let control = Control { odf: if odf.len() <= MAX_KEPT.min(left) { odf } else { String::new() }, ..control };
        left -= control.odf.len();
        v.insert(id.to_string(), control);
    });
    v
}

/// The shapes of a sheet for its VML drawing. `first` is the number of the first one.
pub fn vml(v: &[Control], first: usize) -> String {
    v.iter().enumerate().map(|(i, c)| shape(c, &format!("_x0000_s{}", first + i), i + 1)).collect()
}

/// What is said of the lists that have their own lines, when they go to a file of Office.
pub const OWN_LINES: &str = "Una lista de formulario con líneas propias queda vacía en Excel: allí solo salen de celdas.";
/// Whether a workbook has a list with lines that are not of its cells.
pub fn own_lines(b: &[u8]) -> bool {
    let Ok(mut q) = ooxml::Package::from_bytes(b.to_vec()) else { return false };
    let parts: Vec<String> = q.names().filter(|n| n.starts_with("xl/") && n.ends_with(".vml")).map(String::from).collect();
    parts.iter().any(|n| {
        let Ok(b) = q.part(n) else { return false };
        // Its elements are in an attribute, escaped.
        memchr::memmem::find_iter(&b, b"ro:form=\"").any(|i| {
            let kept = &b[i + 9..];
            let kept = &kept[..memchr::memchr(b'"', kept).unwrap_or(kept.len())];
            let has = |t: &[u8]| memchr::memmem::find(kept, t).is_some();
            has(b"form:listbox") && has(b"form:option") && !has(b"form:source-cell-range")
        })
    })
}

type Says = Vec<(String, String)>;
/// The element of a control, its implementation and its attributes.
fn says(c: &Control, address: &dyn Fn(&str) -> Option<String>) -> Option<(&'static str, &'static str, Says)> {
    let (tag, what) = match c.kind {
        Kind::Check => ("checkbox", "CheckBox"),
        Kind::Radio => ("radio", "RadioButton"),
        Kind::Button => ("button", "CommandButton"),
        Kind::Label => ("fixed-text", "FixedText"),
        Kind::Group => ("frame", "GroupBox"),
        Kind::List | Kind::Drop => ("listbox", "ListBox"),
        Kind::Spin => ("value-range", "SpinButton"),
        Kind::Scroll => ("value-range", "ScrollBar"),
        Kind::Edit => ("text", "TextField"),
        Kind::Object | Kind::Signature => return None,
    };
    let mut o: Says = vec![];
    // LibreOffice does not keep the one chosen in a list without a cell: only this program.
    let mut chosen = String::new();
    let mut put = |k: &str, t: &str| {
        o.push((format!("form:{k}"), t.to_string()));
    };
    if !matches!(c.kind, Kind::List | Kind::Drop | Kind::Spin | Kind::Scroll | Kind::Edit) {
        put("label", &c.text);
    }
    match c.kind {
        Kind::Check => {
            if c.state != State::Off {
                put("current-state", if c.state == State::On { "checked" } else { "unknown" });
            }
        }
        Kind::Radio => {
            put("value", &c.order.to_string());
            if c.state == State::On {
                put("current-selected", "true");
            }
        }
        Kind::Button => put("button-type", "push"),
        Kind::List | Kind::Drop => {
            if c.kind == Kind::Drop {
                put("dropdown", "true");
            }
            // The standard says `indices`; LibreOffice only knows this.
            put("list-linkage-type", "selection-indexes");
            put("bound-column", "1");
            if c.multi {
                put("multiple", "true");
            }
            if c.multi && !c.picked.is_empty() {
                chosen = picks_text(&c.picked);
            } else if !c.multi && c.chosen > 0 {
                chosen = c.chosen.to_string();
            }
            if let Some(a) = address(&c.source) {
                put("source-cell-range", &a);
            }
        }
        Kind::Spin | Kind::Scroll => {
            for (k, n) in ["value", "min-value", "max-value"].iter().zip(c.value) {
                put(k, &n.to_string());
            }
            put("current-value", &c.value[0].to_string());
            put("step-size", &c.step[0].to_string());
            put("page-step-size", &c.step[1].to_string());
            put("orientation", if c.horizontal() { "horizontal" } else { "vertical" });
        }
        Kind::Edit if !c.text.is_empty() => put("current-value", &c.text),
        _ => {}
    }
    if let Some(a) = address(&c.link) {
        put("linked-cell", &a);
    }
    if !chosen.is_empty() {
        o.push(("ro:chosen".into(), chosen));
    }
    Some((tag, what, o))
}
/// The control that it was in its ODS with what has changed since then, which is what it says now
/// (`now`) and did not say. `None` if it was not there, or is another thing by now.
fn as_it_was(c: &Control, id: &str, now: &Says, address: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let n = Some(&c.odf).filter(|s| !s.is_empty() && s.len() <= MAX_KEPT)?;
    let n = Node::read(format!("<r>{n}</r>").as_bytes()).ok()?;
    let mut n = n.children.into_iter().next()?;
    n.set_attr("form:id", id);
    let was = read(&n).remove(id).filter(|w| w.kind == c.kind)?;
    let was = says(&Control { anchor: c.anchor, group: c.group, order: c.order, ..was }, address)?.2;
    let said = |v: &Says, k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    // What is chosen in a list of its own is said by each of its lines.
    if said(&was, "ro:chosen") != said(now, "ro:chosen") {
        let list = picks(&said(now, "ro:chosen").unwrap_or_default());
        for (o, k) in n.children.iter_mut().filter(|o| o.is("option")).zip(1..) {
            o.set_attr("form:current-selected", if list.contains(&k) { "true" } else { "false" });
        }
    }
    let mut keys: Vec<&String> = was.iter().chain(now).map(|x| &x.0).collect();
    keys.sort();
    keys.dedup();
    let mut gone = vec![];
    for k in keys {
        match said(now, k) {
            x if x == said(&was, k) => {}
            Some(x) => n.set_attr(k, &x),
            None => gone.push(k.clone()),
        }
    }
    let mut o = String::new();
    let n = Node::from_parts(n.name.as_bytes(), n.attributes().filter(|a| !gone.iter().any(|g| g == a.0)).map(|(k, v)| (k.into(), v.into())).collect(), std::mem::take(&mut n.children), std::mem::take(&mut n.text), 0);
    written(&n, 0, &mut o);
    let end = 6 + n.name.len();
    o.insert_str(end, &format!(" xml:id=\"{id}\" form:id=\"{id}\""));
    Some(o)
}

/// The forms of an ODS sheet with those controls, whose names begin with `name`. LibreOffice
/// only makes them if the `ooo` of their implementation is a namespace of the file.
pub fn forms(v: &mut [Control], sheet: &str, name: &str) -> String {
    group(v);
    let mut o = String::from("<office:forms form:automatic-focus=\"false\" form:apply-design-mode=\"false\"><form:form form:name=\"Form\" form:command-type=\"table\" form:control-implementation=\"ooo:com.sun.star.form.component.Form\">");
    let quoted = format!("'{}'", sheet.replace('\'', "''"));
    let address = |f: &str| {
        let f = if f.is_empty() || f.contains('!') { f.to_string() } else { format!("{quoted}!{f}") };
        let a = formulas::address_to_odf(&f)?.replace('$', "");
        // The other corner of a range says its sheet too.
        Some(match a.split_once(":.") {
            Some((first, last)) => format!("{first}:{}.{last}", first.rsplit_once('.')?.0),
            None => a,
        })
    };
    for (i, c) in v.iter().enumerate() {
        let id = format!("{name}_{}", i + 1);
        // The option buttons of a group are the ones with the same name.
        let own = if c.kind == Kind::Radio { format!("{name}_g{}", c.group) } else { id.clone() };
        let Some((tag, what, says)) = says(c, &address) else { continue };
        if let Some(x) = as_it_was(c, &id, &says, &address) {
            o.push_str(&x);
            continue;
        }
        let _ = write!(o, "<form:{tag} form:name=\"{own}\" form:control-implementation=\"ooo:com.sun.star.form.component.{what}\" xml:id=\"{id}\" form:id=\"{id}\"");
        for (k, t) in says {
            let _ = write!(o, " {k}=\"{}\"", escaped(&t));
        }
        o.push_str("/>");
    }
    o + "</form:form></office:forms>"
}

#[cfg(test)]
#[path = "controls_sample_tests.rs"]
mod sample;
#[cfg(test)]
mod tests {
    use super::super::tests::workbook;
    use super::super::{from_xlsx, to_xlsx};
    use super::*;

    #[test]
    fn there_and_back() {
        let b = sample::controls_sample();
        let o = from_xlsx(&b).unwrap();
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        let x = to_xlsx(&o.bytes).unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        let (one, two) = (workbook(&b), workbook(&x.bytes));
        let (one, two) = (&one.sheets[0].controls, &two.sheets[0].controls);
        assert_eq!((one.len(), two.len()), (11, 11));
        for (a, b) in one.iter().zip(two.iter()) {
            let plain = |f: &str| f.replace(['$', '\''], "").trim_start_matches("Hoja1!").replace(":Hoja1!", ":");
            assert_eq!((a.kind, &a.text, a.state, a.chosen, &a.picked, a.value, a.group, a.order), (b.kind, &b.text, b.state, b.chosen, &b.picked, b.value, b.group, b.order));
            assert_eq!((plain(&a.link), plain(&a.source)), (plain(&b.link), plain(&b.source)));
            assert!(a.anchor.iter().zip(b.anchor).all(|(a, b)| a.abs_diff(b) <= 1), "{:?} {:?}", a.anchor, b.anchor);
        }
    }
    #[test]
    fn several_of_a_list() {
        let c = Control { kind: Kind::List, multi: true, picked: vec![2, 5], source: "$A$1:$A$9".into(), ..Default::default() };
        let xml = forms(&mut [c], "Hoja1", "c").replacen("<office:forms", "<office:forms xmlns:office=\"o\" xmlns:form=\"f\" xmlns:ro=\"r\" xmlns:xml2=\"x\"", 1);
        let v = read(&Node::read(xml.as_bytes()).unwrap());
        assert!(v["c_1"].multi && v["c_1"].picked == [2, 5]);
        // As others say it, line by line.
        let xml = "<f><form:listbox xmlns:form=\"f\" form:id=\"a\" form:multiple=\"true\"><form:option/><form:option form:current-selected=\"true\"/><form:option form:current-selected=\"true\"/></form:listbox></f>";
        assert_eq!(read(&Node::read(xml.as_bytes()).unwrap())["a"].picked, [2, 3]);
    }
    #[test]
    fn hostile() {
        let b = sample::controls_sample();
        let o = from_xlsx(&b).unwrap().bytes;
        let mut q = ooxml::Package::from_bytes(o).unwrap();
        let s = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let one = s.find("<form:checkbox").map(|i| &s[i..i + s[i..].find("/>").unwrap() + 2]).unwrap().to_string();
        let deep = "<form:form>".repeat(5_000) + &"</form:form>".repeat(5_000);
        for (a, b) in [(one.as_str(), one.repeat(10_000)), (one.as_str(), deep), ("form:linked-cell=\"Hoja1.F1\"", format!("form:linked-cell=\"{}\"", "A".repeat(100_000))), ("form:linked-cell=\"Hoja1.F1\"", "form:linked-cell=\"$'\"".into()), ("form:max-value=\"9\"", "form:max-value=\"1e99\"".into()), ("svg:width=\"", "svg:width=\"-1e300".into()), ("draw:control=\"control1_1\"", "draw:control=\"no\"".into())] {
            assert!(s.contains(a), "{a}");
            q.set("content.xml", s.replace(a, &b).into_bytes());
            if let Ok(x) = to_xlsx(&q.write().unwrap()) {
                assert!(workbook(&x.bytes).sheets[0].controls.len() <= MAX);
            }
        }
    }
}
