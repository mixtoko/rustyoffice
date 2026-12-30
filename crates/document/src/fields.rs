//! Fields whose value is worked out when the document is shown or printed, not taken from what
//! was saved: date, time, author, title, subject and file name.
use ooxml::custom::{self, Kind, Property, Variable};
use ooxml::regional::{Conventions, Language, Regional};
use std::sync::Arc;

/// A field that is updated by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveField {
    /// `DATE` or `TIME`, with its `\@` picture if it had one.
    Date { picture: Option<String>, time: bool },
    Author,
    Title,
    Subject,
    /// `FILENAME`; with `\p`, the whole path.
    FileName { path: bool },
    /// `STYLEREF`: the text of the heading of the page, or of the last one before it.
    StyleRef(StyleRef),
    /// `DOCPROPERTY`: a property the document makes up for itself, or one of the usual ones.
    Property(String),
    /// `DOCVARIABLE`: a variable of the document, OpenDocument's user field. `formatted` with a
    /// picture (`\#`, `\@`).
    Variable { name: String, formatted: bool },
    /// The number of a page near this one, as OpenDocument has it: how many pages after it and, if it
    /// does not go as those of the pages, its format.
    PageAt { after: i64, format: Option<&'static str> },
    /// How many pages there are, in a format of its own.
    PageTotal(&'static str),
    /// `SECTIONPAGES`: how many pages its section has, with its format.
    SectionPages(&'static str),
    /// One that is locked (`fldLock`), such as the date of a letter: it says what it said.
    Locked,
}
impl LiveField {
    /// The one of an OpenDocument field (`odf`, `odf_fields`).
    fn of_odf(instr: &str) -> Option<LiveField> {
        let v = ooxml::word_fields::words_up_to(instr, ooxml::word_fields::ODF_WORDS);
        if v.get(1)? != ooxml::word_fields::ODF_FIELD || v.get(2)? != "text:page-number" {
            return None;
        }
        let of = |k: &str| v.iter().skip(3).find_map(|x| x.strip_prefix(k)?.strip_prefix('='));
        // LibreOffice counts both.
        let near = match of("text:select-page") {
            Some("next") => 1,
            Some("previous") => -1,
            _ => 0,
        };
        let more: i64 = of("text:page-adjust").and_then(|a| a.parse::<i32>().ok()).unwrap_or(0).into();
        let format = of("style:num-format").and_then(|f| Some(match f {
            "1" => "decimal",
            "I" => "upperRoman",
            "i" => "lowerRoman",
            "A" => "upperLetter",
            "a" => "lowerLetter",
            _ => return None,
        }));
        Some(LiveField::PageAt { after: near + more, format })
    }
}

/// The paragraphs a `STYLEREF` looks for.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleRef {
    /// Heading level, from 1; 0 if it is another style.
    pub level: u8,
    /// Its name, without spaces and in lower case.
    style: String,
    /// The last one of the page instead of the first one (`\l`).
    pub last: bool,
}
impl StyleRef {
    fn parse(t: &str) -> Option<StyleRef> {
        let t = t.get("STYLEREF".len()..)?.trim_start();
        let (name, rest) = match t.strip_prefix('"') {
            Some(q) => q.split_once('"')?,
            None => t.split_once(char::is_whitespace).unwrap_or((t, "")),
        };
        // The number of the paragraph, or where it is, instead of its text.
        if name.is_empty() || name.starts_with('\\') || rest.split_whitespace().any(|s| matches!(s.to_ascii_lowercase().as_str(), "\\n" | "\\p" | "\\r" | "\\s" | "\\t" | "\\w")) {
            return None;
        }
        let style = plain_name(name);
        Some(StyleRef { level: heading_level(name).unwrap_or(0), style, last: rest.split_whitespace().any(|s| s.eq_ignore_ascii_case("\\l")) })
    }
    /// Whether a paragraph with this style and outline level, from 0, is one of them.
    pub fn is(&self, style: &str, outline: Option<u8>) -> bool {
        self.level > 0 && outline == Some(self.level - 1) || plain_name(style) == self.style
    }
}
/// The heading level a style name says, from 1.
pub(crate) fn heading_level(name: &str) -> Option<u8> {
    let style = plain_name(name);
    // Word writes the name of the style in its own language.
    let n = ["", "heading", "título", "titulo", "titre", "überschrift", "titolo", "kop", "rubrik"].iter().find_map(|p| style.strip_prefix(p)?.parse::<u8>().ok());
    n.filter(|n| (1..=9).contains(n))
}
fn plain_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).take(200).collect()
}

/// What a live field shows, with the text the file had saved for it (shown when the value is
/// unknown, such as the name of a document that has not been saved yet).
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub kind: LiveField,
    pub cached: String,
    /// `\* Upper`, `\* Lower`, `\* FirstCap`, `\* Caps`.
    pub case: Option<char>,
}

/// Document data the fields show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldData {
    pub title: String,
    pub subject: String,
    pub author: String,
    /// Full path of the file, once it is known.
    pub path: Option<Arc<str>>,
    /// Its own properties and its variables, if some field shows them.
    pub custom: Arc<Custom>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Custom {
    pub properties: Vec<Property>,
    pub variables: Vec<Variable>,
}
impl Custom {
    /// From the package of a document whose main part is `part`.
    pub fn read(q: &mut ooxml::Package, part: &str) -> Custom {
        let settings = q.relationships(part).into_values().find(|r| r.kind == "settings" && !r.external);
        let variables = settings.and_then(|r| q.xml(&r.target).ok()).map(|n| custom::variables(&n)).unwrap_or_default();
        Custom { properties: custom::read(q), variables }
    }
}
impl FieldData {
    /// The text a property shows; `cached` is the one the file had.
    fn property(&self, name: &str, cached: &str, language: &str) -> Option<String> {
        let Some(p) = self.custom.properties.iter().find(|p| custom::same(&p.name, name)) else {
            let v = match name.to_lowercase().as_str() {
                "title" => &self.title,
                "subject" => &self.subject,
                "author" => &self.author,
                _ => return None,
            };
            return (!v.trim().is_empty()).then(|| v.clone());
        };
        let had = !cached.trim().is_empty();
        Some(match p.kind {
            Kind::Text => p.value.clone(),
            Kind::Number => {
                let v = p.value.trim();
                // With the format it had, if it is the same number.
                if had && ooxml::word_fields::parse_number(cached) == v.parse().ok() {
                    return Some(cached.into());
                }
                v.replace('.', &names(language).decimal.to_string())
            }
            // Each program writes these its own way.
            Kind::YesNo | Kind::Date if had => cached.into(),
            Kind::YesNo => if p.value == "true" { "Y" } else { "N" }.into(),
            Kind::Date => {
                let (y, m, d) = custom::date(&p.value)?;
                format_date(days(y, m, d)? * 86_400, &default_picture(language, false), language)
            }
        })
    }
    /// What `DOCPROPERTY` or `DOCVARIABLE` gives, without looking at what it showed.
    pub fn of(&self, instr: &str, language: &str) -> Option<String> {
        match parse(instr)? {
            LiveField::Property(n) => self.property(&n, "", language),
            LiveField::Variable { name, .. } => custom::find(&self.custom.variables, &name).map(|v| v.compared().into()),
            _ => None,
        }
    }
}

/// Whether the mark a field begins with, or the field, says that it does not change.
pub fn locked(value: Option<&str>) -> bool {
    value.is_some_and(|l| !matches!(l, "0" | "false" | "off"))
}

/// The live field of an instruction (`DATE \@ "dd/MM/yyyy"`), if it is one.
pub fn parse(instr: &str) -> Option<LiveField> {
    let t = instr.trim();
    let name = t.split_whitespace().next()?.to_ascii_uppercase();
    let picture = || {
        let i = t.find("\\@")?;
        let r = t[i + 2..].trim_start();
        let p = if let Some(q) = r.strip_prefix('"') { q.split('"').next()? } else { r.split_whitespace().next()? };
        Some(ooxml::word_fields::date_picture(&p.chars().take(100).collect::<String>()))
    };
    Some(match name.as_str() {
        "DATE" => LiveField::Date { picture: picture(), time: false },
        "TIME" => LiveField::Date { picture: picture(), time: true },
        "AUTHOR" => LiveField::Author,
        "TITLE" => LiveField::Title,
        "SUBJECT" => LiveField::Subject,
        "DOCPROPERTY" | "DOCVARIABLE" => {
            let n = ooxml::word_fields::words(t).into_iter().nth(1).filter(|n| !n.starts_with('\\'))?;
            let n = custom::name(&n);
            if n.is_empty() {
                return None;
            }
            if name == "DOCPROPERTY" { LiveField::Property(n) } else { LiveField::Variable { name: n, formatted: t.contains("\\#") || t.contains("\\@") } }
        }
        "STYLEREF" => LiveField::StyleRef(StyleRef::parse(t)?),
        "ADDIN" => LiveField::of_odf(t)?,
        // Without a format, or with one that is words, they are not here: `RunContent::PageNum`, `PageCount`.
        "PAGE" => LiveField::PageAt { after: 0, format: Some(page_format(t)?) },
        "NUMPAGES" => LiveField::PageTotal(page_format(t).filter(|f| *f != "decimal")?),
        "SECTIONPAGES" => LiveField::SectionPages(page_format(t).unwrap_or("decimal")),
        "FILENAME" => LiveField::FileName { path: t.split_whitespace().any(|s| s.eq_ignore_ascii_case("\\p")) },
        _ => return None,
    })
}

/// What a `SECTIONPAGES` has saved in a section of `n` pages. Nothing if it asks for something that is
/// not known here, as the number in words.
pub fn section_pages(instr: &str, n: u32) -> Option<String> {
    let Some(LiveField::SectionPages(format)) = parse(instr) else { return None };
    let w = ooxml::word_fields::words(instr);
    let known = |x: &str| page_format(instr).is_some() || ["mergeformat", "charformat", "upper", "lower", "firstcap", "caps"].iter().any(|k| x.eq_ignore_ascii_case(k));
    let more = w.iter().any(|x| x.starts_with("\\#")) || w.windows(2).any(|p| p[0] == "\\*" && !known(&p[1]));
    (!more).then(|| crate::numbering::number(n.into(), format))
}

/// The format a page number says it has, if it is one of the numbers that a page can have.
fn page_format(instr: &str) -> Option<&'static str> {
    ooxml::word_fields::number_switch(instr).filter(|f| matches!(*f, "decimal" | "upperRoman" | "lowerRoman" | "upperLetter" | "lowerLetter"))
}

/// The `\*` case switch of an instruction.
pub fn case_of(instr: &str) -> Option<char> {
    let mut it = instr.split_whitespace();
    while let Some(s) = it.next() {
        if s == "\\*" {
            match it.next()?.to_ascii_lowercase().as_str() {
                "upper" => return Some('U'),
                "lower" => return Some('L'),
                "firstcap" => return Some('F'),
                "caps" => return Some('C'),
                _ => {}
            }
        }
    }
    None
}

impl Field {
    /// The instruction of a page number with a format of its own.
    pub fn page_instruction(&self) -> Option<String> {
        match self.kind {
            LiveField::PageAt { after: 0, format: Some(f) } => Some(ooxml::word_fields::page_instruction("PAGE", f)),
            LiveField::PageTotal(f) => Some(ooxml::word_fields::page_instruction("NUMPAGES", f)),
            LiveField::SectionPages(f) => Some(ooxml::word_fields::page_instruction("SECTIONPAGES", f)),
            _ => None,
        }
    }
    /// What it shows when it is about the headings of the page, which are known on laying it out.
    pub fn of_heading(&self, text: &str) -> String {
        self.with_case(text.to_string())
    }
    /// What it shows now, in a language (`es-ES`) for the names of months and days.
    pub fn value(&self, d: &FieldData, language: &str) -> String {
        let or_cached = |s: &str| if s.trim().is_empty() { self.cached.clone() } else { s.to_string() };
        let s = match &self.kind {
            LiveField::Date { picture, time } => {
                now_as(&picture.clone().unwrap_or_else(|| default_picture(language, *time)), language)
            }
            LiveField::Author => or_cached(&d.author),
            LiveField::Title => or_cached(&d.title),
            LiveField::Subject => or_cached(&d.subject),
            LiveField::FileName { path } => match &d.path {
                Some(p) if *path => p.to_string(),
                Some(p) => p.rsplit(['/', '\\']).next().unwrap_or(p).to_string(),
                None => self.cached.clone(),
            },
            LiveField::StyleRef(_) | LiveField::PageAt { .. } | LiveField::PageTotal(_) | LiveField::SectionPages(_) | LiveField::Locked => return self.cached.clone(),
            LiveField::Property(n) => d.property(n, &self.cached, language).unwrap_or_else(|| self.cached.clone()),
            LiveField::Variable { name, formatted } => match custom::find(&d.custom.variables, name) {
                // Written in its format, which changing the value takes away.
                Some(v) if (*formatted || v.typed.is_some()) && !self.cached.trim().is_empty() => self.cached.clone(),
                Some(v) => v.value.clone(),
                None => self.cached.clone(),
            },
        };
        self.with_case(s)
    }
    fn with_case(&self, s: String) -> String {
        match self.case {
            Some('U') => s.to_uppercase(),
            Some('L') => s.to_lowercase(),
            Some('F') => {
                let mut c = s.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            }
            Some('C') => s.split(' ').map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
            }).collect::<Vec<_>>().join(" "),
            _ => s,
        }
    }
}

/// The names of months and days in a language, English where there are none.
fn names(language: &str) -> &'static Conventions {
    Regional::from_code(language).unwrap_or(Regional::EnUs).conventions()
}
/// How a date, or a time, is written with numbers in a language, as a Word's picture.
pub fn default_picture(language: &str, time: bool) -> String {
    let l = language.to_ascii_lowercase().replace('_', "-");
    match (Regional::from_code(&l), time) {
        (_, true) if l == "en-us" => "h:mm AM/PM".into(),
        (_, true) => "H:mm".into(),
        (_, false) if l == "en-us" => "M/d/yyyy".into(),
        (None | Some(Regional::EnUs), false) => "dd/MM/yyyy".into(),
        (Some(r), false) => r.conventions().short_date.replace('m', "M"),
    }
}

/// The forms a date is usually written in a language, as Word's pictures, the short one first.
pub fn date_pictures(language: &str) -> Vec<String> {
    // What Calc has quoted with `"` and its months in lower case.
    let word = |s: &str| s.replace('m', "M").replace('"', "'");
    let cv = names(language);
    let (short, long) = (word(cv.short_date), word(cv.long_date));
    let month_first = long.starts_with('M');
    let year_first = long.starts_with('y');
    let with_weekday = match cv.language {
        _ if year_first => format!("{long}, dddd"),
        Language::Fr | Language::It | Language::Nl => format!("dddd {long}"),
        _ => format!("dddd, {long}"),
    };
    let month_and_year = match cv.language {
        Language::Eu => "yyyy'(e)ko 'MMMM".into(),
        _ if long.contains("' de 'yyyy") => "MMMM' de 'yyyy".to_string(),
        _ => "MMMM yyyy".into(),
    };
    let abbreviated = if month_first { "MMM d, yyyy" } else if year_first { "yyyy MMM d" } else { "d MMM yyyy" };
    let time = if language.to_ascii_lowercase().replace('_', "-") == "en-us" { "h:mm AM/PM" } else { "H:mm" };
    let day_and_month = match &long {
        l if year_first => l.split_once("'M").map_or_else(|| "MMMM d".into(), |x| format!("M{}", x.1)),
        l => l.trim_end_matches('y').trim_end_matches(' ').trim_end_matches(',').trim_end_matches("' de '").to_string(),
    };
    let mut v: Vec<String> = vec![];
    for p in [short.clone(), short.replace("yyyy", "yy"), long, with_weekday, day_and_month, month_and_year, abbreviated.into(), "yyyy-MM-dd".into(), format!("{short} {time}")] {
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}
/// The date and time of now in one of those forms.
pub fn now_as(picture: &str, language: &str) -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |x| x.as_secs()) as i64;
    format_date(secs + ooxml::local_utc_offset(secs), picture, language)
}

/// Local seconds since 1970 as Word's date picture says: `d dd ddd dddd M MM MMM MMMM yy yyyy
/// h hh H HH m mm s ss am/pm AM/PM` and literal text between quotes.
pub fn format_date(local: i64, picture: &str, language: &str) -> String {
    let (days, r) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    let weekday = (days + 3).rem_euclid(7) as usize; // 1970-01-01 was a Thursday.
    let (hour, minute, second) = (r / 3600, r % 3600 / 60, r % 60);
    let cv = names(language);
    let month_name = |c: &[char], i: usize| cv.month_name((month - 1) as usize, has_day_number(c, i));
    let from_sunday = (weekday + 1) % 7;
    let ampm = picture.to_ascii_lowercase().contains("am/pm");
    let mut out = String::new();
    let c: Vec<char> = picture.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let mut n = 1;
        while i + n < c.len() && c[i + n] == ch {
            n += 1;
        }
        match ch {
            '\'' => {
                let end = c[i + 1..].iter().position(|x| *x == '\'').map_or(c.len(), |p| i + 1 + p);
                out.extend(&c[i + 1..end]);
                i = end + 1;
                continue;
            }
            'd' | 'D' => out.push_str(&match n {
                1 => day.to_string(),
                2 => format!("{day:02}"),
                3 => cv.days_short[from_sunday].to_string(),
                _ => cv.days[from_sunday].to_string(),
            }),
            'M' => {
                let m = match n {
                    1 => month.to_string(),
                    2 => format!("{month:02}"),
                    3 => cv.months_short[(month - 1) as usize].to_string(),
                    _ => month_name(&c, i).to_string(),
                };
                // «22 d'abril».
                if cv.language == Language::Ca && n > 3 && out.ends_with(" de ") && m.starts_with(['a', 'o']) {
                    out.truncate(out.len() - 2);
                    out.push('\'');
                }
                out.push_str(&m);
            }
            'y' | 'Y' => out.push_str(&if n <= 2 { format!("{:02}", year.rem_euclid(100)) } else { format!("{year:04}") }),
            'h' | 'H' => {
                let h = if ch == 'h' || ampm { (hour + 11) % 12 + 1 } else { hour };
                out.push_str(&if n == 1 { h.to_string() } else { format!("{h:02}") });
            }
            'm' => out.push_str(&if n == 1 { minute.to_string() } else { format!("{minute:02}") }),
            's' | 'S' => out.push_str(&if n == 1 { second.to_string() } else { format!("{second:02}") }),
            'a' | 'A' if c[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm") => {
                let pm = hour >= 12;
                let s = if pm { "PM" } else { "AM" };
                out.push_str(&if ch == 'a' { s.to_lowercase() } else { s.to_string() });
                i += 5;
                continue;
            }
            _ => out.extend(std::iter::repeat_n(ch, n)),
        }
        i += n;
    }
    out
}

/// Whether a picture has a day in numbers before `end` (`d` or `dd`, not a day's name).
fn has_day_number(c: &[char], end: usize) -> bool {
    let mut quoted = false;
    let mut run = 0;
    for x in c[..end].iter().chain(&[' ']) {
        if *x == '\'' {
            quoted = !quoted;
        }
        if !quoted && matches!(x, 'd' | 'D') {
            run += 1;
        } else if matches!(run, 1 | 2) {
            return true;
        } else {
            run = 0;
        }
    }
    false
}

/// Year, month and day to days since 1970, if there is such a day.
pub fn days(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(0..100_000).contains(&y) {
        return None;
    }
    let z = if m <= 2 { y - 1 } else { y };
    let era = z.div_euclid(400);
    let yoe = z - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let n = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (civil(n) == (y, m, d)).then_some(n)
}
/// Days since 1970 to year, month and day (Howard Hinnant's algorithm).
pub fn civil(d: i64) -> (i64, i64, i64) {
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (month <= 2) as i64, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instructions() {
        assert_eq!(parse(" DATE \\@ \"dd/MM/yyyy\" \\* MERGEFORMAT"), Some(LiveField::Date { picture: Some("dd/MM/yyyy".into()), time: false }));
        assert_eq!(parse("TIME"), Some(LiveField::Date { picture: None, time: true }));
        assert_eq!(parse("FILENAME \\p"), Some(LiveField::FileName { path: true }));
        assert_eq!(parse("filename"), Some(LiveField::FileName { path: false }));
        assert_eq!(parse("PAGE"), None);
        assert_eq!(parse("SAVEDATE"), None);
        assert_eq!(case_of("TITLE \\* Upper \\* MERGEFORMAT"), Some('U'));
    }
    #[test]
    fn an_escaped_letter_of_a_date_is_only_itself() {
        let of = |t: &str| if let Some(LiveField::Date { picture: Some(p), .. }) = parse(t) { format_date(0, &p, "es-ES") } else { panic!() };
        // LibreOffice writes the bars so.
        assert_eq!(of(r#" DATE \@"dd\/MM\/yyyy" "#), "01/01/1970");
        assert_eq!(of(r#"DATE \@ "yyyy\d\\M\""#), r"1970d\1");
    }
    #[test]
    fn dates() {
        // 18-12-2026 (a Friday) at 14:05:09.
        let t = 20_805 * 86_400 + 14 * 3600 + 5 * 60 + 9;
        assert_eq!(format_date(t, "dd/MM/yyyy", "es-ES"), "18/12/2026");
        assert_eq!(format_date(t, "dddd, d 'de' MMMM 'de' yyyy", "es-ES"), "viernes, 18 de diciembre de 2026");
        assert_eq!(format_date(t, "MMM d, yy", "en-US"), "Dec 18, 26");
        assert_eq!(format_date(t, "HH:mm:ss", "es"), "14:05:09");
        // Every language of the interface has its own names; in Polish they change after a day.
        assert_eq!(format_date(t, "dddd d MMMM yyyy", "fr-FR"), "vendredi 18 décembre 2026");
        assert_eq!(format_date(t, "dddd d MMMM", "nl-NL"), "vrijdag 18 december");
        assert_eq!((format_date(t, "d MMMM", "pl-PL"), format_date(t, "dddd, MMMM", "pl-PL")), ("18 grudnia".into(), "piątek, grudzień".into()));
        assert_eq!(format_date(t, "MMMM", "ja-JP"), "December");
        assert_eq!((default_picture("de-DE", false), default_picture("en-US", false), default_picture("ja", false)), ("dd.MM.yyyy".into(), "M/d/yyyy".into(), "dd/MM/yyyy".into()));
        assert_eq!(format_date(t, "h:mm AM/PM", "en-US"), "2:05 PM");
    }
    #[test]
    fn the_usual_forms_of_a_date() {
        // 22-12-2026, a Tuesday, at 9:05.
        let t = 20_809 * 86_400 + 9 * 3600 + 5 * 60;
        let all = |l: &str| date_pictures(l).iter().map(|p| format_date(t, p, l)).collect::<Vec<_>>().join(" | ");
        assert_eq!(all("es-ES"), "22/12/2026 | 22/12/26 | 22 de diciembre de 2026 | martes, 22 de diciembre de 2026 | 22 de diciembre | diciembre de 2026 | 22 dic 2026 | 2026-12-22 | 22/12/2026 9:05");
        assert_eq!(all("en-US"), "12/22/2026 | 12/22/26 | December 22, 2026 | Tuesday, December 22, 2026 | December 22 | December 2026 | Dec 22, 2026 | 2026-12-22 | 12/22/2026 9:05 AM");
        assert_eq!(all("de-DE"), "22.12.2026 | 22.12.26 | 22. Dezember 2026 | Dienstag, 22. Dezember 2026 | 22. Dezember | Dezember 2026 | 22 Dez 2026 | 2026-12-22 | 22.12.2026 9:05");
        assert_eq!(all("fr-FR"), "22/12/2026 | 22/12/26 | 22 décembre 2026 | mardi 22 décembre 2026 | 22 décembre | décembre 2026 | 22 déc. 2026 | 2026-12-22 | 22/12/2026 9:05");
        assert_eq!(all("pl-PL"), "22.12.2026 | 22.12.26 | 22 grudnia 2026 | wtorek, 22 grudnia 2026 | 22 grudnia | grudzień 2026 | 22 gru 2026 | 2026-12-22 | 22.12.2026 9:05");
        assert_eq!(all("eu-ES"), "2026/12/22 | 26/12/22 | 2026(e)ko abenduaren 22(a) | 2026(e)ko abenduaren 22(a), asteartea | abenduaren 22(a) | 2026(e)ko abendua | 2026 abe. 22 | 2026-12-22 | 2026/12/22 9:05");
        let april = days(2026, 4, 3).unwrap() * 86_400;
        assert_eq!((format_date(april, "d' de 'MMMM' de 'yyyy", "ca-ES"), format_date(t, "d' de 'MMMM", "ca-ES")), ("3 d'abril de 2026".into(), "22 de desembre".into()));
    }
    #[test]
    fn days_there_and_back() {
        assert_eq!((days(1970, 1, 1), days(2026, 12, 21), days(2024, 2, 29), days(2023, 2, 29)), (Some(0), Some(20_808), Some(19_782), None));
    }
    #[test]
    fn values() {
        let d = FieldData { title: "Informe".into(), path: Some("/home/a/carta.docx".into()), ..Default::default() };
        let f = |kind, case| Field { kind, cached: "viejo".into(), case };
        assert_eq!(f(LiveField::Title, Some('U')).value(&d, "es"), "INFORME");
        assert_eq!(f(LiveField::Author, None).value(&d, "es"), "viejo");
        assert_eq!(f(LiveField::FileName { path: false }, None).value(&d, "es"), "carta.docx");
        assert_eq!(f(LiveField::FileName { path: true }, None).value(&d, "es"), "/home/a/carta.docx");
        assert_eq!(f(LiveField::FileName { path: true }, None).value(&FieldData::default(), "es"), "viejo");
    }
}
