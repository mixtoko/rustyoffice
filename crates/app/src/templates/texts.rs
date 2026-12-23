//! The words of the built-in templates in the language of the interface, and what changes with the
//! country: paper, currency, dates and taxes. The texts are in `i18n/templates/<lang>.txt`, packed
//! by build.rs, and are only unpacked while a template is made.
use crate::lang::{self, Lang};
use ooxml::regional::{self, Conventions, Regional};

const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/templates.z"));
/// The languages in `PACKED`, in order.
const LANGS: &[&str] = include!(concat!(env!("OUT_DIR"), "/guide_langs.rs"));

pub(super) struct Texts {
    all: String,
    /// The language of the document, as `en-GB`.
    pub language: String,
    /// In the first country of the language: of each `A~B` in the texts, the first.
    home: bool,
    pub name: String,
    pub date: String,
    year: String,
}
impl Texts {
    pub fn new(name: String) -> Texts {
        let code = lang::lang().code();
        let all = lang::inflate(PACKED).unwrap_or_default();
        let all = LANGS.iter().position(|c| *c == code).and_then(|i| all.split('\0').nth(i)).unwrap_or_default().to_string();
        let language = language();
        let home = match lang::lang() {
            Lang::En => regional::selected() == Regional::EnUs,
            Lang::Es => regional::selected() != Regional::EsMx,
            _ => true,
        };
        Texts { all, home, name, date: long_date(&language), year: super::today().0.to_string(), language }
    }
    /// The lines of a section, with their gaps to be filled. None if this language lacks it.
    pub fn section(&self, name: &str) -> Option<Vec<&str>> {
        let mut l = self.all.lines().skip_while(|l| l.strip_prefix('=') != Some(name));
        l.next()?;
        Some(l.take_while(|l| !l.starts_with('=')).map(|l| l.split_once('~').map_or(l, |(a, b)| if self.home { a } else { b })).collect())
    }
    /// The texts of a sheet: always as many as asked for, so that each one has its name there.
    pub fn sheet<const N: usize>(&self, name: &str) -> [String; N] {
        let v = self.section(name).unwrap_or_default();
        debug_assert_eq!(v.len(), N, "{name}");
        std::array::from_fn(|i| v.get(i).map_or(String::new(), |t| self.fill(t)))
    }
    pub fn fill(&self, t: &str) -> String {
        // The name last, as it can be anything.
        t.replace("{date}", &self.date).replace("{year}", &self.year).replace("{name}", &self.name)
    }
    /// The names of months and days, and how dates are written, in the language of the document.
    pub fn words(&self) -> &'static Conventions {
        Regional::from_code(&self.language).unwrap_or(Regional::EnUs).conventions()
    }
}

/// The language of a new document written by the program: that of the interface, and of the
/// country of the texts of the user or of the numbers when they speak it.
pub fn language() -> String {
    let l = lang::lang();
    let texts = ooxml::text_language();
    let current = regional::current();
    if lang::supported(&texts) == Some(l) {
        texts.to_string()
    } else if lang::supported(current.code) == Some(l) {
        current.code.into()
    } else if l == Lang::En && current.day_first {
        // English in a country with another language: with its dates the same way round.
        "en-GB".into()
    } else {
        Regional::from_code(l.code()).unwrap_or(Regional::EnUs).conventions().code.into()
    }
}
/// Today, as it is written in full in a language.
pub(super) fn long_date(language: &str) -> String {
    let c = Regional::from_code(language).unwrap_or(Regional::EnUs).conventions();
    document::fields::now_as(&c.long_date.replace('m', "M").replace('"', "'"), language)
}

/// Whether the paper of the country is Letter and not A4.
pub(super) fn letter_paper() -> bool {
    matches!(regional::selected(), Regional::EnUs | Regional::EnCa | Regional::EsMx)
}
/// The format of amounts, with the currency of the country.
pub(super) fn currency() -> &'static str {
    regional::local_builtin(7, regional::selected()).unwrap_or("#,##0.00\\ \"€\"")
}
/// The format of the hours of the day.
pub(super) fn time() -> &'static str {
    match regional::selected() {
        Regional::EnUs | Regional::EnCa | Regional::EnAu | Regional::EnIn => "h:mm AM/PM",
        _ => "hh:mm",
    }
}
/// The usual rate of the tax on sales; none where each state or product has its own. With the
/// name it has in the countries where English does not call it VAT.
pub(super) fn sales_tax() -> (f64, Option<&'static str>) {
    let (rate, name) = match regional::selected() {
        Regional::EnUs => (0., Some("Sales tax")),
        Regional::EnCa => (0.05, Some("GST/HST")),
        Regional::EnAu => (0.1, Some("GST")),
        Regional::EnIn => (0.18, Some("GST")),
        Regional::PtBr => (0., None),
        Regional::EsMx => (0.16, None),
        Regional::DeDe => (0.19, None),
        Regional::EnGb | Regional::FrFr => (0.2, None),
        Regional::ItIt => (0.22, None),
        Regional::PtPt | Regional::PlPl => (0.23, None),
        Regional::EsEs | Regional::CaEs | Regional::GlEs | Regional::EuEs | Regional::NlNl => (0.21, None),
    };
    (rate, name.filter(|_| lang::lang() == Lang::En))
}
/// Whether professionals take the income tax off their invoices, as in Spain.
pub(super) fn withholding() -> bool {
    matches!(regional::selected(), Regional::EsEs | Regional::CaEs | Regional::GlEs | Regional::EuEs)
}
