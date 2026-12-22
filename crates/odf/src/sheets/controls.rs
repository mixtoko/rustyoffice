//! The form controls over the cells. In an ODS each sheet has its forms first, with what each
//! control is and does, and a `draw:control` where it is seen; in an XLSX it is all in the VML
//! drawing that the notes use too.
use super::{escaped, formulas};
use ooxml::form_controls::{group, word, Control, Kind, State, MAX};
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

/// Those of the forms of a sheet, by the name that their drawings use, before knowing where they are.
pub type Forms = HashMap<String, Control>;

fn yes(n: &Node, k: &str) -> bool {
    n.attr(k) == Some("true")
}
/// Reads the forms of a sheet.
pub fn read(forms: &Node) -> Forms {
    let mut v = Forms::new();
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
            "text" | "textarea" | "formatted-text" | "number" | "date" | "time" => Kind::Edit,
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
        let chosen = n.all_items("option").position(|o| yes(o, "current-selected")).map_or(0, |i| i as u32 + 1);
        let control = Control {
            kind,
            anchor: [0; 8],
            text: n.attr("label").unwrap_or_default().chars().take(2_000).collect(),
            state,
            link: address("linked-cell"),
            source: address("source-cell-range"),
            chosen,
            value: [number("value"), number("min-value"), number("max-value")],
            printed: true,
            group: 0,
            order: 0,
            id: String::new(),
            part: None,
        };
        v.insert(id.to_string(), control);
    });
    v
}

/// The shapes of a sheet for its VML drawing. `first` is the number of the first one.
pub fn vml(v: &[Control], first: usize) -> String {
    let mut o = String::new();
    for (i, c) in v.iter().enumerate() {
        let text = escaped(&c.text).replace('\n', "<br/>");
        let anchor = c.anchor.map(|x| x.to_string()).join(", ");
        let _ = write!(
            o,
            "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t201\" style=\"position:absolute;z-index:{}\" stroked=\"f\" o:insetmode=\"auto\"><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"><font face=\"Tahoma\" size=\"160\" color=\"auto\">{text}</font></div></v:textbox><x:ClientData ObjectType=\"{}\"><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:AutoFill>False</x:AutoFill>",
            first + i,
            i + 1,
            word(c.kind)
        );
        let mut put = |k: &str, t: &str| {
            if !t.is_empty() {
                let _ = write!(o, "<x:{k}>{}</x:{k}>", escaped(t));
            }
        };
        if c.state != State::Off {
            put("Checked", c.state.code());
        }
        put("FmlaLink", &c.link);
        put("FmlaRange", &c.source);
        match c.kind {
            Kind::List | Kind::Drop => {
                put("Sel", &c.chosen.to_string());
                if c.kind == Kind::Drop {
                    put("DropStyle", "Combo");
                    put("DropLines", "8");
                } else {
                    put("SelType", "Single");
                }
            }
            Kind::Spin | Kind::Scroll => {
                for (k, n) in ["Val", "Min", "Max"].iter().zip(c.value) {
                    put(k, &n.to_string());
                }
                put("Inc", "1");
                put("Page", "10");
            }
            _ => {}
        }
        o.push_str("</x:ClientData></v:shape>");
    }
    o
}

/// The forms of an ODS sheet with those controls, whose names begin with `name`.
pub fn forms(v: &mut [Control], sheet: &str, name: &str) -> String {
    group(v);
    let mut o = String::from("<office:forms form:automatic-focus=\"false\" form:apply-design-mode=\"false\"><form:form form:name=\"Form\" form:command-type=\"table\" form:control-implementation=\"ooo:com.sun.star.form.component.Form\">");
    let quoted = format!("'{}'", sheet.replace('\'', "''"));
    let address = |f: &str| {
        let f = if f.is_empty() || f.contains('!') { f.to_string() } else { format!("{quoted}!{f}") };
        formulas::address_to_odf(&f).map(|a| a.replace('$', ""))
    };
    for (i, c) in v.iter().enumerate() {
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
        };
        // The option buttons of a group are the ones with the same name.
        let own = if c.kind == Kind::Radio { format!("{name}_g{}", c.group) } else { format!("{name}_{}", i + 1) };
        let _ = write!(o, "<form:{tag} form:name=\"{own}\" form:control-implementation=\"ooo:com.sun.star.form.component.{what}\" xml:id=\"{name}_{0}\" form:id=\"{name}_{0}\"", i + 1);
        let mut put = |k: &str, t: &str| {
            let _ = write!(o, " form:{k}=\"{}\"", escaped(t));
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
                if let Some(a) = address(&c.source) {
                    put("source-cell-range", &a);
                }
            }
            Kind::Spin | Kind::Scroll => {
                for (k, n) in ["value", "min-value", "max-value"].iter().zip(c.value) {
                    put(k, &n.to_string());
                }
                let a = c.anchor;
                put("orientation", if c.kind == Kind::Spin || a[4].saturating_sub(a[0]) <= 1 { "vertical" } else { "horizontal" });
            }
            _ => {}
        }
        if let Some(a) = address(&c.link) {
            put("linked-cell", &a);
        }
        o.push_str("/>");
    }
    o + "</form:form></office:forms>"
}
