//! Document styles for the panel: list them, apply them, create them, change them and delete them.
//! The changes go to the `styles.xml` tree loaded as another part, so they are undone the same way.
use super::*;
use crate::styles::Styles;
use ooxml::xml::Node;

/// Internal Word names with the one they are shown as, in Spanish: the app translates it.
const NAMES: &[(&str, &str)] = &[
    ("normal", "Normal"),
    ("title", "Título"),
    ("subtitle", "Subtítulo"),
    ("quote", "Cita"),
    ("intense quote", "Cita destacada"),
    ("list paragraph", "Párrafo de lista"),
    ("no spacing", "Sin espaciado"),
    ("caption", "Leyenda"),
    ("body text", "Cuerpo del texto"),
    ("header", "Encabezado"),
    ("footer", "Pie de página"),
    ("footnote text", "Texto de nota al pie"),
    ("endnote text", "Texto de nota final"),
    ("comment text", "Texto de comentario"),
    ("annotation text", "Texto de comentario"),
    ("annotation reference", "Referencia de comentario"),
    ("toc heading", "Título de índice"),
    ("emphasis", "Énfasis"),
    ("strong", "Texto en negrita"),
    ("subtle emphasis", "Énfasis sutil"),
    ("intense emphasis", "Énfasis intenso"),
    ("subtle reference", "Referencia sutil"),
    ("intense reference", "Referencia intensa"),
    ("book title", "Título del libro"),
    ("hyperlink", "Hipervínculo"),
    ("default paragraph font", "Fuente de párrafo predeterminada"),
    ("footnote reference", "Referencia de nota al pie"),
    ("endnote reference", "Referencia de nota final"),
    ("followedhyperlink", "Hipervínculo visitado"),
    ("page number", "Número de página"),
    ("table of figures", "Índice de ilustraciones"),
    ("list", "Lista"),
    ("list bullet", "Lista con viñetas"),
    ("list number", "Lista numerada"),
    ("plain text", "Texto sin formato"),
    ("balloon text", "Texto de globo"),
    ("normal (web)", "Normal (web)"),
    ("html preformatted", "HTML con formato previo"),
    ("index heading", "Encabezado del índice alfabético"),
    ("envelope address", "Dirección del sobre"),
    ("envelope return", "Remitente del sobre"),
    // Those that are made here of a Markdown or a web page.
    ("source code", "Código fuente"),
    ("source markup", "Texto sin interpretar"),
    ("horizontal rule", "Línea horizontal"),
    ("table caption", "Leyenda de tabla"),
    ("table caption below", "Leyenda debajo de la tabla"),
];
/// Those of LibreOffice that Word does not have: a style of the user can be called the same.
const LIBREOFFICE_NAMES: &[(&str, &str)] = &[
    ("heading", "Título (base)"),
    ("index", "Índice"),
    ("table", "Tabla"),
    ("figure", "Figura"),
    ("illustration", "Ilustración"),
    ("comment", "Comentario"),
    ("table contents", "Contenido de la tabla"),
    ("table heading", "Título de la tabla"),
    ("frame contents", "Contenido del marco"),
    ("footnote anchor", "Llamada de nota al pie"),
    ("endnote anchor", "Llamada de nota final"),
    ("footnote characters", "Caracteres de nota al pie"),
    ("endnote characters", "Caracteres de nota final"),
    ("preformatted text", "Texto preformateado"),
    ("horizontal line", "Línea horizontal"),
];
/// Order of the children of `w:style`.
pub(super) const STYLE_ORDER: &[&str] = &[
    "name", "aliases", "basedOn", "next", "link", "autoRedefine", "hidden", "uiPriority", "semiHidden", "unhideWhenUsed", "qFormat", "locked", "personal", "personalCompose",
    "personalReply", "rsid", "pPr", "rPr", "tblPr", "trPr", "tcPr", "tblStylePr",
];

/// The names that `display_name` gives, for the app to check that it has them in every language.
pub fn shown_names() -> impl Iterator<Item = &'static str> {
    NAMES.iter().chain(LIBREOFFICE_NAMES).map(|x| x.1).chain(super::STYLES.iter().map(|x| x.1))
}

/// A paragraph style of the document, or one of the usual ones, whose identifier starts with `+`
/// until it is used.
#[derive(Clone, Debug)]
pub struct StyleName {
    pub id: String,
    pub name: String,
    /// Made by the user: its name is shown as it is.
    pub own: bool,
    /// Offered to choose; the others only have a name to show.
    pub listed: bool,
}

/// Display name of a style from the one Word stores. `own`: made by the user.
pub fn display_name(n: &str, own: bool) -> String {
    let l = n.to_lowercase();
    if let Some(k) = l.strip_prefix("heading ") {
        return format!("Título {k}");
    }
    if let Some(k) = l.strip_prefix("toc ") {
        return format!("Índice {k}");
    }
    if let Some(k) = l.strip_prefix("index ").filter(|k| k.bytes().all(|b| b.is_ascii_digit())) {
        return format!("Índice alfabético {k}");
    }
    NAMES.iter().chain(LIBREOFFICE_NAMES.iter().filter(|_| !own)).find(|x| x.0 == l).map_or_else(|| n.to_string(), |x| x.1.to_string())
}

/// Name of a paragraph style as `Editor::style_names` gives it, and whether it is the document's own.
pub(crate) fn shown_style(styles: Option<&Node>, id: &str) -> (String, bool) {
    let s = styles.and_then(|n| n.all_items("style").find(|s| s.attr("type") == Some("paragraph") && s.attr("styleId") == Some(id)));
    let Some((s, name)) = s.and_then(|s| Some((s, s.child("name")?.attr("val")?))) else { return (if id.is_empty() { "Normal" } else { id }.into(), false) };
    match super::STYLES.iter().find(|x| name.eq_ignore_ascii_case(x.0)) {
        Some(x) => (x.1.into(), false),
        None => (display_name(name, is_own(s)), is_own(s)),
    }
}

/// The first `n` styles that `Editor::style_names` lists, which are always of the usual ones, and their letters.
pub(crate) fn first_styles(styles: Option<&Node>, e: &mut Styles, n: usize) -> Vec<(&'static str, PropC)> {
    let mut ids: Vec<(&str, &str)> = vec![];
    for s in styles.into_iter().flat_map(|x| x.all_items("style")).filter(|s| s.attr("type") == Some("paragraph")) {
        ids.extend(s.child("name").and_then(|x| x.attr("val")).zip(s.attr("styleId")));
    }
    let default = e.default_para.clone().unwrap_or_default();
    let one = |s: &(&'static str, &'static str, &'static str, &'static str)| {
        let letters = match ids.iter().find(|x| x.0.eq_ignore_ascii_case(s.0)) {
            Some(x) => e.paragraph(Some(x.1), &[]).1,
            None if s.2.is_empty() => return None,
            None => usual(e, &default, s.2, s.3)?.1,
        };
        Some((s.1, letters))
    };
    super::STYLES.iter().filter_map(one).take(n).collect()
}
pub(super) fn is_own(s: &Node) -> bool {
    matches!(s.attr("customStyle"), Some("1" | "true"))
}

/// What is seen and changed of a style. These are the values already resolved with their inheritance.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleProps {
    pub name: String,
    pub font: String,
    pub size: f32,
    pub color: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    pub left: f32,
    pub right: f32,
    /// First line indent; negative if it is hanging.
    pub first_line: f32,
    pub before: f32,
    pub after: f32,
    pub line_spacing: LineRule,
    /// Identifier of the base style, or empty.
    pub based: String,
    /// Identifier of the style of the next paragraph, or empty if it is the same.
    pub next: String,
}
impl Default for StyleProps {
    fn default() -> Self {
        let (p, c) = (PropP::default(), PropC::default());
        StyleProps::from_props(String::new(), &p, &c, String::new(), String::new())
    }
}
impl StyleProps {
    fn from_props(name: String, p: &PropP, c: &PropC, based: String, next: String) -> Self {
        StyleProps {
            name,
            font: c.font.to_string(),
            size: c.size,
            color: c.color,
            bold: c.bold,
            italic: c.italic,
            align: p.align,
            left: p.left,
            right: p.right,
            first_line: p.first_line,
            before: p.before,
            after: p.after,
            line_spacing: p.line_spacing,
            based,
            next,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct StyleInfo {
    /// `styleId`, or `+name` if it is one of the usual ones the document does not have yet.
    pub id: String,
    pub character: bool,
    /// Paragraphs (or texts) that use it.
    pub uses: usize,
    /// Created by the user: it can be deleted.
    pub own: bool,
    pub default: bool,
    pub data: StyleProps,
    /// All of its format, with what it inherits.
    pub para: PropP,
    pub letters: PropC,
}

/// How one of the usual styles that the document does not have yet would be in it.
fn usual(e: &mut Styles, default: &str, pp: &str, rp: &str) -> Option<(PropP, PropC)> {
    let rp = theme_edit::of_the_theme(pp, rp, &e.theme);
    let sample = format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:styleId=\"x\"><w:basedOn w:val=\"{}\"/><w:pPr>{pp}</w:pPr><w:rPr>{rp}</w:rPr></w:style>", ooxml::tree::escape(default));
    let x = Node::read(sample.as_bytes()).ok()?;
    let (mut p, mut c) = e.paragraph(Some(default), &[]);
    if let Some(q) = x.child("pPr") {
        e.apply_para(&mut p, q);
    }
    if let Some(q) = x.child("rPr") {
        e.apply_char(&mut c, q);
    }
    Some((p, c))
}

impl Editor {
    /// The paragraph style with that identifier or with that name, as the file has it, for `ParaFormat::Style`:
    /// one of the document, or one of the usual ones (`Heading 1`) that it does not have yet.
    pub fn style_called(&mut self, name: &str) -> Option<String> {
        let name = name.trim();
        let n = self.styles_node().unwrap_or_default();
        let all: Vec<(&str, &str)> = n.all_items("style").filter(|s| s.attr("type") == Some("paragraph")).filter_map(|s| Some((s.attr("styleId")?, s.child("name").and_then(|x| x.attr("val")).unwrap_or_default()))).collect();
        let known = all.iter().find(|s| s.0 == name).or_else(|| all.iter().find(|s| s.1.eq_ignore_ascii_case(name)));
        known.map(|s| s.0.to_string()).or_else(|| super::STYLES.iter().find(|s| s.0.eq_ignore_ascii_case(name) && !s.2.is_empty()).map(|s| format!("+{}", s.0)))
    }
    /// `styles.xml` as it is now, also if it has already been changed here.
    pub(super) fn styles_node(&mut self) -> Option<Node> {
        let p = self.part_of("styles")?;
        if let Some(x) = self.others.iter().find(|x| x.name == p) {
            return Some(x.tree.root.to_node());
        }
        let n = self.q.xml(&p).ok();
        self.q.refresh();
        n
    }
    /// Position in `others` of the styles tree, creating the part if it does not exist.
    pub(super) fn styles_part(&mut self) -> R<usize> {
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"{W}\"/>");
        let p = match self.part_of("styles") {
            Some(p) => p,
            None => self.read_part("styles", "styles", &is_blank)?.0,
        };
        let i = self.load_part(&p).ok_or("no se pueden leer los estilos")?;
        if self.others[i].tree.root.prefix().is_empty() || !self.others[i].tree.root.is("styles") {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok(i)
    }
    /// XML with the `w` prefix written as in the styles part.
    pub(super) fn styles_xml(&mut self, i: usize, s: &str) -> Elem {
        let pre = self.others[i].tree.root.prefix().to_string();
        let s = if pre == "w" { s.to_string() } else { s.replace("<w:", &format!("<{pre}:")).replace("</w:", &format!("</{pre}:")).replace(" w:", &format!(" {pre}:")) };
        self.tree.from_text(&s)
    }
    /// Inserts a new style in `styles.xml`. It has to be within a step.
    pub(super) fn insert_style(&mut self, xml: &str) -> R<()> {
        let i = self.styles_part()?;
        let x = self.styles_xml(i, xml);
        let r = &self.others[i].tree.root;
        // After the existing ones, before anything that is not a style.
        let k = r.children.iter().rposition(|h| matches!(h, Child::E(e) if matches!(e.local(), "style" | "latentStyles" | "docDefaults"))).map_or(r.children.len(), |k| k + 1);
        let id = r.id;
        self.subst(id, k, 0, vec![Child::E(x)]);
        self.new_styles = true;
        Ok(())
    }
    /// The element of a style and its place among the children of the root.
    pub(super) fn style_elem(&mut self, id: &str) -> R<(usize, u32, usize, Elem)> {
        let i = self.styles_part()?;
        let r = &self.others[i].tree.root;
        let k = r.children.iter().position(|h| matches!(h, Child::E(e) if e.is("style") && e.attr("styleId").as_deref() == Some(id))).ok_or("no existe ese estilo")?;
        let Child::E(e) = &r.children[k] else { return Err("no existe ese estilo".into()) };
        Ok((i, r.id, k, e.clone()))
    }
    pub(super) fn in_use(&self, i: usize, id: &str) -> bool {
        self.others[i].tree.root.elems().any(|s| s.attr("styleId").is_some_and(|x| x.eq_ignore_ascii_case(id)))
    }
    /// Free identifier from a name.
    pub(super) fn free_id(&self, i: usize, name: &str) -> String {
        let base: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).take(30).collect();
        let mut id = if base.is_empty() { "Estilo".to_string() } else { base };
        let mut n = 1;
        let root = id.clone();
        while self.in_use(i, &id) {
            n += 1;
            id = format!("{root}{n}");
        }
        id
    }

    /// Paragraph and character styles with their properties and how many times they are used.
    pub fn list_styles(&mut self) -> Vec<StyleInfo> {
        // Without a part of its own the usual ones are there all the same.
        let n = self.styles_node().unwrap_or_default();
        let rels = self.q.relationships(&self.part);
        let theme = self.q.theme(&rels);
        self.q.refresh();
        let mut e = Styles::read(Some(&n), theme);
        // Uses: paragraphs by their already resolved style, texts by `rStyle`.
        let mut uses: HashMap<String, usize> = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| *uses.entry(p.prop.style.clone()).or_default() += 1);
        let mut car: HashMap<String, usize> = HashMap::new();
        let mut tally = |x: &Elem| {
            x.walk(&mut |y| {
                if y.is("rStyle") {
                    if let Some(v) = y.attr("val") {
                        *car.entry(v).or_default() += 1;
                    }
                }
            })
        };
        tally(&self.tree.root);
        self.others.iter().filter(|p| !p.tree.root.is("styles")).for_each(|p| tally(&p.tree.root));
        let default = e.default_para.clone().unwrap_or_default();
        let mut v = vec![];
        let val = |s: &Node, k: &str| s.child(k).and_then(|x| x.attr("val")).map(String::from);
        for s in n.all_items("style") {
            let character = match s.attr("type") {
                Some("paragraph") => false,
                Some("character") => true,
                _ => continue,
            };
            let Some(id) = s.attr("styleId").map(String::from) else { continue };
            let u = if character { car.get(&id).copied().unwrap_or(0) } else { uses.get(&id).copied().unwrap_or(0) };
            let hidden = s.child("semiHidden").is_some_and(|x| x.attr("val") != Some("0")) || s.child("hidden").is_some_and(|x| x.attr("val") != Some("0"));
            // The default paragraph font is not a style to choose.
            if character && matches!(s.attr("default"), Some("1" | "true")) || hidden && u == 0 && id != default {
                continue;
            }
            let own = is_own(s);
            let name = display_name(&val(s, "name").unwrap_or_else(|| id.clone()), own);
            let (p, c) = if character {
                let (p, mut c) = e.base();
                e.character(&mut c, &id);
                (p, c)
            } else {
                e.paragraph(Some(&id), &[])
            };
            let next = val(s, "next").filter(|x| *x != id).unwrap_or_default();
            let data = StyleProps::from_props(name, &p, &c, val(s, "basedOn").unwrap_or_default(), next);
            v.push(StyleInfo { own, default: id == default, id, character, uses: u, data, para: p, letters: c });
        }
        // The usual ones, even if the document does not have them.
        for (k, to_view, pp, rp) in super::STYLES {
            if pp.is_empty() || n.all_items("style").any(|s| s.attr("type") == Some("paragraph") && s.child("name").and_then(|m| m.attr("val")).is_some_and(|m| m.eq_ignore_ascii_case(k))) {
                continue;
            }
            let Some((p, c)) = usual(&mut e, &default, pp, rp) else { continue };
            v.push(StyleInfo { id: format!("+{k}"), character: false, uses: 0, own: false, default: false, data: StyleProps::from_props(to_view.to_string(), &p, &c, default.clone(), String::new()), para: p, letters: c });
        }
        v
    }

    /// The letters of some paragraph styles, by their `id` in `StyleName`.
    pub fn style_letters(&mut self, ids: &[String]) -> Vec<Option<PropC>> {
        // Without a part of its own the usual ones are there all the same.
        let n = self.styles_node().unwrap_or_default();
        let rels = self.q.relationships(&self.part);
        let theme = self.q.theme(&rels);
        self.q.refresh();
        let mut e = Styles::read(Some(&n), theme);
        let default = e.default_para.clone().unwrap_or_default();
        let one = |id: &String| match id.strip_prefix('+') {
            Some(k) => super::STYLES.iter().find(|s| s.0 == k).and_then(|s| usual(&mut e, &default, s.2, s.3)).map(|x| x.1),
            None => Some(e.paragraph(Some(id), &[]).1),
        };
        ids.iter().map(one).collect()
    }

    /// Sets a character style on the selection, or removes it with `None`.
    pub fn char_style(&mut self, sel: Selection, id: Option<&str>) -> R<Selection> {
        if sel.0 == sel.1 {
            return Err("Elige primero el texto".into());
        }
        let id = id.map(String::from);
        self.step(sel, false, |e| {
            e.in_runs(sel, &mut |e, r| {
                r.remove("rStyle");
                if let Some(v) = &id {
                    let k = e.e("rStyle", &[("val", v)]);
                    insert(r, k, R_ORDER);
                }
            })?;
            Ok(sel)
        })
    }
    /// Applies something to the properties of each run of the selection, splitting them at its edges.
    pub(super) fn in_runs(&mut self, s: Selection, f: &mut dyn FnMut(&mut Editor, &mut Elem)) -> R<()> {
        for (p, parts) in self.pieces(s) {
            let mut fu = self.fonts(p);
            let (pp, i, mut e) = self.place(p)?;
            let n = len(&fu);
            for (d, h, _) in &parts {
                isolate(&mut self.tree, &mut e, &mut fu, *d);
                isolate(&mut self.tree, &mut e, &mut fu, n.min(*h));
            }
            let there = if self.doc.track_changes { self.not_own(&e) } else { HashSet::new() };
            let mut finished = HashSet::new();
            for (begin, x) in runs(&fu) {
                if x.id == 0 || x.deleted && self.doc.track_changes || !parts.iter().any(|(d, h, _)| begin >= *d && begin + x.len <= *h) {
                    continue;
                }
                let Some(c) = path(&e, x.id) else { continue };
                let Some(r) = e.at_path_mut(&c[..c.len() - 1]).filter(|r| finished.insert(r.id)) else { continue };
                let id = r.id;
                self.rpr(r, &[]);
                if let Some(k) = r.child_mut("rPr") {
                    let old = k.clone();
                    f(self, k);
                    if there.contains(&id) {
                        self.note_format(k, old);
                    }
                }
            }
            self.set_paragraph(pp, i, e);
        }
        Ok(())
    }

    /// Creates a style with the look of the selection and applies it. Returns its identifier.
    pub fn new_style(&mut self, sel: Selection, name: &str, character: bool) -> R<(Selection, String)> {
        let name: String = name.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string();
        if name.is_empty() {
            return Err("El estilo necesita un nombre".into());
        }
        let i = self.styles_part()?;
        let repeated = self.others[i].tree.root.elems().any(|s| s.is("style") && s.child("name").and_then(|n| n.attr("val")).is_some_and(|n| n.eq_ignore_ascii_case(&name) || display_name(&n, false).eq_ignore_ascii_case(&name)));
        if repeated {
            return Err("Ya hay un estilo con ese nombre".into());
        }
        let id = self.free_id(i, &name);
        let (a, _) = self.normalized(sel);
        let (_, _, para) = self.place(a.p)?;
        // Format of the first selected letter, or of the paragraph mark if there is no text.
        let f = self.fonts(a.p);
        let rpr = format_at(&para, &f, a.i + 1).map(|mut r| {
            for k in ["rStyle", "lang", "noProof", "rPrChange", "ins", "del", "webHidden", "vanish", "specVanish"] {
                r.remove(k);
            }
            r
        });
        let strip_r: Vec<String> = rpr.iter().flat_map(|r| r.elems().map(|x| x.local().to_string())).collect();
        let inside = |e: Option<&Elem>| e.map(interior_w).unwrap_or_default();
        let r_xml = inside(rpr.as_ref());
        let xml_escape = ooxml::tree::escape(&name);
        let xml = if character {
            format!("<w:style xmlns:w=\"{W}\" w:type=\"character\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{xml_escape}\"/><w:qFormat/><w:rPr>{r_xml}</w:rPr></w:style>")
        } else {
            let base = self.paragraph(a.p).map(|p| p.prop.style.clone()).unwrap_or_default();
            let ppr = para.child("pPr").cloned().map(|mut q| {
                for k in ["pStyle", "numPr", "sectPr", "rPr", "pPrChange", "framePr", "cnfStyle", "divId"] {
                    q.remove(k);
                }
                q
            });
            let p_xml = inside(ppr.as_ref());
            let base = if base.is_empty() { String::new() } else { format!("<w:basedOn w:val=\"{}\"/>", ooxml::tree::escape(&base)) };
            format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{xml_escape}\"/>{base}<w:next w:val=\"{id}\"/><w:qFormat/><w:pPr>{p_xml}</w:pPr><w:rPr>{r_xml}</w:rPr></w:style>")
        };
        let d = self.step(sel, false, |e| {
            e.insert_style(&xml)?;
            if character {
                let id2 = id.clone();
                e.in_runs(sel, &mut |e, r| {
                    r.children.retain(|h| !matches!(h, Child::E(x) if strip_r.iter().any(|q| q == x.local())));
                    r.remove("rStyle");
                    let k = e.e("rStyle", &[("val", &id2)]);
                    insert(r, k, R_ORDER);
                })?;
            } else {
                // The paragraph now uses the style: the direct formatting is already in it.
                for p in e.spans(e.normalized(sel)) {
                    let (pp, k, mut x) = e.place(p)?;
                    if x.child("pPr").is_none() {
                        let q = e.e("pPr", &[]);
                        x.children.insert(0, Child::E(q));
                    }
                    let style = e.e("pStyle", &[("val", &id)]);
                    if let Some(q) = x.child_mut("pPr") {
                        for n in ["pStyle", "spacing", "ind", "jc", "keepNext", "keepLines", "pBdr", "shd", "tabs", "contextualSpacing", "outlineLvl"] {
                            q.remove(n);
                        }
                        insert(q, style, PPR_ORDER);
                    }
                    for r in x.elems_mut().filter(|r| r.is("r")) {
                        if let Some(k) = r.child_mut("rPr") {
                            k.children.retain(|h| !matches!(h, Child::E(y) if strip_r.iter().any(|q| q == y.local())));
                        }
                    }
                    e.set_paragraph(pp, k, x);
                }
            }
            Ok(sel)
        })?;
        Ok((d, id))
    }

    /// Changes a style: only what differs from what it already had is written.
    pub fn modify_style(&mut self, sel: Selection, id: &str, new: &StyleProps) -> R<Selection> {
        let before = self.list_styles().into_iter().find(|x| x.id == id).ok_or("no existe ese estilo")?;
        let a = &before.data;
        let mut c = vec![];
        if new.font != a.font && !new.font.trim().is_empty() {
            c.push(CharFormat::Font(new.font.trim().to_string()));
        }
        if (new.size - a.size).abs() > 0.01 {
            c.push(CharFormat::Size(new.size));
        }
        if new.color != a.color {
            c.push(CharFormat::Color(new.color));
        }
        if new.bold != a.bold {
            c.push(CharFormat::Bold(new.bold));
        }
        if new.italic != a.italic {
            c.push(CharFormat::Italic(new.italic));
        }
        let to = PropP {
            align: new.align,
            left: new.left,
            right: new.right,
            first_line: new.first_line,
            before: new.before.max(0.),
            after: new.after.max(0.),
            line_spacing: new.line_spacing,
            ..before.para.clone()
        };
        self.change_style(sel, id, [&new.name, &new.based, &new.next], &ParaChange::between(&before.para, &to), &c)
    }
    /// Gives a style another name, base and next style (empty for itself), and changes its format.
    pub fn change_style(&mut self, sel: Selection, id: &str, [name, based, next]: [&str; 3], p: &ParaChange, c: &[CharFormat]) -> R<Selection> {
        let id = if id.starts_with('+') { self.style_id(id)? } else { id.to_string() };
        let before = self.list_styles().into_iter().find(|x| x.id == id).ok_or("no existe ese estilo")?;
        if based == id || !based.is_empty() && self.style_chain(based).iter().any(|x| *x == id) {
            return Err("Un estilo no puede basarse en sí mismo".into());
        }
        let (a, character) = (&before.data, before.character);
        self.step(sel, false, |e| {
            let (_, root, k, mut s) = e.style_elem(&id)?;
            // What is written takes the prefix of this part.
            let main = std::mem::replace(&mut e.pre, s.prefix().to_string());
            let child = |e: &mut Editor, s: &mut Elem, n: &str, v: &str| {
                s.remove(n);
                let x = e.e(n, &[("val", v)]);
                insert(s, x, STYLE_ORDER);
            };
            let name = name.trim();
            if name != a.name && !name.is_empty() {
                child(e, &mut s, "name", name);
            }
            if based != a.based {
                if based.is_empty() {
                    s.remove("basedOn");
                } else {
                    child(e, &mut s, "basedOn", based);
                }
            }
            if next != a.next && !character {
                child(e, &mut s, "next", if next.is_empty() { &id } else { next });
            }
            let mut part = |e: &mut Editor, n: &str, change: &mut dyn FnMut(&mut Editor, &mut Elem)| {
                let mut x = s.child(n).cloned().unwrap_or_else(|| e.e(n, &[]));
                change(e, &mut x);
                s.remove(n);
                if x.elems().next().is_some() {
                    insert(&mut s, x, STYLE_ORDER);
                }
            };
            if !c.is_empty() {
                part(e, "rPr", &mut |e, r| e.character(r, c));
            }
            if !character && !p.is_empty() {
                part(e, "pPr", &mut |e, q| e.change_ppr(q, p, &before.para));
            }
            e.pre = main;
            e.subst(root, k, 1, vec![Child::E(s)]);
            Ok(sel)
        })
    }
    /// The style and its ancestors upwards.
    fn style_chain(&mut self, id: &str) -> Vec<String> {
        let Some(n) = self.styles_node() else { return vec![] };
        let mut v: Vec<String> = vec![];
        let mut a = Some(id.to_string());
        while let Some(x) = a.take() {
            if v.contains(&x) || v.len() > 64 {
                break;
            }
            a = n.all_items("style").find(|s| s.attr("styleId") == Some(x.as_str())).and_then(|s| s.child("basedOn")?.attr("val").map(String::from));
            v.push(x);
        }
        v
    }

    /// Deletes a style created by the user. Whatever used it moves to its base style.
    pub fn delete_style(&mut self, sel: Selection, id: &str) -> R<Selection> {
        let (_, _, _, s) = self.style_elem(id)?;
        if !matches!(s.attr("customStyle").as_deref(), Some("1" | "true")) {
            return Err("Solo se borran los estilos creados a mano".into());
        }
        let base = s.child("basedOn").and_then(|b| b.attr("val"));
        let character = s.attr("type").as_deref() == Some("character");
        let id = id.to_string();
        self.step(sel, false, |e| {
            // References in the body and in the other parts.
            let mut changes: Vec<(u32, usize, Elem)> = vec![];
            let scan = |root: &Elem, changes: &mut Vec<(u32, usize, Elem)>| {
                fn query(x: &Elem, id: &str, character: bool, parent: u32, k: usize, v: &mut Vec<(u32, usize, Elem)>) {
                    let uses = |y: &Elem| y.is(if character { "rStyle" } else { "pStyle" }) && y.attr("val").as_deref() == Some(id);
                    // The whole paragraph is replaced, which is what gets read again.
                    if x.is("p") {
                        let mut any = false;
                        x.walk(&mut |y| any |= uses(y));
                        if any {
                            v.push((parent, k, x.clone()));
                        }
                        return;
                    }
                    for (j, h) in x.children.iter().enumerate() {
                        if let Child::E(y) = h {
                            query(y, id, character, x.id, j, v);
                        }
                    }
                }
                query(root, &id, character, 0, 0, changes);
            };
            scan(&e.tree.root, &mut changes);
            for p in &e.others {
                if !p.tree.root.is("styles") {
                    scan(&p.tree.root, &mut changes);
                }
            }
            for (parent, k, mut x) in changes {
                let pre = x.prefix().to_string();
                x.walk_mut(&mut |y| {
                    let es = y.is(if character { "rStyle" } else { "pStyle" });
                    let removes = |h: &Child| matches!(h, Child::E(z) if z.is(if character { "rStyle" } else { "pStyle" }) && z.attr("val").as_deref() == Some(id.as_str()));
                    if !es && y.children.iter().any(removes) {
                        match &base {
                            Some(b) if !character => {
                                for h in y.children.iter_mut() {
                                    if let Child::E(z) = h {
                                        if z.is("pStyle") {
                                            z.set_attr(&format!("{pre}:val"), b);
                                        }
                                    }
                                }
                            }
                            _ => y.children.retain(|h| !removes(h)),
                        }
                    }
                });
                e.subst(parent, k, 1, vec![Child::E(x)]);
            }
            // Those based on it move to its base.
            let (i, root, _, _) = e.style_elem(&id)?;
            let children: Vec<(usize, Elem)> = e.others[i].tree.root.children.iter().enumerate().filter_map(|(k, h)| if let Child::E(s) = h { (s.is("style") && s.elems().any(|b| (b.is("basedOn") || b.is("next")) && b.attr("val").as_deref() == Some(id.as_str()))).then(|| (k, s.clone())) } else { None }).collect();
            for (k, mut s) in children {
                let other = s.attr("styleId").unwrap_or_default();
                for b in s.elems_mut() {
                    if b.attr("val").as_deref() == Some(id.as_str()) {
                        if b.is("basedOn") {
                            match &base {
                                Some(v) => b.set_attr("w:val", v),
                                None => b.set_attr("w:val", ""),
                            }
                        } else if b.is("next") {
                            b.set_attr("w:val", &other);
                        }
                    }
                }
                s.children.retain(|h| !matches!(h, Child::E(b) if b.is("basedOn") && b.attr("val").as_deref() == Some("")));
                e.subst(root, k, 1, vec![Child::E(s)]);
            }
            let (_, root, k, _) = e.style_elem(&id)?;
            e.subst(root, k, 1, vec![]);
            e.near(sel.1, None)
        })
    }
}

/// Content of an element written with the `w` prefix.
pub(super) fn interior_w(e: &Elem) -> String {
    let pre = e.prefix().to_string();
    let mut o = String::new();
    e.elems().for_each(|y| y.write(&mut o));
    if pre == "w" || pre.is_empty() {
        return o;
    }
    o.replace(&format!("<{pre}:"), "<w:").replace(&format!("</{pre}:"), "</w:").replace(&format!(" {pre}:"), " w:")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The styles of LibreOffice have a name to show, and those in use can be chosen.
    #[test]
    fn styles_that_come_with_other_programs() {
        let mut e = Editor::blank();
        let style = |id: &str, name: &str, own: bool| format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\"{} w:styleId=\"{id}\"><w:name w:val=\"{name}\"/></w:style>", if own { " w:customStyle=\"1\"" } else { "" });
        let s = e.start();
        e.step((s, s), false, |e| {
            for (id, name, own) in [("BodyText", "Body Text", false), ("Listing", "List", false), ("Index", "Index", false), ("Mine", "Index", true)] {
                e.insert_style(&style(id, name, own))?;
            }
            Ok((s, s))
        })
        .unwrap();
        e.paragraphs_with((s, s), &ParaFormat::Style("BodyText".into())).unwrap();
        let v = e.style_names();
        let of = |id: &str| v.iter().find(|s| s.id == id).map(|s| (s.name.as_str(), s.own, s.listed)).unwrap();
        assert_eq!(of("BodyText"), ("Cuerpo del texto", false, true));
        assert_eq!(of("Listing"), ("Lista", false, false));
        assert_eq!(of("Index"), ("Índice", false, false));
        assert_eq!(of("Mine"), ("Index", true, true));
        assert_eq!(e.styles().iter().filter(|s| s.1 == "Cuerpo del texto").count(), 1);
        assert_eq!(e.list_styles().iter().find(|s| s.id == "Mine").unwrap().data.name, "Index");
    }
}
