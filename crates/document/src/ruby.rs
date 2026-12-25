//! Phonetic guides: a small text over another one that says how it is read (`w:ruby`, `text:ruby`
//! and the `ruby` of a web page). The text under it is text like any other.
use crate::PropC;
pub use ooxml::ruby::{RubyAlign, LONGEST};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Ruby {
    /// Element it comes from: two that say the same are not one.
    pub id: u32,
    pub text: String,
    pub prop: Arc<PropC>,
    /// How far over the line of the text its own line is. Without it, right over the letters.
    pub raise: Option<f32>,
    pub align: RubyAlign,
}
impl Ruby {
    /// Those of two runs that are one after the other.
    pub fn same(a: Option<&Arc<Ruby>>, b: Option<&Arc<Ruby>>) -> bool {
        matches!((a, b), (Some(a), Some(b)) if a.id == b.id) || a.is_none() && b.is_none()
    }
    /// What goes in a web page before the text it is over, and after it. `size` is that of the text.
    pub fn html(&self, size: f32) -> (String, String) {
        HtmlRuby { size: Some(self.prop.size).filter(|s| (s - size / 2.).abs() > 0.3), ..HtmlRuby::from(self) }.write()
    }
}

/// The guide of a web page. Of the letters it only says their size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlRuby {
    /// Which one of the page it is.
    pub id: u32,
    pub text: String,
    pub align: Option<RubyAlign>,
    /// In points; without it, half that of the text.
    pub size: Option<f32>,
}
impl From<&Ruby> for HtmlRuby {
    fn from(r: &Ruby) -> Self {
        HtmlRuby { id: r.id, text: r.text.clone(), align: Some(r.align), size: Some(r.prop.size) }
    }
}
impl HtmlRuby {
    pub(crate) fn same(a: &Option<Arc<HtmlRuby>>, b: &Option<Arc<HtmlRuby>>) -> bool {
        a.as_ref().map(|r| r.id) == b.as_ref().map(|r| r.id)
    }
    pub(crate) fn write(&self) -> (String, String) {
        let align = self.align.map(|a| format!(" style=\"ruby-align:{}\"", a.css())).unwrap_or_default();
        let size = self.size.map(|s| format!(" style=\"font-size:{}pt\"", (s * 10.).round() / 10.)).unwrap_or_default();
        // The brackets are for those who do not know what it is.
        (format!("<ruby{align}>"), format!("<rp>(</rp><rt{size}>{}</rt><rp>)</rp></ruby>", crate::export::escape(&self.text)))
    }
    /// What goes in a DOCX before the runs it is over, in one, and after them.
    pub(crate) fn word(&self, base: f32) -> (String, &'static str) {
        let half = |v: f32| (v * 2.).round().clamp(2., 400.);
        let wide = self.text.chars().any(|c| c >= '\u{2E80}');
        let align = self.align.unwrap_or(if wide { RubyAlign::Spaces } else { RubyAlign::Center });
        let size = half(self.size.unwrap_or(base / 2.));
        (
            format!(
                "<w:ruby><w:rubyPr><w:rubyAlign w:val=\"{}\"/><w:hps w:val=\"{size}\"/><w:hpsRaise w:val=\"{1}\"/><w:hpsBaseText w:val=\"{1}\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt><w:r><w:rPr><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr><w:t xml:space=\"preserve\">{2}</w:t></w:r></w:rt><w:rubyBase>",
                align.word(),
                half(base),
                crate::export::escape(&self.text)
            ),
            "</w:rubyBase></w:ruby>",
        )
    }
}

#[derive(Default, PartialEq)]
enum At {
    #[default]
    Text,
    Guide,
    /// The brackets for who does not know what a guide is.
    Aside,
}
/// Reads the `ruby` of a web page. The text before each `rt` goes to the reader with `open`, whose
/// guide is only known when the `rt` ends: until then it has no text.
#[derive(Default)]
pub(crate) struct HtmlReader {
    pub open: Option<Arc<HtmlRuby>>,
    count: u32,
    at: At,
    text: String,
    align: Option<RubyAlign>,
    size: Option<f32>,
}
impl HtmlReader {
    fn begin(&mut self) {
        self.count += 1;
        self.open = Some(Arc::new(HtmlRuby { id: self.count, align: self.align, ..Default::default() }));
    }
    /// If the tag is one of these. `runs` are the last ones, from the end.
    pub fn on_tag<'a>(&mut self, n: &str, tag: &str, closes: bool, runs: impl Iterator<Item = &'a mut Option<Arc<HtmlRuby>>>) -> bool {
        if !matches!(n, "ruby" | "rt" | "rp" | "rb" | "rtc") {
            return false;
        }
        if n != "ruby" && self.open.is_none() {
            return true;
        }
        if self.at == At::Guide {
            self.end(runs);
        }
        self.at = At::Text;
        let style = || crate::html::attribute(tag, "style").unwrap_or_default().to_lowercase().replace(' ', "");
        let said = |st: &str, k: &str| st.split(';').filter_map(|p| p.split_once(':')).find(|p| p.0 == k).map(|p| p.1.to_string());
        match (n, closes) {
            ("ruby", false) => {
                self.align = said(&style(), "ruby-align").and_then(|a| RubyAlign::from_css(&a));
                self.begin();
            }
            ("ruby", true) => self.open = None,
            ("rt", false) => {
                self.at = At::Guide;
                self.size = said(&style(), "font-size").and_then(|s| s.strip_suffix("pt")?.parse().ok()).filter(|s| (1f32..=200.).contains(s));
            }
            ("rp", false) => self.at = At::Aside,
            _ => {}
        }
        true
    }
    fn end<'a>(&mut self, runs: impl Iterator<Item = &'a mut Option<Arc<HtmlRuby>>>) {
        let text = std::mem::take(&mut self.text).split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(open) = self.open.clone() else { return };
        if !text.is_empty() {
            let whole = Some(Arc::new(HtmlRuby { text, size: self.size, ..(*open).clone() }));
            runs.take_while(|r| r.as_ref().is_some_and(|r| r.id == open.id)).for_each(|r| *r = whole.clone());
        }
        self.begin();
    }
    /// The text of a guide is not text of the page.
    pub fn takes(&mut self, s: &str) -> bool {
        if self.at == At::Guide {
            let room = (LONGEST * 4).saturating_sub(self.text.len());
            self.text.extend(crate::html::unescape(s).chars().take(room));
        }
        self.at != At::Text
    }
    /// A paragraph ends: one that was not closed is over.
    pub fn leave(&mut self) {
        *self = HtmlReader { count: self.count, ..Default::default() };
    }
}
/// Without those that did not get to say anything.
pub(crate) fn known(r: &Option<Arc<HtmlRuby>>) -> Option<&Arc<HtmlRuby>> {
    r.as_ref().filter(|r| !r.text.is_empty())
}
