//! Whether some XML that is going to be written as it came is one that any program reads: our reader
//! forgives much more than others do.

/// More attributes or more namespaces than this are of no real file.
const MOST: usize = 200;

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}
fn is_char(c: char) -> bool {
    !matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}
pub(crate) fn good_name(n: &str) -> bool {
    let ok = |p: &str| p.starts_with(|c: char| c.is_alphabetic() || c == '_') && p.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '·'));
    n.split_once(':').map_or_else(|| ok(n), |(a, b)| ok(a) && ok(b))
}
/// Some attributes of an element that are to be written as they came: once each, and with a name that
/// can be one.
pub(crate) fn attributes<'a>(a: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
    let mut v: Vec<(&str, &str)> = vec![];
    for x in a.take(MOST) {
        if x.0.is_ascii() && good_name(x.0) && v.iter().all(|y| y.0 != x.0) {
            v.push(x);
        }
    }
    v
}
/// Each `&` begins a reference to a character.
fn good_references(t: &str) -> bool {
    t.split('&').skip(1).all(|r| {
        let Some((e, _)) = r.split_once(';') else { return false };
        let n = match e.strip_prefix("#x") {
            Some(h) => u32::from_str_radix(h, 16).ok(),
            None => e.strip_prefix('#').and_then(|d| d.parse().ok()),
        };
        matches!(e, "amp" | "lt" | "gt" | "quot" | "apos") || n.and_then(char::from_u32).is_some_and(is_char)
    })
}

/// A whole document without comments, entities of its own nor instructions but the first one.
pub(crate) fn is_sound(x: &str) -> bool {
    read(x).is_some()
}
fn read(x: &str) -> Option<()> {
    let yes = |b: bool| b.then_some(());
    yes(x.chars().all(is_char))?;
    let mut rest = x.strip_prefix('\u{feff}').unwrap_or(x);
    if rest.starts_with("<?xml ") {
        rest = &rest[rest.find("?>")? + 2..];
    }
    // The names that are open, with how many prefixes there were before each one.
    let mut open: Vec<(&str, usize)> = vec![];
    let mut scope = vec!["xml"];
    let mut done = false;
    loop {
        let Some(i) = rest.find('<') else {
            return yes(done && rest.trim_matches(blank).is_empty());
        };
        let text = &rest[..i];
        yes(if open.is_empty() { text.trim_matches(blank).is_empty() } else { !text.contains("]]>") && good_references(text) })?;
        rest = &rest[i + 1..];
        if let Some(r) = rest.strip_prefix('/') {
            let (name, after) = r.split_once('>')?;
            let (n, before) = open.pop()?;
            yes(n == name.trim_end_matches(blank))?;
            scope.truncate(before);
            done = open.is_empty();
            rest = after;
            continue;
        }
        // One root only.
        yes(!done)?;
        let end = |c: char| blank(c) || matches!(c, '/' | '>' | '=' | '"' | '\'' | '<');
        let name = &rest[..rest.find(end)?];
        yes(good_name(name))?;
        rest = &rest[name.len()..];
        let mut attrs: Vec<(&str, &str)> = vec![];
        let empty = loop {
            let r = rest.trim_start_matches(blank);
            if let Some(r) = r.strip_prefix("/>") {
                rest = r;
                break true;
            }
            if let Some(r) = r.strip_prefix('>') {
                rest = r;
                break false;
            }
            let key = &r[..r.find(end)?];
            yes(r.len() < rest.len() && good_name(key) && attrs.len() < MOST && attrs.iter().all(|a| a.0 != key))?;
            let v = r[key.len()..].trim_start_matches(blank).strip_prefix('=')?.trim_start_matches(blank);
            let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (v, after) = v[1..].split_once(quote)?;
            yes(!v.contains('<') && good_references(v))?;
            attrs.push((key, v));
            rest = after;
        };
        let before = scope.len();
        for (k, v) in &attrs {
            if let Some(p) = k.strip_prefix("xmlns:") {
                yes(!v.is_empty())?;
                scope.push(p);
            }
        }
        yes(scope.len() < MOST)?;
        let known = |n: &str| n.split_once(':').is_none_or(|(p, _)| p == "xmlns" || scope.contains(&p));
        // The kind of a chart and a formula say whose they are too.
        let says = |k: &str, v: &str| !["class", "formula", "condition", "expression"].contains(&k.rsplit(':').next().unwrap_or(k)) || !v.split_once(':').is_some_and(|(p, _)| good_name(p)) || known(v);
        yes(known(name) && attrs.iter().all(|(k, v)| known(k) && says(k, v)))?;
        if empty {
            scope.truncate(before);
            done = open.is_empty();
        } else {
            open.push((name, before));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_sound;

    #[test]
    fn what_any_program_reads_and_what_it_does_not() {
        for x in [
            "<a/>",
            "<?xml version=\"1.0\"?>\n<a:b xmlns:a=\"u\" a:c='1 > \"2\"' d = \"&amp;&#10;&#x41;\"><a:d />t &lt; é</a:b >\n",
            "<a xmlns=\"u\"><b xmlns:c=\"v\"><c:d/></b><b xmlns:c=\"w\" class=\"c:bar\"/></a>",
            "<a class=\"12:30\" xml:space=\"preserve\"> </a>",
        ] {
            assert!(is_sound(x), "{x}");
        }
        for x in [
            "",
            "text",
            "<a>",
            "<a></b>",
            "</a>",
            "<a/><b/>",
            "<a/>t",
            "t<a/>",
            "<a><b></a></b>",
            "<a:b/>",
            "<a b:c=\"1\"/>",
            "<a xmlns:b=\"\"/>",
            "<a><b xmlns:c=\"v\"/><c:d/></a>",
            "<a b=\"1\" b=\"2\"/>",
            "<a b=\"1\"c=\"2\"/>",
            "<a b=1/>",
            "<a b/>",
            "<a b=\"<\"/>",
            "<a b=\"1/>",
            "<a>&</a>",
            "<a>&x;</a>",
            "<a>&#0;</a>",
            "<a>\u{1}</a>",
            "<a>]]></a>",
            "<1/>",
            "<a:b:c xmlns:a=\"u\"/>",
            "< a/>",
            "<a><!-- --></a>",
            "<a><?b c?></a>",
            "<!DOCTYPE a><a/>",
            "<a class=\"chart:bar\"/>",
        ] {
            assert!(!is_sound(x), "{x}");
        }
        let v = [("style:-a", "1"), ("style:a", "2"), ("style:a", "3"), ("a:b:c", "4"), ("ñ", "5"), ("b", "6"), ("", "7")];
        assert_eq!(super::attributes(v.into_iter()), [("style:a", "2"), ("b", "6")]);
        // Nor what would take long.
        let many: String = (0..500).map(|i| format!(" a{i}=\"\"")).collect();
        assert!(!is_sound(&format!("<a{many}/>")));
        let many: String = (0..500).map(|i| format!("<a xmlns:p{i}=\"u\">")).collect();
        assert!(!is_sound(&(many + &"</a>".repeat(500))));
    }
}
