//! Canonical XML 1.0 (W3C, 2001) and Exclusive XML Canonicalization 1.0 (2002), with and
//! without comments.
//!
//! Two inputs: a whole document, canonicalized while it is read and written straight into the
//! hash (the parts of a package can be large), and an element of a parsed tree with everything
//! below it, which is what a same-document reference (`#id`) selects.
use ooxml::light_sort::LightSort as _;
use crate::xml::{Attr, Element, Event, Limits, Node, Ns, Parser, Start, XML_NS};
use crate::Error;
use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Method {
    pub exclusive: bool,
    pub comments: bool,
}

pub const C14N: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315";
pub const C14N_COMMENTS: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315#WithComments";
pub const EXC_C14N: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
pub const EXC_C14N_COMMENTS: &str = "http://www.w3.org/2001/10/xml-exc-c14n#WithComments";

impl Method {
    pub const INCLUSIVE: Method = Method { exclusive: false, comments: false };
    pub fn from_uri(u: &str) -> Option<Method> {
        Some(match u {
            C14N => Method { exclusive: false, comments: false },
            C14N_COMMENTS => Method { exclusive: false, comments: true },
            EXC_C14N => Method { exclusive: true, comments: false },
            EXC_C14N_COMMENTS => Method { exclusive: true, comments: true },
            _ => return None,
        })
    }
    pub fn uri(self) -> &'static str {
        match (self.exclusive, self.comments) {
            (false, false) => C14N,
            (false, true) => C14N_COMMENTS,
            (true, false) => EXC_C14N,
            (true, true) => EXC_C14N_COMMENTS,
        }
    }
}

fn text(out: &mut Vec<u8>, s: &str) {
    for c in s.bytes() {
        match c {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'\r' => out.extend_from_slice(b"&#xD;"),
            _ => out.push(c),
        }
    }
}

fn attr_value(out: &mut Vec<u8>, s: &str) {
    for c in s.bytes() {
        match c {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            b'\t' => out.extend_from_slice(b"&#x9;"),
            b'\n' => out.extend_from_slice(b"&#xA;"),
            b'\r' => out.extend_from_slice(b"&#xD;"),
            _ => out.push(c),
        }
    }
}

fn pi(out: &mut Vec<u8>, target: &str, data: &str) {
    out.extend_from_slice(b"<?");
    out.extend_from_slice(target.as_bytes());
    if !data.is_empty() {
        out.push(b' ');
        out.extend_from_slice(data.as_bytes());
    }
    out.extend_from_slice(b"?>");
}

fn comment(out: &mut Vec<u8>, c: &str) {
    out.extend_from_slice(b"<!--");
    out.extend_from_slice(c.as_bytes());
    out.extend_from_slice(b"-->");
}

/// The rendering of elements: which namespace declarations each output ancestor rendered.
struct Writer<'p> {
    m: Method,
    /// InclusiveNamespaces PrefixList of exclusive canonicalization ("" is #default).
    prefixes: &'p [String],
    rendered: Vec<(String, String)>,
    marks: Vec<usize>,
    names: Vec<String>,
}

impl<'p> Writer<'p> {
    fn new(m: Method, prefixes: &'p [String]) -> Writer<'p> {
        Writer { m, prefixes, rendered: vec![], marks: vec![], names: vec![] }
    }
    fn rendered(&self, p: &str) -> Option<&str> {
        self.rendered.iter().rev().find(|x| x.0 == p).map(|x| x.1.as_str())
    }
    /// `scope`: the URI bound to a prefix at this element. `all`: the namespaces in scope, for
    /// the apex of a subset in inclusive canonicalization; else only the element's own
    /// declarations are candidates. `inherited`: xml attributes to add to the apex.
    fn start(&mut self, out: &mut Vec<u8>, e: &Start, scope: &dyn Fn(&str) -> Option<Ns>, all: Option<&[(Ns, Ns)]>, inherited: &[Attr]) {
        let mut ns: Vec<(String, String)> = vec![];
        let consider = |p: &str, u: &str, ns: &mut Vec<(String, String)>| {
            if p == "xml" || ns.iter().any(|x| x.0 == p) {
                return;
            }
            let render = if u.is_empty() {
                // Only to undo a default namespace an output ancestor rendered.
                p.is_empty() && self.rendered("").is_some_and(|x| !x.is_empty())
            } else {
                self.rendered(p) != Some(u)
            };
            if render {
                ns.push((p.to_string(), u.to_string()));
            }
        };
        if self.m.exclusive {
            let mut used: Vec<&str> = vec![e.prefix()];
            for a in &e.attrs {
                let p = a.prefix();
                if !p.is_empty() {
                    used.push(p);
                }
            }
            for p in self.prefixes {
                used.push(p);
            }
            for p in used {
                if let Some(u) = scope(p) {
                    // A prefix of the list is rendered as in inclusive canonicalization.
                    consider(p, &u, &mut ns);
                }
            }
        } else {
            match all {
                Some(all) => all.iter().for_each(|(p, u)| consider(&**p, &**u, &mut ns)),
                None => e.decls.iter().for_each(|(p, u)| consider(p, u, &mut ns)),
            }
        }
        ns.light_sort();
        self.marks.push(self.rendered.len());
        self.rendered.extend(ns.iter().cloned());
        out.push(b'<');
        out.extend_from_slice(e.name.as_bytes());
        for (p, u) in &ns {
            if p.is_empty() {
                out.extend_from_slice(b" xmlns=\"");
            } else {
                out.extend_from_slice(b" xmlns:");
                out.extend_from_slice(p.as_bytes());
                out.extend_from_slice(b"=\"");
            }
            attr_value(out, u);
            out.push(b'"');
        }
        let mut attrs: Vec<&Attr> = e.attrs.iter().collect();
        if !self.m.exclusive {
            for a in inherited {
                if !attrs.iter().any(|x| x.ns == XML_NS && x.local() == a.local()) {
                    attrs.push(a);
                }
            }
        }
        attrs.light_sort_by(|a, b| (a.ns.as_str(), a.local()).cmp(&(b.ns.as_str(), b.local())));
        for a in attrs {
            out.push(b' ');
            out.extend_from_slice(a.name.as_bytes());
            out.extend_from_slice(b"=\"");
            attr_value(out, &a.value);
            out.push(b'"');
        }
        out.push(b'>');
        self.names.push(e.name.clone());
    }
    fn end(&mut self, out: &mut Vec<u8>) {
        if let Some(n) = self.names.pop() {
            out.extend_from_slice(b"</");
            out.extend_from_slice(n.as_bytes());
            out.push(b'>');
        }
        if let Some(m) = self.marks.pop() {
            self.rendered.truncate(m);
        }
    }
}

/// Canonicalizes a whole document while reading it, into `out`.
pub fn document(b: &[u8], m: Method, prefixes: &[String], out: &mut dyn Write) -> Result<(), Error> {
    let mut p = Parser::new(b, Limits::PART)?;
    let mut w = Writer::new(m, prefixes);
    let mut buf: Vec<u8> = Vec::with_capacity(64 << 10);
    let mut done_root = false;
    let io = |_| Error::Malformed("could not write".into());
    while let Some(e) = p.next()? {
        let outside = p.depth() == 0;
        match e {
            Event::Start(s) => {
                let scope = |x: &str| p.resolve_ns(x);
                w.start(&mut buf, &s, &scope, None, &[]);
            }
            Event::End => {
                w.end(&mut buf);
                if p.depth() == 0 {
                    done_root = true;
                }
            }
            Event::Text(t) => text(&mut buf, &t),
            Event::Pi(t, d) => {
                if outside && done_root {
                    buf.push(b'\n');
                }
                pi(&mut buf, &t, &d);
                if outside && !done_root {
                    buf.push(b'\n');
                }
            }
            Event::Comment(c) if m.comments => {
                if outside && done_root {
                    buf.push(b'\n');
                }
                comment(&mut buf, &c);
                if outside && !done_root {
                    buf.push(b'\n');
                }
            }
            Event::Comment(_) => {}
        }
        if buf.len() >= 60 << 10 {
            out.write_all(&buf).map_err(io)?;
            buf.clear();
        }
    }
    out.write_all(&buf).map_err(io)
}

/// Canonicalizes an element and its descendants, as the subset a same-document reference
/// selects. `comments` says whether comments are in the subset at all.
pub fn element(e: &Element, m: Method, prefixes: &[String], comments: bool) -> Vec<u8> {
    let mut out = vec![];
    let mut w = Writer::new(m, prefixes);
    let scope_of = |e: &Element| {
        let s = e.scope.clone();
        move |p: &str| -> Option<Ns> {
            if p == "xml" {
                return Some(Ns::from(XML_NS));
            }
            s.iter().find(|x| x.0 == p).map(|x| x.1.clone()).or(if p.is_empty() { Some(Ns::default()) } else { None })
        }
    };
    let apex_scope = scope_of(e);
    w.start(&mut out, &e.start, &apex_scope, Some(&e.scope), &e.inherited_xml);
    // Without recursion: the tree may be as deep as the parser allowed.
    let mut stack: Vec<std::slice::Iter<Node>> = vec![e.children.iter()];
    while let Some(it) = stack.last_mut() {
        match it.next() {
            None => {
                stack.pop();
                w.end(&mut out);
            }
            Some(Node::Element(c)) => {
                let s = scope_of(c);
                w.start(&mut out, &c.start, &s, None, &[]);
                stack.push(c.children.iter());
            }
            Some(Node::Text(t)) => text(&mut out, t),
            Some(Node::Pi(t, d)) => pi(&mut out, t, d),
            Some(Node::Comment(c)) => {
                if comments && m.comments {
                    comment(&mut out, c)
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    fn doc(s: &str, m: Method) -> String {
        let mut out = vec![];
        document(s.as_bytes(), m, &[], &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn w3c_examples() {
        // Canonical XML 1.0, 3.1 (PIs, comments, outside the root).
        let s = "<?xml version=\"1.0\"?>\n\n<?xml-stylesheet   href=\"doc.xsl\"\n   type=\"text/xsl\"   ?>\n\n<doc>Hello, world!<!-- Comment 1 --></doc>\n\n<?pi-without-data     ?>\n\n<!-- Comment 2 -->\n\n<!-- Comment 3 -->";
        assert_eq!(doc(s, Method::INCLUSIVE), "<?xml-stylesheet href=\"doc.xsl\"\n   type=\"text/xsl\"   ?>\n<doc>Hello, world!</doc>\n<?pi-without-data?>");
        assert_eq!(
            doc(s, Method { exclusive: false, comments: true }),
            "<?xml-stylesheet href=\"doc.xsl\"\n   type=\"text/xsl\"   ?>\n<doc>Hello, world!<!-- Comment 1 --></doc>\n<?pi-without-data?>\n<!-- Comment 2 -->\n<!-- Comment 3 -->"
        );
        // 3.3: start and end tags, namespaces and attributes.
        let s = r#"<doc>
   <e1   />
   <e2   ></e2>
   <e3   name = "elem3"   id="elem3"   />
   <e4   name="elem4"   id="elem4"   ></e4>
   <e5 a:attr="out" b:attr="sorted" attr2="all" attr="I'm"
      xmlns:b="http://www.ietf.org"
      xmlns:a="http://www.w3.org"
      xmlns="http://example.org"/>
   <e6 xmlns="" xmlns:a="http://www.w3.org">
      <e7 xmlns="http://www.ietf.org">
         <e8 xmlns="" xmlns:a="http://www.w3.org">
            <e9 xmlns="" xmlns:a="http://www.ietf.org"/>
         </e8>
      </e7>
   </e6>
</doc>"#;
        let want = r#"<doc>
   <e1></e1>
   <e2></e2>
   <e3 id="elem3" name="elem3"></e3>
   <e4 id="elem4" name="elem4"></e4>
   <e5 xmlns="http://example.org" xmlns:a="http://www.w3.org" xmlns:b="http://www.ietf.org" attr="I'm" attr2="all" b:attr="sorted" a:attr="out"></e5>
   <e6 xmlns:a="http://www.w3.org">
      <e7 xmlns="http://www.ietf.org">
         <e8 xmlns="">
            <e9 xmlns:a="http://www.ietf.org"></e9>
         </e8>
      </e7>
   </e6>
</doc>"#;
        assert_eq!(doc(s, Method::INCLUSIVE), want);
        // 3.4: character modifications.
        let s = "<doc>\r\n   <text>First line&#x0d;&#10;Second line</text>\r\n   <value>&#x32;</value>\r\n   <compute><![CDATA[value>\"0\" && value<\"10\" ?\"valid\":\"error\"]]></compute>\r\n   <compute expr='value>\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"'>valid</compute>\r\n   <norm attr=' &apos;   &#x20;&#13;&#xa;&#9;   &apos; '/>\r\n</doc>";
        let want = "<doc>\n   <text>First line&#xD;\nSecond line</text>\n   <value>2</value>\n   <compute>value&gt;\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"</compute>\n   <compute expr=\"value>&quot;0&quot; &amp;&amp; value&lt;&quot;10&quot; ?&quot;valid&quot;:&quot;error&quot;\">valid</compute>\n   <norm attr=\" '    &#xD;&#xA;&#x9;   ' \"></norm>\n</doc>";
        assert_eq!(doc(s, Method::INCLUSIVE), want);
    }

    #[test]
    fn subsets_carry_their_namespaces() {
        let d = Document::parse(br#"<a xmlns="urn:a" xmlns:x="urn:x" xmlns:y="urn:y" xml:lang="es"><b Id="1" x:k="v"><c xmlns:y="urn:y"/></b></a>"#, Limits::SIGNATURE).unwrap();
        let b = d.root.elements().next().unwrap();
        assert_eq!(
            String::from_utf8(element(b, Method::INCLUSIVE, &[], false)).unwrap(),
            r#"<b xmlns="urn:a" xmlns:x="urn:x" xmlns:y="urn:y" Id="1" xml:lang="es" x:k="v"><c></c></b>"#
        );
        assert_eq!(
            String::from_utf8(element(b, Method { exclusive: true, comments: false }, &[], false)).unwrap(),
            r#"<b xmlns="urn:a" xmlns:x="urn:x" Id="1" x:k="v"><c></c></b>"#
        );
        assert_eq!(
            String::from_utf8(element(b, Method { exclusive: true, comments: false }, &["y".into()], false)).unwrap(),
            r#"<b xmlns="urn:a" xmlns:x="urn:x" xmlns:y="urn:y" Id="1" x:k="v"><c></c></b>"#
        );
    }

    #[test]
    fn exclusive_example() {
        // Exclusive C14N, section 2.2: the unused namespace of the ancestor is left out.
        let d = Document::parse(br#"<n0:local xmlns:n0="foo:bar" xmlns:n3="ftp://example.org"><n1:elem2 xmlns:n1="http://example.net" xml:lang="en"><n3:stuff xmlns:n3="ftp://example.org"/></n1:elem2></n0:local>"#, Limits::SIGNATURE).unwrap();
        let e = d.root.elements().next().unwrap();
        assert_eq!(
            String::from_utf8(element(e, Method { exclusive: true, comments: false }, &[], false)).unwrap(),
            r#"<n1:elem2 xmlns:n1="http://example.net" xml:lang="en"><n3:stuff xmlns:n3="ftp://example.org"></n3:stuff></n1:elem2>"#
        );
        assert_eq!(
            String::from_utf8(element(e, Method::INCLUSIVE, &[], false)).unwrap(),
            r#"<n1:elem2 xmlns:n0="foo:bar" xmlns:n1="http://example.net" xmlns:n3="ftp://example.org" xml:lang="en"><n3:stuff></n3:stuff></n1:elem2>"#
        );
    }
}
