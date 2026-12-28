//! What GitHub answers about the versions there are. It is data from outside: from it only come which
//! versions there are, and the text about them, which is shown as text. The addresses are written here.
use super::signed;
use super::version::Version;
use crate::mcp::json::Json;

/// An answer longer than this is not read.
pub const LONGEST: u64 = 8 << 20;
/// Those that are looked at: more than are asked for.
const MOST: usize = 100;
/// A title of the page of a version that starts like this says that what it corrects should not wait:
/// lost data or wrong results.
const URGENT: &str = "please update";
/// Of what is new, only the beginning.
const LINES: usize = 4;
const LETTERS: usize = 140;

/// A version that can be offered.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub version: Version,
    /// It, or one between the installed one and it, corrects lost data or wrong results.
    pub urgent: bool,
    /// How what is new begins, line by line, without marks.
    pub news: Vec<String>,
    /// What the package for this installation measures, if it can be put from here: it is there, and signed.
    pub size: Option<u64>,
    /// It would be put from here, but its package, or who signs it, is not there yet.
    pub waiting: bool,
}

/// Whether one is for whoever has the other: a newer one, and with a finished one only those that are finished.
pub fn suits(installed: &Version, v: &Version) -> bool {
    v > installed && (v.is_release() || !installed.is_release())
}
/// Its page.
pub fn page(v: &Version) -> String {
    format!("{}/releases/tag/v{v}", crate::support::REPOSITORY)
}

/// The newest one of an answer for whoever has `installed`; none if there is none newer. `file` says the
/// name of the package for this installation.
pub fn newest(answer: &[u8], installed: &Version, file: &dyn Fn(&Version) -> Option<String>) -> Result<Option<Found>, String> {
    const WRONG: &str = "La respuesta de GitHub no se entiende";
    if answer.len() as u64 > LONGEST {
        return Err(WRONG.into());
    }
    let j = Json::read(std::str::from_utf8(answer).map_err(|_| WRONG)?).map_err(|_| WRONG)?;
    let mut best: Option<Found> = None;
    let mut urgent = false;
    for r in j.list().ok_or(WRONG)?.iter().take(MOST) {
        let version = r.get("tag_name").str().and_then(|t| t.strip_prefix('v')).and_then(Version::read);
        // One that does not say that it is public, or whether it is finished, is not offered.
        let (Some(version), Some(false), Some(pre)) = (version, r.get("draft").bool(), r.get("prerelease").bool()) else { continue };
        if !suits(installed, &version) || pre && installed.is_release() {
            continue;
        }
        let body = r.get("body").str().unwrap_or("");
        urgent |= is_urgent(body);
        if best.as_ref().is_none_or(|b| version > b.version) {
            let (size, waiting) = match file(&version) {
                Some(f) => (package(r.get("assets"), &f), true),
                None => (None, false),
            };
            best = Some(Found { version, urgent: false, news: news(body), size, waiting: waiting && size.is_none() });
        }
    }
    Ok(best.map(|b| Found { urgent, ..b }))
}

/// What a file measures, if the signed list is there too.
fn package(files: &Json, name: &str) -> Option<u64> {
    let size = |n: &str| files.list()?.iter().take(MOST).find(|f| f.get("name").str() == Some(n) && f.get("state").str().is_none_or(|s| s == "uploaded")).and_then(|f| f.get("size").num());
    size(signed::LIST).and(size(signed::SIGNATURE))?;
    size(name).filter(|n| n.fract() == 0. && *n > 0. && *n <= super::install::LARGEST as f64).map(|n| n as u64)
}
fn title(l: &str) -> Option<&str> {
    let t = l.trim_start_matches('#');
    (t.len() < l.len() && t.starts_with(' ')).then(|| t.trim())
}
fn is_urgent(body: &str) -> bool {
    body.lines().filter_map(|l| title(l.trim())).any(|t| t.get(..URGENT.len()).is_some_and(|s| s.eq_ignore_ascii_case(URGENT)))
}
/// The first lines that say something, up to the downloads.
fn news(body: &str) -> Vec<String> {
    let mut v = vec![];
    for l in body.lines().map(str::trim).take(400) {
        match title(l) {
            Some("Downloads") => break,
            Some(_) => continue,
            None => {}
        }
        // Tables, pictures, rules and marks of HTML.
        if l.starts_with(['|', '<', '!']) || l.starts_with("---") || l.starts_with("```") {
            continue;
        }
        let s = plain(l);
        if s.chars().any(char::is_alphanumeric) {
            v.push(s);
        }
        if v.len() == LINES {
            break;
        }
    }
    v
}
/// A line without the marks of Markdown, nor letters that are not seen or that turn the others round.
fn plain(l: &str) -> String {
    let l = l.trim_start_matches(['>', ' ']);
    let l = ["- ", "* ", "+ "].iter().find_map(|p| l.strip_prefix(p)).unwrap_or(l);
    let mut o = String::new();
    let mut n = 0;
    let mut rest = l.chars();
    while let Some(c) = rest.next() {
        // Of `[text](address)`, the text.
        if c == ']' && rest.as_str().starts_with('(') {
            if let Some(end) = rest.as_str().find(')') {
                rest = rest.as_str()[end + 1..].chars();
                continue;
            }
        }
        if matches!(c, '*' | '`' | '[' | ']') || unseen(c) {
            continue;
        }
        if n == LETTERS {
            o.truncate(o.trim_end().len());
            o.push('…');
            break;
        }
        o.push(if c.is_whitespace() { ' ' } else { c });
        n += 1;
    }
    o.trim().into()
}
fn unseen(c: char) -> bool {
    c.is_control() && c != '\t' || matches!(c as u32, 0xad | 0x61c | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff | 0xfff9..=0xfffb | 0xe0000..=0xe0fff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::own(s).unwrap()
    }
    fn answer(list: &[(&str, bool, &str)]) -> Vec<u8> {
        let one = |(tag, pre, body): &(&str, bool, &str)| format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":{pre},"body":{},"assets":[{{"name":"x"}}]}}"#, Json::from(*body).text());
        format!("[{}]", list.iter().map(one).collect::<Vec<_>>().join(",")).into_bytes()
    }
    fn offered(list: &[(&str, bool, &str)], installed: &str) -> Option<String> {
        newest(&answer(list), &v(installed), &|_| None).unwrap().map(|f| f.version.to_string())
    }

    #[test]
    fn the_newest_for_what_is_installed() {
        let all = [("v0.9.0-alpha", true, ""), ("v0.10.0-beta", true, ""), ("v1.0.0", false, ""), ("v1.1.0-alpha", true, ""), ("nightly", true, ""), ("v../../x", false, ""), ("1.9.0", false, "")];
        assert_eq!(offered(&all, "0.9.0-alpha").as_deref(), Some("1.1.0-alpha"));
        assert_eq!(offered(&all[..2], "0.9.0-alpha").as_deref(), Some("0.10.0-beta"));
        assert_eq!(offered(&all, "1.1.0-alpha"), None);
        assert_eq!(offered(&all, "1.2.0-dev"), None);
        // With a finished one, only finished ones; also if it only says so beside its name.
        assert_eq!(offered(&all, "0.8.0").as_deref(), Some("1.0.0"));
        assert_eq!(offered(&all, "1.0.0"), None);
        assert_eq!(offered(&[("v2.0.0", true, "")], "1.0.0"), None);
        assert_eq!(offered(&[("v2.0.0", true, "")], "1.0.0-rc.1").as_deref(), Some("2.0.0"));
        assert_eq!(offered(&[], "1.0.0"), None);
    }
    #[test]
    fn drafts_and_what_is_not_understood() {
        for s in [r#"[{"tag_name":"v9.0.0","draft":true,"prerelease":false}]"#, r#"[{"tag_name":"v9.0.0"}]"#, r#"[{"tag_name":9,"draft":false,"prerelease":false},7,null,[]]"#, "[]"] {
            assert_eq!(newest(s.as_bytes(), &v("0.1.0"), &|_| None), Ok(None), "{s}");
        }
        for s in [&b"{\"message\":\"Moved Permanently\"}"[..], b"", b"<html>", b"[", b"\xff"] {
            assert!(newest(s, &v("0.1.0"), &|_| None).is_err());
        }
        assert!(newest(&vec![b' '; LONGEST as usize + 1], &v("0.1.0"), &|_| None).is_err());
    }
    #[test]
    fn one_that_should_not_wait() {
        let urgent = "All.\n\n### Please update if you use any of these\n- x";
        let f = |list: &[(&str, bool, &str)], i: &str| newest(&answer(list), &v(i), &|_| None).unwrap().unwrap().urgent;
        let all = [("v0.4.0", false, "x"), ("v0.3.0", false, urgent), ("v0.2.0", false, "please update")];
        assert!(f(&all, "0.1.0") && f(&all, "0.2.0"), "it is between both");
        assert!(!f(&all, "0.3.0"), "it is already there");
        assert!(!f(&all[2..], "0.1.0"), "only a title says so");
    }
    #[test]
    fn what_is_new_is_plain_text() {
        let body = "Whole **jobs**, as [people](https://example.org/a_(b)) do them.\r\n\n<!-- x -->\n![p](q)\n### New\n- `a` \u{202e}b\u{200b}\tc\n| t |\n---\n> q\n\n### Downloads\nno";
        assert_eq!(news(body), ["Whole jobs, as people) do them.", "a b c", "q"]);
        assert_eq!(news(&"line\n".repeat(50)).len(), LINES);
        let long = &news(&"é ".repeat(5000))[0];
        assert!(long.chars().count() <= LETTERS + 1 && long.ends_with("é…"), "{long}");
        assert_eq!(news("***\n\n- \n"), Vec::<String>::new());
    }
    #[test]
    fn its_page_is_ours() {
        assert_eq!(page(&v("1.0.0-rc.1")), "https://github.com/mixtoko/rustyoffice/releases/tag/v1.0.0-rc.1");
    }
    /// Only what is there whole, with who signs it.
    #[test]
    fn the_package_for_this_installation() {
        let all = [("SHA256SUMS", "9"), ("SHA256SUMS.sig", "70"), ("ro-9.0.0.tar.gz", "2000")];
        let found = |files: &[(&str, &str)]| {
            let l: Vec<String> = files.iter().map(|(n, s)| format!(r#"{{"name":"{n}","size":{s},"browser_download_url":"https://example.org/x"}}"#)).collect();
            let a = format!(r#"[{{"tag_name":"v9.0.0","draft":false,"prerelease":false,"assets":[{}]}}]"#, l.join(","));
            newest(a.as_bytes(), &v("1.0.0"), &|v| Some(format!("ro-{v}.tar.gz"))).unwrap().unwrap()
        };
        let size = |files: &[(&str, &str)]| {
            let f = found(files);
            assert_eq!(f.waiting, f.size.is_none(), "it is said that it is not there yet");
            f.size
        };
        assert_eq!(size(&all), Some(2000));
        for i in 0..3 {
            let mut some = all.to_vec();
            some.remove(i);
            assert_eq!(size(&some), None);
        }
        for n in ["0", "-1", "1.5", "1e30", "null", "\"7\""] {
            assert_eq!(size(&[all[0], all[1], (all[2].0, n)]), None, "{n}");
        }
        let f = newest(&answer(&[("v9.0.0", false, "")]), &v("1.0.0"), &|_| None).unwrap().unwrap();
        assert_eq!((f.size, f.waiting), (None, false), "it is not put from here");
    }
}
