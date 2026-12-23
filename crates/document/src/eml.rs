//! E-mail drafts (`.eml`) of a mail merge, to be opened, looked over and sent from an e-mail
//! program. Nothing here sends anything.
//!
//! Addresses, subjects and names come from the data: they go out as plain ASCII, encoded when they
//! are not, and never with a line break that would start another header.
use crate::merge::Data;
use ooxml::key::base64;

/// Of a subject, a name or an address, in characters.
const MAX_TEXT: usize = 1000;
const MAX_ADDRESSES: usize = 50;

pub struct Attachment {
    /// With its extension.
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}
pub struct Draft<'a> {
    /// What `addresses` gives.
    pub to: &'a str,
    pub subject: &'a str,
    pub text: &'a str,
    /// The same text as a page.
    pub html: Option<&'a str>,
    pub attachment: Option<Attachment>,
}

/// In one line, without control characters nor those that turn the direction of the text, and cut.
fn one_line(s: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}');
    let s: String = s.chars().take(4 * MAX_TEXT).map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c }).filter(|c| !hidden(*c)).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}
/// Text for a header (RFC 2047): as it is if it is short and plain, or in encoded words, one per line.
fn header_text(s: &str) -> String {
    if s.len() <= 60 && s.bytes().all(|b| (32..127).contains(&b)) && !s.contains("=?") {
        return s.to_string();
    }
    let mut words: Vec<String> = vec![String::new()];
    for c in s.chars() {
        // 39 bytes are 52 letters: with its marks and the name of the header, less than 76.
        if words.last().is_some_and(|w| w.len() + c.len_utf8() > 39) {
            words.push(String::new());
        }
        if let Some(w) = words.last_mut() {
            w.push(c);
        }
    }
    words.iter().map(|w| format!("=?UTF-8?B?{}?=", base64(w.as_bytes()))).collect::<Vec<_>>().join("\r\n ")
}
/// The name of a person, before the address.
fn phrase(s: &str) -> String {
    if s.len() <= 60 && !s.contains("=?") && s.bytes().all(|b| (32..127).contains(&b)) {
        if s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b' ') {
            return s.to_string();
        }
        return format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    }
    header_text(s)
}
/// `person@place`, without quotes, comments nor letters that not every server takes.
fn is_address(s: &str) -> bool {
    let Some((who, place)) = s.split_once('@') else { return false };
    let atom = |a: &str| !a.is_empty() && a.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~".contains(&b));
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    who.len() <= 64 && place.len() <= 253 && who.split('.').all(atom) && place.contains('.') && place.split('.').all(label)
}
/// The value of `To:` for what a cell has: addresses separated by `;` or `,`, each on its own or as
/// `Name <address>`. Nothing if any of them is not one.
pub fn addresses(cell: &str) -> Option<String> {
    if cell.len() > 20_000 {
        return None;
    }
    // Separators inside quotes or angle brackets are not.
    let (mut parts, mut quoted, mut angle) = (vec![String::new()], false, false);
    for c in cell.chars() {
        match c {
            '"' => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            _ => {}
        }
        if matches!(c, ',' | ';' | '\n') && !quoted && !angle {
            parts.push(String::new());
        } else if let Some(p) = parts.last_mut() {
            p.push(c);
        }
    }
    // «Surname, Name <address>» without quotes, as Outlook copies it: what goes before is of the name.
    for i in 1..parts.len() {
        let before = parts[i - 1].trim();
        if !before.is_empty() && !before.contains(['@', '<', '"']) && parts[i].contains('<') {
            parts[i] = format!("{before}, {}", parts[i].trim());
            parts[i - 1].clear();
        }
    }
    let mut v = vec![];
    for p in parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let (name, a) = match p.strip_suffix('>').and_then(|p| p.rsplit_once('<')) {
            Some((n, a)) => (one_line(n.trim().trim_matches('"')), a.trim()),
            None => (String::new(), p),
        };
        let a = a.strip_prefix("mailto:").unwrap_or(a);
        if !is_address(a) || v.len() == MAX_ADDRESSES {
            return None;
        }
        v.push(if name.is_empty() { a.to_string() } else { format!("{} <{a}>", phrase(&name)) });
    }
    (!v.is_empty()).then(|| v.join(",\r\n "))
}

/// Text with fields between `«»`, already looked for in the data.
pub struct Pattern(Vec<(String, Option<usize>)>);
impl Pattern {
    pub fn new(s: &str, d: &Data) -> Result<Pattern, String> {
        let mut v = vec![];
        let mut r = s;
        while let Some((before, x)) = r.split_once('«') {
            let Some((n, after)) = x.split_once('»') else { break };
            let col = d.column(n).ok_or_else(|| format!("los datos no tienen ningún campo «{}»", n.chars().take(60).collect::<String>()))?;
            v.push((before.to_string(), Some(col)));
            if v.len() > 200 {
                return Err("hay demasiados campos".into());
            }
            r = after;
        }
        v.push((r.to_string(), None));
        Ok(Pattern(v))
    }
    /// With the data of a record.
    pub fn with(&self, d: &Data, row: usize) -> String {
        let mut o = String::new();
        for (s, col) in &self.0 {
            o.push_str(s);
            o.push_str(col.map_or("", |c| d.cell(row, c)));
        }
        o
    }
}

/// The name of an attachment, which can be saved in any system.
fn file_name(s: &str) -> String {
    let s: String = one_line(s).chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
    // The extension stays even if the name is cut.
    let (base, ext) = s.rsplit_once('.').unwrap_or((&s, ""));
    let base: String = base.trim_matches(['.', ' ']).chars().take(100).collect();
    let base = if base.is_empty() { "document".to_string() } else { base };
    if ext.is_empty() { base } else { format!("{base}.{ext}") }
}
/// The parameters with the name of a file (RFC 2231), and a plain one for old programs.
fn file_parameters(name: &str) -> String {
    let plain: String = name.chars().map(|c| if (' '..='~').contains(&c) && c != '%' { c } else { '_' }).collect();
    let mut o = format!(";\r\n filename=\"{plain}\"");
    if plain == name {
        return o;
    }
    let mut lines = vec!["UTF-8''".to_string()];
    for b in name.bytes() {
        if lines.last().is_some_and(|l| l.len() > 60) {
            lines.push(String::new());
        }
        if let Some(l) = lines.last_mut() {
            if b.is_ascii_alphanumeric() || b"-._".contains(&b) {
                l.push(b as char);
            } else {
                *l += &format!("%{b:02X}");
            }
        }
    }
    if let [one] = &lines[..] {
        o += &format!(";\r\n filename*={one}");
    } else {
        lines.iter().enumerate().for_each(|(i, l)| o += &format!(";\r\n filename*{i}*={l}"));
    }
    o
}
fn body(o: &mut String, b: &[u8]) {
    o.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    // 57 bytes are the 76 letters of a line.
    for l in b.chunks(57) {
        o.push_str(&base64(l));
        o.push_str("\r\n");
    }
}
fn text_part(o: &mut String, d: &Draft) {
    // As text lines end in e-mail.
    let lines = |s: &str| s.replace("\r\n", "\n").replace('\n', "\r\n");
    let Some(h) = d.html else {
        o.push_str("Content-Type: text/plain; charset=utf-8\r\n");
        return body(o, lines(d.text).as_bytes());
    };
    o.push_str("Content-Type: multipart/alternative; boundary=\"=_text\"\r\n\r\n");
    for (kind, s) in [("plain", d.text), ("html", h)] {
        *o += &format!("--=_text\r\nContent-Type: text/{kind}; charset=utf-8\r\n");
        body(o, lines(s).as_bytes());
    }
    o.push_str("--=_text--\r\n");
}
impl Draft<'_> {
    /// The whole file. `X-Unsent` opens it as a message to write, in the programs that know it.
    pub fn write(&self) -> Vec<u8> {
        let mut o = format!("X-Unsent: 1\r\nTo: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\n", self.to, header_text(&one_line(self.subject)));
        // The lines of the parts are base64: they cannot have the `_` of the boundaries.
        match &self.attachment {
            None => text_part(&mut o, self),
            Some(a) => {
                o.push_str("Content-Type: multipart/mixed; boundary=\"=_all\"\r\n\r\n--=_all\r\n");
                text_part(&mut o, self);
                o += &format!("--=_all\r\nContent-Type: {}\r\nContent-Disposition: attachment{}\r\n", a.mime, file_parameters(&file_name(&a.name)));
                body(&mut o, &a.bytes);
                o.push_str("--=_all--\r\n");
            }
        }
        o.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The headers up to the first empty line, unfolded.
    fn headers(b: &[u8]) -> Vec<String> {
        let s = std::str::from_utf8(b).unwrap();
        s.split_once("\r\n\r\n").unwrap().0.replace("\r\n ", " ").split("\r\n").map(String::from).collect()
    }
    fn decoded(s: &str) -> String {
        s.split(' ').map(|w| String::from_utf8(ooxml::key::from_base64(w.strip_prefix("=?UTF-8?B?").unwrap().strip_suffix("?=").unwrap()).unwrap()).unwrap()).collect()
    }
    fn draft<'a>(to: &'a str, subject: &'a str) -> Draft<'a> {
        Draft { to, subject, text: "Hi\nthere", html: None, attachment: None }
    }

    #[test]
    fn no_header_can_be_slipped_in() {
        for bad in ["a@b.org\r\nBcc: c@d.org", "a@b.org\nBcc: c@d.org", "a@b.org\rBcc: x", "a@b", "@b.org", "a b@c.org", "a@b..org", "añ@b.org", "<a@b.org", "a@b.org>", "x <a@b.org> y", "", "a@-b.org", "\"a@b.org"] {
            let r = addresses(bad);
            assert!(r.as_ref().is_none_or(|r| !r.contains("Bcc")), "{bad:?} {r:?}");
        }
        assert_eq!(addresses("a@b.org\nBcc: c@d.org"), None);
        // A name with line breaks stays in its line.
        let to = addresses("\"Ann\r\nBcc: x@y.org\" <a@b.org>").unwrap();
        assert_eq!(to, "\"Ann Bcc: x@y.org\" <a@b.org>");
        let b = draft(&to, "Hello\r\nBcc: x@y.org\r\n\r\nbody\u{85}\u{2028}\0z").write();
        let h = headers(&b);
        assert_eq!(h.len(), 6, "{h:?}");
        assert_eq!(h[..3], ["X-Unsent: 1".to_string(), "To: \"Ann Bcc: x@y.org\" <a@b.org>".into(), "Subject: Hello Bcc: x@y.org body z".into()]);
    }

    #[test]
    fn letters_of_any_kind() {
        assert_eq!(addresses("a@b.org; Ann Lee <ann@b.org>,mailto:c@d.org").unwrap(), "a@b.org,\r\n Ann Lee <ann@b.org>,\r\n c@d.org");
        let to = addresses("José Núñez <j@b.org>").unwrap();
        assert_eq!(decoded(to.strip_suffix(" <j@b.org>").unwrap()), "José Núñez");
        // As Outlook copies them.
        assert_eq!(addresses("Lee, Ann <ann@b.org>; Dr. Lee, Bo <bo@b.org>, c@d.org").unwrap(), "\"Lee, Ann\" <ann@b.org>,\r\n \"Dr. Lee, Bo\" <bo@b.org>,\r\n c@d.org");
        assert_eq!(addresses("Lee; c@d.org"), None);
        let subject = "Invitación a la reunión de octubre 🎉 日本語 ".repeat(5);
        let b = draft("a@b.org", &subject).write();
        assert!(b.is_ascii() && std::str::from_utf8(&b).unwrap().split("\r\n").all(|l| l.len() <= 76 && !l.contains(['\r', '\n'])));
        assert_eq!(decoded(headers(&b)[2].strip_prefix("Subject: ").unwrap()), subject.trim());
        // What looks encoded is not taken for it.
        assert_eq!(decoded(headers(&draft("a@b.org", "=?UTF-8?B?eA==?=").write())[2].strip_prefix("Subject: ").unwrap()), "=?UTF-8?B?eA==?=");
    }

    #[test]
    fn attachments() {
        let a = Attachment { name: "Carta de José/../\u{202E}fdp.pdf".into(), mime: "application/pdf", bytes: (0..200).collect() };
        let b = Draft { html: Some("<p>Hi</p>"), attachment: Some(a), ..draft("a@b.org", "x") }.write();
        let s = std::str::from_utf8(&b).unwrap();
        assert!(s.contains("filename=\"Carta de Jos__..") && s.contains("filename*=UTF-8''Carta%20de%20Jos%C3%A9_..") && !s.contains("%E2%80%AE"), "{s}");
        assert_eq!((s.matches("--=_all\r\n").count(), s.matches("--=_all--").count(), s.matches("--=_text\r\n").count()), (2, 1, 2));
        let last = s.split("--=_all\r\n").nth(2).unwrap().split_once("\r\n\r\n").unwrap().1.split("--=_all--").next().unwrap();
        assert_eq!(ooxml::key::from_base64(last).unwrap(), (0..200).collect::<Vec<u8>>());
        assert_eq!(file_name("..."), "document");
        assert!(file_parameters(&file_name(&format!("{}.pdf", "ñ".repeat(300)))).split("\r\n").all(|l| l.len() < 120));
    }

    #[test]
    fn fields_in_the_subject() {
        let d = Data::new_ones([vec!["Name".to_string(), "Last name".into()], vec!["Ann".into(), "Lee".into()]]);
        assert_eq!(Pattern::new("For «name» «Last_name»: «", &d).unwrap().with(&d, 0), "For Ann Lee: «");
        assert!(Pattern::new("«Other»", &d).is_err());
    }
}
