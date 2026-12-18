//! Word field instructions shared by the document model and the ODF translation: index entries
//! (`XE`) and table formulas (`=SUM(ABOVE)`).

/// Main entry and sub-entry of an `XE` instruction (`XE "Fruit:Apple"`); `\:` is a literal colon.
pub fn parse_xe(instr: &str) -> Option<(String, String)> {
    let t = instr.trim_start();
    let (name, rest) = t.split_at(t.find(char::is_whitespace).unwrap_or(t.len()));
    if !name.eq_ignore_ascii_case("XE") {
        return None;
    }
    let rest = rest.trim_start();
    let body = match rest.strip_prefix('"').or_else(|| rest.strip_prefix('“')) {
        Some(r) => {
            // Up to the closing quote that is not escaped.
            let mut out = String::new();
            let mut it = r.chars();
            while let Some(c) = it.next() {
                match c {
                    '\\' => match it.next() {
                        Some('"') => out.push('"'),
                        Some(':') => out.push_str("\\:"),
                        Some(x) => {
                            out.push('\\');
                            out.push(x);
                        }
                        None => {}
                    },
                    '"' | '”' => break,
                    _ => out.push(c),
                }
            }
            out
        }
        None => rest.split_whitespace().next()?.to_string(),
    };
    let mut levels = vec![String::new()];
    let mut it = body.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' && it.peek() == Some(&':') {
            it.next();
            levels.last_mut()?.push(':');
        } else if c == ':' {
            levels.push(String::new());
        } else {
            levels.last_mut()?.push(c);
        }
    }
    let main = clean(&levels[0]);
    if main.is_empty() {
        return None;
    }
    let sub = clean(&levels[1..].join(", "));
    Some((main, sub))
}
pub fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(250).collect()
}
/// The `XE` instruction of an entry.
pub fn xe_instruction(main: &str, sub: &str) -> String {
    let esc = |s: &str| clean(s).replace('"', "").replace(':', "\\:");
    if clean(sub).is_empty() { format!("XE \"{}\"", esc(main)) } else { format!("XE \"{}:{}\"", esc(main), esc(sub)) }
}

