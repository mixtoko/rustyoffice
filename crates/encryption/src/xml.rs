//! Just enough XML to read the attributes of the few elements the encryption descriptors
//! have (`keyData`, `p:encryptedKey`, `manifest:file-entry`...): no tree, no entities beyond
//! the five predefined ones.

/// One start tag: its local name (without prefix) and its attributes, also by local name.
pub struct Tag<'a> {
    pub name: &'a str,
    /// An end tag (`</x>`).
    pub closing: bool,
    pub attrs: Vec<(&'a str, String)>,
    /// Byte range of the whole tag in the source.
    pub span: (usize, usize),
    pub empty: bool,
}

impl Tag<'_> {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
}

fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Start and end tags in document order.
pub fn tags(xml: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut i = 0;
    std::iter::from_fn(move || loop {
        let start = i + xml.get(i..)?.find('<')?;
        let rest = &xml[start + 1..];
        if rest.starts_with('?') || rest.starts_with('!') {
            i = start + 1 + rest.find('>')? + 1;
            continue;
        }
        let end = start + 1 + rest.find('>')?;
        i = end + 1;
        let body = &xml[start + 1..end];
        let empty = body.ends_with('/');
        let body = body.trim_end_matches('/');
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let raw = &body[..name_end];
        let closing = raw.starts_with('/');
        let name = local(raw.trim_start_matches('/'));
        let mut attrs = vec![];
        let mut a = &body[name_end..];
        while let Some(eq) = a.find('=') {
            let key = local(a[..eq].trim());
            let after = a[eq + 1..].trim_start();
            let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
            let Some(close) = after[1..].find(q) else { break };
            attrs.push((key, unescape(&after[1..1 + close])));
            a = &after[1 + close + 1..];
        }
        return Some(Tag { name, closing, attrs, span: (start, end + 1), empty });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_attributes_by_local_name() {
        let x = r#"<?xml version="1.0"?><a:root x="1"><p:encryptedKey spinCount='100' saltValue="a&amp;b"/></a:root>"#;
        let t: Vec<Tag> = tags(x).collect();
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].name, "root");
        assert_eq!(t[1].name, "encryptedKey");
        assert!(t[1].empty);
        assert_eq!(t[1].get("spinCount"), Some("100"));
        assert_eq!(t[1].get("saltValue"), Some("a&b"));
        assert!(t[2].closing && t[2].name == "root");
        // Broken input ends the iteration instead of panicking.
        for k in 0..x.len() {
            if x.is_char_boundary(k) {
                let _ = tags(&x[..k]).count();
            }
        }
    }
}
