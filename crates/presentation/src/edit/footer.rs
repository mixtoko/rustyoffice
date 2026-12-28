//! Header and footer: date, footer text and slide number on the slides, as PowerPoint writes
//! them (placeholders `dt`, `ftr` and `sldNum` that take their place from the layout).
use super::*;

/// Date on the slides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FooterDate {
    /// Today's date, or the time, updated whenever the presentation is shown: 1 to 13, as
    /// `datetime1` to `datetime13`.
    Auto(u8),
    /// A fixed text.
    Fixed(String),
}
/// What the footer of a slide shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footer {
    pub date: Option<FooterDate>,
    pub number: bool,
    /// With its fields as `&[title]`, `&[file]` and `&[author]`.
    pub text: Option<String>,
}

const FOOTER_TYPES: [&str; 3] = ["dt", "ftr", "sldNum"];
/// What goes after `hf`, in a layout and in a master.
const AFTER_HF: [&str; 9] = ["cSld", "clrMap", "clrMapOvr", "sldLayoutIdLst", "transition", "timing", "hf", "txStyles", "extLst"];

/// Placeholder type of a shape of the tree, if it is one.
fn ph_type(f: &Elem) -> Option<String> {
    f.elems().find(|h| h.local().starts_with("nv"))?.child("nvPr")?.child("ph").map(|p| p.attr("type").unwrap_or_else(|| "obj".into()))
}

impl Editor {
    /// The footer of slide `i` as it is now.
    pub fn footer(&mut self, i: usize) -> Footer {
        self.xml(i).map_or_else(|_| Footer::default(), |x| read(&x.0.root))
    }
    /// Whether there is nothing but title slides.
    fn only_title_slides(&mut self) -> bool {
        (0..self.num()).all(|i| self.is_title_slide(i))
    }
    /// The layouts that are not of a title slide and have places for a footer.
    fn footed_layouts(&mut self) -> Vec<usize> {
        self.ensure_masters();
        let title: Vec<String> = self.layouts.iter().filter(|d| d.bookmarks.iter().any(|m| m.0 == "ctrTitle")).map(|d| d.part.clone()).collect();
        let infos = self.state.infos.clone();
        let all = infos.iter().enumerate().filter(|(_, x)| x.class == MasterKind::Layout && !title.contains(&x.part)).map(|(k, x)| (k, x.master));
        let mut v: Vec<usize> = vec![];
        for (k, master) in all {
            let has = [Some(k), self.was_odf().then_some(master)].into_iter().flatten().find(|k| !self.foots_in(*k).is_empty());
            v.extend(has.filter(|k| !v.contains(k)));
        }
        v
    }
    /// Whether it was an ODP: its places for the footer are in the masters, as its layouts are made
    /// up and have none.
    fn was_odf(&self) -> bool {
        self.pres.root.child("extLst").is_some_and(|l| l.elems().any(|e| e.attr("uri").as_deref() == Some("urn:rustyoffice:was-odf")))
    }
    /// The footer asked for the slides to come when there were only title slides, which do not
    /// show it: the layouts keep it, as in PowerPoint, or the masters if it was an ODP.
    pub fn footer_to_come(&mut self) -> Footer {
        if !self.only_title_slides() {
            return Footer::default();
        }
        // An ODP has a master for the title slide too, which may say nothing.
        for k in self.footed_layouts() {
            if let Some(f) = self.xml(MASTER + k).ok().and_then(|x| asked_for(&x.0.root)) {
                return f;
            }
        }
        Footer::default()
    }
    fn keep_footer_to_come(&mut self, p: &Footer) -> R<()> {
        if *p == self.footer_to_come() {
            return Ok(());
        }
        let shown = crate::TOKENS.map(|(_, kind)| if p.text.is_some() { self.name_shown(0, kind) } else { String::new() });
        let layouts = self.footed_layouts();
        self.make(None, |e| {
            for k in layouts {
                let x = e.touch(MASTER + k)?;
                let pp = x.0.root.prefix().to_string();
                let pa = prefix(&mut x.0.root, A, "a");
                // A place with nothing to say keeps a space, for its letters.
                let date = p.date.as_ref().map_or_else(|| run(&pa, " "), |d| date_xml(&pa, d));
                let text = p.text.as_deref().filter(|s| !s.is_empty()).map_or_else(|| run(&pa, " "), |s| text_xml(&pa, s, &shown));
                for (kind, body) in [("dt", date), ("ftr", text)] {
                    let new = x.0.from_text(&format!("<{pp}:sp><{pp}:txBody><{pa}:bodyPr/><{pa}:p>{body}</{pa}:p></{pp}:txBody></{pp}:sp>"));
                    let was = tree_mut(&mut x.0.root).and_then(|t| t.elems_mut().find(|f| ph_type(f).as_deref() == Some(kind)));
                    if let Some(was) = was {
                        say(was, new);
                    }
                }
                x.0.root.remove("hf");
                if *p != Footer::default() {
                    let mut hf = x.0.new(&format!("{pp}:hf"));
                    for (k, on) in [("sldNum", p.number), ("hdr", false), ("ftr", p.text.is_some()), ("dt", p.date.is_some())] {
                        if !on {
                            hf.set_attr(k, "0");
                        }
                    }
                    ooxml::tree::insert(&mut x.0.root, hf, &AFTER_HF);
                }
            }
            Ok(())
        })
    }
    /// The footer a slide put after another one should have: that of the slide before or, if that
    /// is the title slide, of the one that comes next or the one asked for those to come.
    pub(super) fn footer_around(&mut self, before: Option<usize>) -> Footer {
        let at = before.map_or(0, |b| b);
        for i in [Some(at), before.map(|b| b + 1)].into_iter().flatten().filter(|i| *i < self.num()).collect::<Vec<_>>() {
            let f = self.footer(i);
            if f != Footer::default() {
                return f;
            }
            if !self.is_title_slide(i) {
                return Footer::default();
            }
        }
        self.footer_to_come()
    }
    /// Puts it on the new slide `i`, as far as its layout has places for it.
    pub(super) fn follow_footer(&mut self, i: usize, mut f: Footer) -> R<()> {
        if f == Footer::default() || self.is_title_slide(i) {
            return Ok(());
        }
        let mut has = self.footer_idx(i);
        if has.is_empty() && self.was_odf() {
            let master = self.info_of(i).and_then(|k| self.state.infos.get(k)).map(|m| m.master);
            has = master.map_or(vec![], |k| self.foots_in(k));
        }
        let place = |k: &str| has.iter().any(|x| x.0 == k);
        f.number &= place("sldNum");
        f.date = f.date.filter(|_| place("dt"));
        f.text = f.text.filter(|_| place("ftr"));
        if f == Footer::default() { Ok(()) } else { self.set_footer(&[i], &f, true) }
    }
    /// Whether slide `i` is a title slide (its layout is, or it has a centred title).
    pub fn is_title_slide(&mut self, i: usize) -> bool {
        let has = self.xml(i).is_ok_and(|x| tree_of(&x.0.root).is_some_and(|t| t.elems().any(|f| ph_type(f).as_deref() == Some("ctrTitle"))));
        has || self.layout_of(i).and_then(|k| self.layouts.get(k)).is_some_and(|d| d.bookmarks.iter().any(|m| m.0 == "ctrTitle"))
    }
    /// Puts the footer on the slides listed (all in one undo step). With `skip_title_slide`, title
    /// slides get none.
    pub fn set_footer(&mut self, slides: &[usize], p: &Footer, skip_title_slide: bool) -> R<()> {
        if self.state.generation > 0 {
            self.synchronize();
        }
        let n = self.num();
        let slides: Vec<usize> = slides.iter().copied().filter(|i| *i < n).collect();
        let to_come = slides.len() == n && self.only_title_slides();
        self.group(|e| {
            if to_come {
                e.keep_footer_to_come(if skip_title_slide { p } else { &Footer { date: None, number: false, text: None } })?;
            }
            for i in slides {
                let shown = crate::TOKENS.map(|(_, kind)| if p.text.is_some() { e.name_shown(i, kind) } else { String::new() });
                let footer = if skip_title_slide && e.is_title_slide(i) { Footer::default() } else { p.clone() };
                let idx = e.footer_idx(i);
                let own = e.own_places(i, &idx);
                e.make(None, |e| {
                    let x = e.touch(i)?;
                    let pp = x.0.root.prefix().to_string();
                    let pa = prefix(&mut x.0.root, A, "a");
                    let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
                    // Those that stay are the same ones, with their look, their place and their effects.
                    let wanted = [("dt", footer.date.is_some()), ("ftr", footer.text.as_deref().is_some_and(|s| !s.is_empty())), ("sldNum", footer.number)];
                    let mut there: Vec<(String, u32)> = vec![];
                    let mut gone = vec![];
                    for f in t.elems() {
                        let Some(k) = ph_type(f).filter(|k| FOOTER_TYPES.contains(&k.as_str())) else { continue };
                        // One without a place was never seen.
                        let lost = own.iter().any(|o| o.0 == k) && f.child("spPr").is_none_or(|s| s.child("xfrm").is_none());
                        if !lost && wanted.iter().any(|w| w.0 == k && w.1) && !there.iter().any(|x| x.0 == k) {
                            there.push((k, f.id));
                        } else {
                            gone.push(f.id);
                        }
                    }
                    let names = crate::animation::ids_of(t, &gone);
                    t.children.retain(|h| !matches!(h, Child::E(f) if gone.contains(&f.id)));
                    crate::animation::prune(&mut x.0.root, &names);
                    let mut n = next_cnv(&x.0.root);
                    let mut new_items = vec![];
                    let ph = |kind: &str, name: &str, n: u32, body: String| {
                        let idx = idx.iter().find(|x| x.0 == kind).and_then(|x| x.1.clone()).map_or(String::new(), |k| format!(" idx=\"{k}\""));
                        let size = if kind == "ftr" { "quarter" } else { "half" };
                        let (place, body_pr, style) = match own.iter().find(|o| o.0 == kind) {
                            Some((_, [x, y, w, h], align)) => (
                                format!("<{pp}:spPr><{pa}:xfrm><{pa}:off x=\"{x}\" y=\"{y}\"/><{pa}:ext cx=\"{w}\" cy=\"{h}\"/></{pa}:xfrm><{pa}:prstGeom prst=\"rect\"><{pa}:avLst/></{pa}:prstGeom></{pp}:spPr>"),
                                format!("<{pa}:bodyPr anchor=\"ctr\"/>"),
                                format!("<{pa}:lstStyle><{pa}:lvl1pPr algn=\"{align}\"><{pa}:defRPr sz=\"1200\"/></{pa}:lvl1pPr></{pa}:lstStyle>"),
                            ),
                            None => (format!("<{pp}:spPr/>"), format!("<{pa}:bodyPr/>"), format!("<{pa}:lstStyle/>")),
                        };
                        format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph type=\"{kind}\" sz=\"{size}\"{idx}/></{pp}:nvPr></{pp}:nvSpPr>{place}<{pp}:txBody>{body_pr}{style}<{pa}:p>{body}</{pa}:p></{pp}:txBody></{pp}:sp>")
                    };
                    if let Some(f) = &footer.date {
                        new_items.push(ph("dt", ooxml::word("Fecha"), n, date_xml(&pa, f)));
                        n += 1;
                    }
                    if let Some(s) = footer.text.as_deref().filter(|s| !s.is_empty()) {
                        new_items.push(ph("ftr", ooxml::word("Pie de página"), n, text_xml(&pa, s, &shown)));
                        n += 1;
                    }
                    if footer.number {
                        let lang = crate::text_language();
                        new_items.push(ph("sldNum", ooxml::word("Número de diapositiva"), n, format!("<{pa}:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><{pa}:rPr lang=\"{lang}\"/><{pa}:t>‹#›</{pa}:t></{pa}:fld>")));
                    }
                    for s in new_items {
                        let f = x.0.from_text(&s);
                        let was = ph_type(&f).and_then(|k| there.iter().find(|x| x.0 == k)).and_then(|w| x.0.root.find_mut(w.1));
                        if let Some(was) = was {
                            say(was, f);
                            continue;
                        }
                        let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
                        let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
                        t.children.insert(k, Child::E(f));
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
    /// `idx` of the date, footer and number placeholders of the slide's layout.
    fn footer_idx(&mut self, i: usize) -> Vec<(String, Option<String>)> {
        self.ensure_masters();
        self.info_of(i).map_or(vec![], |k| self.foots_in(k))
    }
    /// Place in the list of masters of the layout of a slide.
    fn info_of(&mut self, i: usize) -> Option<usize> {
        let k = self.layout_of(i)?;
        let part = &self.layouts.get(k)?.part;
        self.state.infos.iter().position(|p| p.part == *part)
    }
    fn foots_in(&mut self, k: usize) -> Vec<(String, Option<String>)> {
        let Ok(x) = self.xml(MASTER + k) else { return vec![] };
        let mut v = vec![];
        for f in tree_of(&x.0.root).into_iter().flat_map(|t| t.elems()) {
            let Some(p) = f.elems().find(|h| h.local().starts_with("nv")).and_then(|n| n.child("nvPr")?.child("ph")) else { continue };
            let t = p.attr("type").unwrap_or_default();
            if FOOTER_TYPES.contains(&t.as_str()) {
                v.push((t, p.attr("idx")));
            }
        }
        v
    }
    /// The place, in EMU, and the alignment of those that neither the layout nor its master has, as in a
    /// drawing: at the foot of the page, where nobody would see them otherwise.
    fn own_places(&mut self, i: usize, layout: &[(String, Option<String>)]) -> Vec<(&'static str, [i64; 4], &'static str)> {
        let master = self.info_of(i).and_then(|k| self.state.infos.get(k)).map(|m| m.master);
        let master = master.map_or(vec![], |k| self.foots_in(k));
        let (w, h) = self.size_of(i);
        let at = |x: f32, wide: f32| {
            let tall = 28.75_f32.min(h / 8.);
            [w * x, h - tall * 1.75, w * wide, tall].map(|v| (v * 12_700.) as i64)
        };
        let all = [("dt", at(0.07, 0.22), "l"), ("ftr", at(0.33, 0.34), "ctr"), ("sldNum", at(0.71, 0.22), "r")];
        all.into_iter().filter(|a| !layout.iter().chain(&master).any(|x| x.0 == a.0)).collect()
    }
}

/// The footer a layout or a master has for the slides to come.
fn asked_for(root: &Elem) -> Option<Footer> {
    let hf = root.child("hf")?;
    let on = |k: &str| !matches!(hf.attr(k).as_deref(), Some("0" | "false"));
    let f = read(root);
    Some(Footer { date: f.date.filter(|d| on("dt") && !matches!(d, FooterDate::Fixed(s) if s.trim().is_empty())), number: f.number && on("sldNum"), text: f.text.filter(|s| on("ftr") && !s.trim().is_empty()) })
}
/// The footer that a slide or a layout has.
fn read(root: &Elem) -> Footer {
    let mut p = Footer::default();
    for f in tree_of(root).into_iter().flat_map(|t| t.elems()) {
        match ph_type(f).as_deref() {
            Some("sldNum") => p.number = true,
            Some("ftr") => p.text = Some(with_tokens(f)),
            Some("dt") => {
                let mut auto = None;
                f.walk(&mut |e| {
                    if let Some(k) = e.attr("type").filter(|_| e.is("fld")).and_then(|t| Some(t.strip_prefix("datetime")?.parse().ok().filter(|k| (1..=13).contains(k)).unwrap_or(1))) {
                        auto = Some(k);
                    }
                });
                p.date = Some(auto.map_or_else(|| FooterDate::Fixed(text_of(f)), FooterDate::Auto));
            }
            _ => {}
        }
    }
    p
}
fn run(pa: &str, s: &str) -> String {
    format!("<{pa}:r><{pa}:rPr lang=\"{}\"/><{pa}:t>{}</{pa}:t></{pa}:r>", crate::text_language(), ooxml::tree::escape(s))
}
fn field(pa: &str, id: &str, kind: &str, shown: &str) -> String {
    format!("<{pa}:fld id=\"{id}\" type=\"{kind}\"><{pa}:rPr lang=\"{}\"/><{pa}:t>{}</{pa}:t></{pa}:fld>", crate::text_language(), ooxml::tree::escape(shown))
}
fn date_xml(pa: &str, d: &FooterDate) -> String {
    match d {
        FooterDate::Auto(k) => field(pa, "{B6F15528-21DE-4FAA-801E-634DDDAF4B2C}", &format!("datetime{}", k.clamp(&1, &13)), &date_shown(*k)),
        FooterDate::Fixed(s) => run(pa, s),
    }
}
/// The text of a footer, its fields with what they show.
fn text_xml(pa: &str, s: &str, shown: &[String; 3]) -> String {
    pieces(s).iter().map(|x| match x {
        Ok(t) => run(pa, t),
        Err(k) => field(pa, IDS[*k], crate::TOKENS[*k].1, &shown[*k]),
    }).collect()
}

/// Gives a footer the text of another one, with the letters and the alignment it had.
fn say(was: &mut Elem, mut new: Elem) {
    let first = |e: &Elem, k: &str| {
        let mut o = None;
        e.walk(&mut |e| if o.is_none() && e.is(k) { o = Some(e.clone()) });
        o
    };
    let (Some(mut tx), Some(old)) = (new.child_mut("txBody").map(|t| std::mem::replace(t, Elem::new(0, ""))), was.child_mut("txBody")) else { return };
    let same = |e: &Elem| (with_tokens(e), first(e, "fld").and_then(|f| f.attr("type")));
    if same(&tx) == same(old) {
        return;
    }
    let (letters, line) = (first(old, "rPr"), first(old, "pPr"));
    for p in tx.elems_mut().filter(|e| e.is("p")) {
        if let Some(l) = &letters {
            p.walk_mut(&mut |e| if e.is("rPr") { *e = l.clone() });
        }
        if let Some(l) = &line {
            p.children.insert(0, Child::E(l.clone()));
        }
    }
    old.children.retain(|h| !matches!(h, Child::E(e) if e.is("p")));
    old.children.extend(tx.children.into_iter().filter(|h| matches!(h, Child::E(e) if e.is("p"))));
}

/// Identifiers of the fields of `TOKENS`.
const IDS: [&str; 3] = ["{3B360DDE-403A-4F61-87CB-A24DFB672976}", "{6F7A00F0-ECDB-4B11-B633-F725D1D13621}", "{25C4D441-E854-42F5-BAD9-8E8D633D9C50}"];

/// A footer's text in stretches of plain text and fields (their place in `TOKENS`).
fn pieces(s: &str) -> Vec<Result<&str, usize>> {
    let mut v = vec![];
    let (mut from, mut at) = (0, 0);
    while let Some(k) = s[at..].find("&[").map(|k| at + k) {
        at = k + 2;
        let Some(f) = crate::TOKENS.iter().position(|t| s[at..].strip_prefix(t.0).is_some_and(|r| r.starts_with(']'))) else { continue };
        if from < k {
            v.push(Ok(&s[from..k]));
        }
        at += crate::TOKENS[f].0.len() + 1;
        from = at;
        v.push(Err(f));
    }
    if from < s.len() {
        v.push(Ok(&s[from..]));
    }
    v
}

/// The text of a footer, with its fields as tokens.
fn with_tokens(f: &Elem) -> String {
    let mut s = String::new();
    f.walk(&mut |e| {
        if e.is("r") {
            s += &e.child("t").map(|t| t.text()).unwrap_or_default();
        } else if e.is("fld") {
            let kind = e.attr("type").unwrap_or_default();
            match crate::TOKENS.iter().find(|t| t.1 == kind) {
                Some(t) => s += &format!("&[{}]", t.0),
                None => s += &e.child("t").map(|t| t.text()).unwrap_or_default(),
            }
        }
    });
    s
}

fn text_of(f: &Elem) -> String {
    let mut s = String::new();
    f.walk(&mut |e| {
        if e.is("t") {
            s.push_str(&e.text());
        }
    });
    s
}

/// Today in numbers, as an automatic date shows it.
pub fn today_date() -> String {
    crate::dates::shown("datetime1", None).unwrap_or_default()
}
/// The same in one of the thirteen formats.
pub fn date_shown(format: u8) -> String {
    crate::dates::shown(&format!("datetime{format}"), None).unwrap_or_default()
}
/// Year, month and day of a day count from 1970-01-01.
pub(crate) fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;
