//! What is less common in an RTF: comments, bookmarks, form fields, index entries, character
//! styles, the other scripts of the text, drop caps, numbering of notes and lines, the borders of
//! the page and the data of the document.
use super::*;
use crate::write::xml_escape;

const MAX_COMMENTS: usize = 20_000;
const MAX_NAME: usize = 4096;
/// Letters of who wrote a comment: it is said once in the file and again in each comment.
const MAX_AUTHOR: usize = 255;

/// A short text that is not of the document, and what it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Name {
    BookmarkStart,
    BookmarkEnd,
    CommentStart,
    CommentEnd,
    Initials,
    Author,
    /// The number of a comment and its date.
    Comment,
    Date,
    Title,
    Creator,
    /// Another datum of the document, by its place in `CORE`.
    Core(u8),
    Form,
    FormText,
    FormFormat,
    FormHelp,
    Choice,
    IndexEntry,
}

#[derive(Default)]
pub(super) struct FormField {
    kind: i32,
    result: i32,
    default: i32,
    name: String,
    choices: Vec<String>,
    first: String,
    help: String,
    format: String,
    /// What a text is: `ooxml::word_fields::FORM_TEXTS`.
    asks: i32,
    most: i32,
}

/// Numbering of the footnotes or the endnotes.
#[derive(Default, Clone)]
pub(super) struct NoteRules {
    format: &'static str,
    start: i32,
    restart: &'static str,
    place: &'static str,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Lines {
    by: i32,
    distance: i32,
    start: i32,
    restart: u8,
}

/// Words of `\info` and their names in `docProps/core.xml`; the last two are dates.
const CORE: [(&str, &str); 7] = [("subject", "dc:subject"), ("keywords", "cp:keywords"), ("doccomm", "dc:description"), ("category", "cp:category"), ("operator", "cp:lastModifiedBy"), ("creatim", "dcterms:created"), ("revtim", "dcterms:modified")];
/// Groups that a program writes for itself, or that say again what is said elsewhere.
const FOR_THEMSELVES: &[&str] = &[
    "generator", "themedata", "colorschememapping", "latentstyles", "datastore", "wgrffmtfilter", "rsidtbl", "xmlnstbl", "mmathPr", "pnseclvl", "defchp", "defpap", "blipuid", "pgdsctbl", "pgdscno", "updnprop",
    "fchars", "lchars", "hlinkbase", "ud", "ts", "keycode", "datafield", "atnicn", "bkmkcolf", "bkmkcoll", "levelmarker",
    // An object, whose loss is said on reading it.
    "objclass", "objdata", "objname", "objtime", "objalias", "objsect",
];
/// The rest of what is known of a document.
#[derive(Default)]
pub(super) struct Extra {
    pub title: String,
    pub author: String,
    core: [String; 5],
    /// Year, month, day, hour and minute it was made and saved, and the one being read.
    dates: [[i32; 5]; 2],
    date: usize,
    pub mirrored: bool,
    pub recording: bool,
    pub notes: [NoteRules; 2],
    pub hyphenation: bool,
    pub hyphen_zone: Option<i32>,
    pub hyphen_limit: i32,
    pub hyphen_no_caps: bool,
    /// What may be done to the document, by its name in DOCX.
    pub allows: Option<&'static str>,
    /// The protection has a password.
    pub locked: bool,
    /// It says that the protection is not in use.
    pub loose: bool,
    /// The colour of the page is being read.
    pub in_background: bool,
    pub background: Option<u32>,
    form: Option<FormField>,
    /// The field that was just read is a list to choose from.
    pub chooses: bool,
    bookmarks: HashMap<String, usize>,
    /// Comments by the number the file gives them.
    comment_ids: HashMap<String, usize>,
    comment_count: usize,
    initials: String,
    comment_author: String,
    pub comments: String,
    pub comment_rels: Rels,
    pub char_styles: BTreeMap<u16, Style>,
}

/// Date and time as Word packs it (`DTTM`).
pub(super) fn date(v: u32) -> Option<String> {
    crate::doc::drawing::date(v)
}
fn note_format(w: &str) -> &'static str {
    match w {
        "ar" => "decimal",
        "alc" => "lowerLetter",
        "auc" => "upperLetter",
        "rlc" => "lowerRoman",
        "ruc" => "upperRoman",
        "chi" => "chicago",
        _ => "",
    }
}

impl Reader<'_> {
    fn name_of(&mut self, n: Name) {
        // Where nothing is read, neither are they.
        if self.state.opened == Opened::Nothing && self.state.dest != Dest::Skip {
            self.state.dest = Dest::Name;
            self.state.opened = Opened::Name(n);
            self.name.clear();
            self.name_changed = None;
        }
    }
    pub(super) fn name_char(&mut self, c: char) {
        if self.name.len() < MAX_NAME {
            self.name.push(c);
            if self.state.chars.change != 0 {
                self.name_changed = Some(self.state.chars);
            }
        }
    }
    /// Something between the runs of the paragraph.
    fn between(&mut self, x: &str) {
        self.flush_text();
        self.count(x.len());
        self.story().runs.push_str(x);
    }

    /// Words of this module; `false` if it is none of them.
    pub(super) fn more_word(&mut self, w: &str, n: Option<i32>) -> bool {
        let v = n.unwrap_or(0);
        let on = v != 0 || n.is_none();
        let text = self.state.dest == Dest::Text;
        let assoc = self.state.assoc;
        let c = &mut self.state.chars;
        match w {
            // ---- Characters ----
            "cs" => c.style = v.clamp(0, 65_535) as u16,
            "outl" => self.char_flag(OUTLINE, on),
            "shad" => self.char_flag(SHADOW, on),
            "embo" => {
                self.char_flag(SUNKEN, false);
                self.char_flag(RAISED, on);
            }
            "impr" => {
                self.char_flag(RAISED, false);
                self.char_flag(SUNKEN, on);
            }
            "accnone" | "accdot" | "acccomma" | "acccircle" | "accunderdot" => c.emphasis = output::EMPHASIS.iter().position(|e| e.0 == w).unwrap_or(0) as u8,
            "noproof" => self.char_flag(NO_PROOF, on),
            "charscalex" => c.scale = if v == 100 { 0 } else { v.clamp(0, 600) as u16 },
            "horzvert" => c.turn = if v == 0 { 1 } else { 2 },
            // Ours: nobody else has them, and they come after the one that all have.
            "roturn" => c.turn = if v == 270 && c.turn > 0 { 3 + (c.turn - 1) % 2 } else { c.turn },
            "rofaint" => c.faint = v.clamp(0, 100) as u8,
            "ulc" => c.under_color = v.clamp(0, 4095) as u16,
            "alang" => c.lang_complex = v.clamp(0, 65_535) as u16,
            // Whose the words that begin with an `a` are.
            "rtlch" => self.state.assoc = 1,
            "dbch" => self.state.assoc = 2,
            "ltrch" | "loch" | "hich" => self.state.assoc = 0,
            "af" if assoc > 0 => {
                let f = self.font_of(v);
                let c = &mut self.state.chars;
                *(if assoc == 1 { &mut c.font_complex } else { &mut c.font_asia }) = f;
            }
            "afs" if assoc == 1 => c.size_complex = v.clamp(2, 3276) as u16,
            "ab" if assoc == 1 => self.char_flag(BOLD_COMPLEX, on),
            "ai" if assoc == 1 => self.char_flag(ITALIC_COMPLEX, on),
            "revdttm" => c.date = v as u32,
            "revdttmdel" => c.date_deleted = v as u32,
            // ---- Paragraphs ----
            "rtlpar" => self.para_flag(RTL, true),
            "ltrpar" => self.para_flag(RTL, false),
            "nosnaplinegrid" => self.para_flag(OFF_GRID, true),
            "sectlinegrid" => self.section.grid = v.clamp(0, 31_680),
            "sectdefaultcl" => self.section.on_grid = false,
            "sectspecifyl" | "sectspecifycl" | "sectspecifygen" => (self.section.on_grid, self.gridded) = (true, true),
            "noline" => self.para_flag(NO_LINES, true),
            "hyphpar" => self.para_flag(NO_HYPHENS, !on),
            "dropcapli" => self.para().drop.0 = v.clamp(0, 10) as u8,
            "dropcapt" => self.para().drop.1 = v.clamp(0, 2) as u8,
            "dfrmtxtx" => self.para().drop.2 = v.clamp(0, 31_680) as u16,
            // ---- Sections and the document ----
            "pgndec" => self.section.format = "",
            "pgnucrm" => self.section.format = "upperRoman",
            "pgnlcrm" => self.section.format = "lowerRoman",
            "pgnucltr" => self.section.format = "upperLetter",
            "pgnlcltr" => self.section.format = "lowerLetter",
            "colno" => self.section.column = v.clamp(1, 45) as usize,
            "colw" | "colsr" => {
                let s = &mut self.section;
                let k = s.column.max(1);
                if s.widths.len() < k {
                    s.widths.resize(k, (0, 0));
                }
                let c = &mut s.widths[k - 1];
                *(if w == "colw" { &mut c.0 } else { &mut c.1 }) = v.clamp(0, 31_680);
            }
            "rtlsect" => self.section.rtl = true,
            "linemod" => self.section.lines.by = v.clamp(0, 100),
            "linex" => self.section.lines.distance = v.clamp(0, 31_680),
            "linestarts" => self.section.lines.start = v.clamp(0, 32_767),
            "linerestart" => self.section.lines.restart = 1,
            "lineppage" => self.section.lines.restart = 0,
            "linecont" => self.section.lines.restart = 2,
            "pgbrdropt" => self.section.from_page = v >> 5 & 7 == 1,
            "pgbrdrt" => self.edge = Edge::Page(0),
            "pgbrdrl" => self.edge = Edge::Page(1),
            "pgbrdrb" => self.edge = Edge::Page(2),
            "pgbrdrr" => self.edge = Edge::Page(3),
            "rtlrow" | "taprtl" => self.row_def().rtl = true,
            "trpaddr" => self.row_def().right = Some(v.clamp(0, 2000)),
            "hyphauto" => self.extra_data.hyphenation = on,
            "hyphhotz" => self.extra_data.hyphen_zone = Some(v.clamp(0, 31_680)),
            "hyphconsec" => self.extra_data.hyphen_limit = v.clamp(0, 100),
            "hyphcaps" => self.extra_data.hyphen_no_caps = !on,
            "margmirror" => self.extra_data.mirrored = on,
            "revisions" => self.extra_data.recording = on,
            "formprot" => self.extra_data.allows = on.then_some("forms"),
            "readprot" => self.extra_data.allows = on.then_some("readOnly"),
            "annotprot" => self.extra_data.allows = on.then_some("comments"),
            "revprot" => self.extra_data.allows = on.then_some("trackedChanges"),
            "enforceprot" => self.extra_data.loose = !on,
            "ftnstart" | "sftnstart" => self.extra_data.notes[0].start = v,
            "aftnstart" | "saftnstart" => self.extra_data.notes[1].start = v,
            "ftnrestart" | "sftnrestart" => self.extra_data.notes[0].restart = "eachSect",
            "ftnrstpg" | "sftnrstpg" => self.extra_data.notes[0].restart = "eachPage",
            "aftnrestart" | "saftnrestart" => self.extra_data.notes[1].restart = "eachSect",
            "ftntj" | "sftntj" => self.extra_data.notes[0].place = "beneathText",
            "ftnbj" | "sftnbj" => self.extra_data.notes[0].place = "",
            // ---- Names ----
            "bkmkstart" if text => self.name_of(Name::BookmarkStart),
            "bkmkend" if text => self.name_of(Name::BookmarkEnd),
            "atrfstart" if text => self.name_of(Name::CommentStart),
            "atrfend" if text => self.name_of(Name::CommentEnd),
            "atnid" if text => self.name_of(Name::Initials),
            "atnauthor" if text => self.name_of(Name::Author),
            "atnref" if text => self.name_of(Name::Comment),
            "atndate" if text => self.name_of(Name::Date),
            "xe" if text => self.name_of(Name::IndexEntry),
            "annotation" if text => {
                if self.extra_data.comment_count >= MAX_COMMENTS {
                    self.state.dest = Dest::Skip;
                    return true;
                }
                self.comment = Default::default();
                self.new_story(StoryKind::Comment, Opened::Comment);
                if self.state.dest == Dest::Skip {
                    self.warn("los comentarios de las notas y los cuadros de texto no se leen");
                }
            }
            "info" => self.state.dest = Dest::Info,
            "background" if text && self.state.opened == Opened::Nothing => {
                self.extra_data.in_background = true;
                self.state.opened = Opened::Background;
            }
            _ => {
                let (k, rest) = match (w.strip_prefix("aftnn"), w.strip_prefix("saftnn"), w.strip_prefix("sftnn"), w.strip_prefix("ftnn")) {
                    (Some(r), ..) | (_, Some(r), ..) => (1, r),
                    (.., Some(r), _) | (.., Some(r)) => (0, r),
                    _ => return false,
                };
                let f = note_format(rest);
                if f.is_empty() {
                    return false;
                }
                self.extra_data.notes[k].format = f;
            }
        }
        true
    }
    /// A word that is not understood here: if it is of something that would be missed, it is noted.
    pub(super) fn leave_out(&mut self, w: &str, group: bool) {
        if self.state.dest == Dest::Skip {
            return;
        }
        let what = match w {
            "posx" | "posy" | "posnegx" | "posnegy" | "posxc" | "posxr" | "posxi" | "posxo" | "posyc" | "posyt" | "posyb" | "absw" | "absh" => "los párrafos dentro de un marco quedan en su sitio del texto",
            "oldcprops" | "oldpprops" | "oldtprops" | "oldsprops" => "los cambios de formato registrados se dan por aceptados",
            "userprops" | "docvar" => "las propiedades propias y las variables del documento se pierden",
            "passwordhash" => {
                self.extra_data.locked = true;
                return;
            }
            "protusertbl" => "la protección del documento se pierde",
            "shpgrp" => "las formas agrupadas quedan sueltas",
            "listpicture" => "las viñetas con imagen quedan con otro signo",
            _ if group && !FOR_THEMSELVES.contains(&w) => "hay partes del archivo que no se conocen y se pierden",
            _ => return,
        };
        if !self.left_out.contains(&what) {
            self.left_out.push(what);
        }
    }
    /// Words of the data of the document.
    pub(super) fn info_word(&mut self, w: &str, v: i32) -> bool {
        if let Some(k) = CORE.iter().position(|c| c.0 == w) {
            match k.checked_sub(5) {
                Some(d) => self.extra_data.date = d,
                None => self.name_of(Name::Core(k as u8)),
            }
            return true;
        }
        if let Some(k) = ["yr", "mo", "dy", "hr", "min"].iter().position(|x| *x == w) {
            self.extra_data.dates[self.extra_data.date][k] = v;
            return true;
        }
        match w {
            "title" => self.name_of(Name::Title),
            "author" => self.name_of(Name::Creator),
            "u" | "uc" => return false,
            "upr" => (self.before_upr, self.state.dest) = (Dest::Info, Dest::Skip),
            // The dates that are not kept.
            "sec" => {}
            _ => self.state.dest = Dest::Skip,
        }
        true
    }
    /// Words of `\formfield`.
    pub(super) fn form_word(&mut self, w: &str, v: i32) -> bool {
        let f = self.extra_data.form.get_or_insert_default();
        match w {
            "fftype" => f.kind = v,
            "ffres" => f.result = v,
            "ffdefres" => f.default = v,
            "ffname" => self.name_of(Name::Form),
            "ffl" => self.name_of(Name::Choice),
            "ffmaxlen" => f.most = v,
            "fftypetxt" => f.asks = v,
            "ffformat" => self.name_of(Name::FormFormat),
            "ffdeftext" => self.name_of(Name::FormText),
            "ffhelptext" => self.name_of(Name::FormHelp),
            "u" | "uc" => return false,
            // Texts that are not used: its macros.
            "ffstattext" | "ffentrymcr" | "ffexitmcr" => self.state.dest = Dest::Skip,
            _ => {}
        }
        true
    }
    pub(super) fn new_form(&mut self) {
        self.extra_data.form = None;
        self.extra_data.chooses = false;
    }
    /// The form data of the field that begins, as Word keeps it.
    pub(super) fn form_data(&mut self) -> String {
        let Some(f) = self.extra_data.form.take() else { return String::new() };
        let result = if f.result == 25 { f.default } else { f.result };
        let mut o = String::from("<w:ffData><w:name w:val=\"");
        xml_escape(&mut o, &f.name);
        o.push_str("\"/><w:enabled/><w:calcOnExit w:val=\"0\"/>");
        if !f.help.is_empty() {
            o.push_str("<w:helpText w:type=\"text\" w:val=\"");
            xml_escape(&mut o, &f.help);
            o.push_str("\"/>");
        }
        match f.kind {
            1 => {
                let _ = write!(o, "<w:checkBox><w:sizeAuto/><w:default w:val=\"{}\"/><w:checked w:val=\"{}\"/></w:checkBox>", (f.default == 1) as u8, (result == 1) as u8);
            }
            2 => {
                self.extra_data.chooses = !f.choices.is_empty();
                let _ = write!(o, "<w:ddList><w:result w:val=\"{}\"/>", result.clamp(0, 24));
                for c in &f.choices {
                    o.push_str("<w:listEntry w:val=\"");
                    xml_escape(&mut o, c);
                    o.push_str("\"/>");
                }
                o.push_str("</w:ddList>");
            }
            _ => {
                o.push_str("<w:textInput>");
                if let Some(t) = usize::try_from(f.asks).ok().filter(|k| *k > 0).and_then(|k| ooxml::word_fields::FORM_TEXTS.get(k)) {
                    let _ = write!(o, "<w:type w:val=\"{t}\"/>");
                }
                if !f.first.is_empty() {
                    o.push_str("<w:default w:val=\"");
                    xml_escape(&mut o, &f.first);
                    o.push_str("\"/>");
                }
                if f.most > 0 {
                    let _ = write!(o, "<w:maxLength w:val=\"{}\"/>", f.most.min(32_767));
                }
                if !f.format.is_empty() {
                    o.push_str("<w:format w:val=\"");
                    xml_escape(&mut o, &f.format);
                    o.push_str("\"/>");
                }
                o.push_str("</w:textInput>");
            }
        }
        o + "</w:ffData>"
    }

    fn comment_number(&mut self, id: &str) -> usize {
        if let Some(n) = self.extra_data.comment_ids.get(id) {
            return *n;
        }
        let n = self.extra_data.comment_ids.len();
        if n < 2 * MAX_COMMENTS {
            self.extra_data.comment_ids.insert(id.to_string(), n);
        }
        n
    }
    /// A name has been read whole. The state is still its own.
    pub(super) fn end_name(&mut self, kind: Name) {
        let t = std::mem::take(&mut self.name);
        let t = t.trim();
        match kind {
            Name::BookmarkStart => {
                let n = self.extra_data.bookmarks.len() + 1;
                if !t.is_empty() && n <= 100_000 && !self.extra_data.bookmarks.contains_key(t) {
                    self.extra_data.bookmarks.insert(t.to_string(), n);
                    let mut x = format!("<w:bookmarkStart w:id=\"{n}\" w:name=\"");
                    xml_escape(&mut x, t);
                    self.between(&(x + "\"/>"));
                }
            }
            Name::BookmarkEnd => {
                if let Some(n) = self.extra_data.bookmarks.get(t).copied() {
                    self.between(&format!("<w:bookmarkEnd w:id=\"{n}\"/>"));
                }
            }
            // Comments go only in the text, as in `new_story`.
            Name::CommentStart | Name::CommentEnd if self.stories.len() > 1 => {}
            Name::CommentStart | Name::CommentEnd => {
                let n = self.comment_number(t);
                self.between(&format!("<w:commentRange{} w:id=\"{n}\"/>", if kind == Name::CommentStart { "Start" } else { "End" }));
            }
            Name::Initials => self.extra_data.initials = t.chars().take(MAX_AUTHOR).collect(),
            Name::Author => self.extra_data.comment_author = t.chars().take(MAX_AUTHOR).collect(),
            Name::Comment => self.comment.0 = Some(t.into()),
            Name::Date => self.comment.1 = t.parse::<i64>().ok().and_then(|v| date(v as u32)),
            Name::Title => self.extra_data.title = t.into(),
            Name::Creator => self.extra_data.author = t.into(),
            Name::Core(k) => self.extra_data.core[k as usize % 5] = t.into(),
            Name::Form | Name::FormText | Name::FormHelp | Name::FormFormat => {
                if let Some(f) = &mut self.extra_data.form {
                    *(match kind {
                        Name::Form => &mut f.name,
                        Name::FormText => &mut f.first,
                        Name::FormFormat => &mut f.format,
                        _ => &mut f.help,
                    }) = t.into();
                }
            }
            Name::Choice => {
                if let Some(f) = self.extra_data.form.as_mut().filter(|f| f.choices.len() < 200) {
                    f.choices.push(t.into());
                }
            }
            Name::IndexEntry => {
                if !t.is_empty() {
                    self.state.dest = Dest::Text;
                    if let Some(c) = self.name_changed.take() {
                        self.as_changed(c);
                    }
                    let mut x = String::from("<w:instrText xml:space=\"preserve\"> XE \"");
                    xml_escape(&mut x, &t.replace('"', ""));
                    self.element("<w:fldChar w:fldCharType=\"begin\"/>");
                    self.element(&(x + "\" </w:instrText>"));
                    self.element("<w:fldChar w:fldCharType=\"end\"/>");
                }
            }
        }
    }
    /// The end of a comment, already out of its group.
    pub(super) fn end_comment(&mut self, s: Story) {
        let (id, date) = std::mem::take(&mut self.comment);
        // Without a number, one that nobody else has.
        let id = id.unwrap_or_else(|| format!("#{}", self.extra_data.comment_count));
        let n = self.comment_number(&id);
        self.extra_data.comment_count += 1;
        let x = &mut self.extra_data;
        let _ = write!(x.comments, "<w:comment w:id=\"{n}\" w:author=\"");
        xml_escape(&mut x.comments, &x.comment_author);
        x.comments.push_str("\" w:initials=\"");
        xml_escape(&mut x.comments, &x.initials);
        if let Some(d) = date {
            let _ = write!(x.comments, "\" w:date=\"{d}");
        }
        let _ = write!(x.comments, "\">{}</w:comment>", s.out);
        x.comment_rels.extend(s.rels);
        let more = 6 * (x.comment_author.len() + x.initials.len());
        self.count(more);
        self.element(&format!("<w:commentReference w:id=\"{n}\"/>"));
    }

    // ---------- What is written ----------

    /// The properties of the paragraph with those of its character style over them.
    pub(super) fn styled(&self, base: &Chars, id: u16) -> Option<Chars> {
        let s = &self.extra_data.char_styles.get(&id)?.chars;
        let (p, mut b) = (&self.plain, *base);
        macro_rules! over { ($($c:ident),*) => { $( if s.$c != p.$c { b.$c = s.$c; } )* } }
        over!(font, size, underline, vertical, color, background, spacing, kern, raised, lang, font_complex, size_complex, font_asia, under_color, scale, lang_complex, emphasis, border);
        let said = s.flags ^ p.flags;
        b.flags = b.flags & !said | s.flags & said;
        Some(b)
    }
    pub(super) fn character_styles(&self, o: &mut String) {
        for (n, s) in &self.extra_data.char_styles {
            let _ = write!(o, "<w:style w:type=\"character\" w:styleId=\"C{n}\"><w:name w:val=\"");
            xml_escape(o, &s.name);
            let _ = write!(o, "\"/><w:rPr>{}</w:rPr></w:style>", self.rpr(&s.chars, &self.plain, false));
        }
    }
    pub(super) fn section_more(&self, o: &mut String, s: &Section) {
        if s.borders.iter().any(Option::is_some) {
            let _ = write!(o, "<w:pgBorders w:offsetFrom=\"{}\">", if s.from_page { "page" } else { "text" });
            for (b, tag) in s.borders.iter().zip(["top", "left", "bottom", "right"]) {
                if let Some(b) = b {
                    output::border(o, &self.colors, tag, b);
                }
            }
            o.push_str("</w:pgBorders>");
        }
        let l = s.lines;
        if l.by > 0 {
            let _ = write!(o, "<w:lnNumType w:countBy=\"{}\" w:start=\"{}\" w:distance=\"{}\" w:restart=\"{}\"/>", l.by, (l.start - 1).max(0), l.distance, ["newPage", "newSection", "continuous"][l.restart as usize % 3]);
        }
        if s.first_page.is_some() || !s.format.is_empty() {
            o.push_str("<w:pgNumType");
            if !s.format.is_empty() {
                let _ = write!(o, " w:fmt=\"{}\"", s.format);
            }
            if let Some(n) = s.first_page {
                let _ = write!(o, " w:start=\"{n}\"");
            }
            o.push_str("/>");
        }
        let n = s.columns.clamp(1, 45);
        let line = if s.line { " w:sep=\"1\"" } else { "" };
        if n > 1 && s.widths.len() == n as usize && s.widths.iter().all(|w| w.0 > 0) {
            let _ = write!(o, "<w:cols w:num=\"{n}\" w:equalWidth=\"0\"{line}>");
            for (w, gap) in &s.widths {
                let _ = write!(o, "<w:col w:w=\"{w}\" w:space=\"{gap}\"/>");
            }
            o.push_str("</w:cols>");
        } else if n > 1 {
            let _ = write!(o, "<w:cols w:num=\"{n}\" w:space=\"{}\"{line}/>", s.gap.clamp(0, 31_680));
        }
    }
    /// The rest of `docProps/core.xml`.
    pub(super) fn core(&self) -> String {
        let mut o = String::new();
        for ((_, tag), v) in CORE.iter().zip(&self.extra_data.core).filter(|x| !x.1.is_empty()) {
            let _ = write!(o, "<{tag}>");
            xml_escape(&mut o, v);
            let _ = write!(o, "</{tag}>");
        }
        for ((_, tag), [y, m, d, h, min]) in CORE[5..].iter().zip(self.extra_data.dates) {
            if (1601..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) && (0..24).contains(&h) && (0..60).contains(&min) {
                let _ = write!(o, "<{tag} xsi:type=\"dcterms:W3CDTF\">{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:00Z</{tag}>");
            }
        }
        o
    }
    /// In `w:settings`, before the tabs, after them and before the compatibility.
    pub(super) fn settings(&self) -> [String; 3] {
        let x = &self.extra_data;
        let mut v = [String::new(), String::new(), String::new()];
        if x.background.is_some() {
            v[0].push_str("<w:displayBackgroundShape/>");
        }
        if x.mirrored {
            v[0].push_str("<w:mirrorMargins/>");
        }
        if x.recording {
            v[0].push_str("<w:trackRevisions/>");
        }
        if let Some(a) = x.allows.filter(|_| !x.loose) {
            // The hash of an RTF is not checked: it stays shut until who has the password lifts it.
            let lock = if x.locked { " w:hash=\"AA==\" w:cryptAlgorithmSid=\"0\"" } else { "" };
            let _ = write!(v[0], "<w:documentProtection w:edit=\"{a}\" w:enforcement=\"1\"{lock}/>");
        }
        if x.hyphenation {
            v[1].push_str("<w:autoHyphenation/>");
            if x.hyphen_limit > 0 {
                let _ = write!(v[1], "<w:consecutiveHyphenLimit w:val=\"{}\"/>", x.hyphen_limit);
            }
            if let Some(z) = x.hyphen_zone {
                let _ = write!(v[1], "<w:hyphenationZone w:val=\"{z}\"/>");
            }
            if x.hyphen_no_caps {
                v[1].push_str("<w:doNotHyphenateCaps/>");
            }
        }
        for (k, tag) in ["footnotePr", "endnotePr"].iter().enumerate() {
            let n = &x.notes[k];
            if self.note_count[k] == 0 {
                continue;
            }
            let _ = write!(v[2], "<w:{tag}>");
            for (e, t) in [("pos", n.place), ("numFmt", n.format)] {
                if !t.is_empty() {
                    let _ = write!(v[2], "<w:{e} w:val=\"{t}\"/>");
                }
            }
            if n.start > 1 {
                let _ = write!(v[2], "<w:numStart w:val=\"{}\"/>", n.start.min(16_383));
            }
            if !n.restart.is_empty() {
                let _ = write!(v[2], "<w:numRestart w:val=\"{}\"/>", n.restart);
            }
            let _ = write!(v[2], "</w:{tag}>");
        }
        v
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_author_is_not_repeated_whole() {
        let mut b = format!("{{\\rtf1{{\\*\\atnauthor {}}}", "\"".repeat(4000)).into_bytes();
        (0..100).for_each(|_| b.extend(b"{\\*\\annotation a}"));
        b.extend(b"x}");
        let docx = super::to_docx(&b).unwrap().bytes;
        let n = ooxml::Package::from_bytes(docx).unwrap().part("word/comments.xml").unwrap().len();
        assert!(n > 100 * 255 && n < 100 * 2000, "{n}");
    }
}
