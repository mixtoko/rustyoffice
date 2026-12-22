//! Text that depends on a condition: Word's `IF` field, with the merge fields it has inside, and
//! OpenDocument's `text:conditional-text`. Nothing is run: two texts are compared.
//!
//! The readers hand the instruction over as one text where each nested field goes between marks
//! (see `nested`), so what a field gives is never taken for part of the instruction.
use crate::word_fields::{parse_number, words};

/// Around a nested field, and between its instruction and what it shows. They are not characters.
const OPEN: char = '\u{FDD0}';
const CLOSE: char = '\u{FDD1}';
const MIDDLE: char = '\u{FDD2}';
/// Longest instruction read, nested fields included.
pub const MAX_INSTRUCTION: usize = 20_000;
/// Conditions inside others.
const MAX_DEPTH: usize = 8;
/// Pieces of a text.
const MAX_PARTS: usize = 200;
/// The instruction that keeps an OpenDocument condition that `IF` does not have.
const KEPT: &str = "RUSTYOFFICE.IF";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Op {
    #[default]
    Equal,
    Different,
    Greater,
    Less,
    AtLeast,
    AtMost,
}
impl Op {
    const ALL: [(Op, &'static str); 6] = [(Op::Equal, "="), (Op::Different, "<>"), (Op::AtLeast, ">="), (Op::AtMost, "<="), (Op::Greater, ">"), (Op::Less, "<")];
    fn word(self) -> &'static str {
        Self::ALL.iter().find(|x| x.0 == self).map_or("=", |x| x.1)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text(String),
    /// Another field, with what it shows.
    Field { instr: String, text: String },
    If(Box<Condition>),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Condition {
    pub left: Vec<Part>,
    pub op: Op,
    pub right: Vec<Part>,
    pub yes: Vec<Part>,
    pub no: Vec<Part>,
}
/// How a condition goes in a paragraph of Word.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Begin,
    Instruction(String),
    Separate,
    Text(String),
    End,
}

/// The text without the characters used as marks.
pub fn unmarked(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c, OPEN | CLOSE | MIDDLE)).collect()
}
/// A nested field, to be added to the instruction of the one it is in.
pub fn nested(instr: &str, text: &str) -> String {
    format!("{OPEN}{instr}{MIDDLE}{}{CLOSE}", unmarked(text))
}
/// An instruction without its nested fields.
pub fn without_nested(s: &str) -> String {
    let mut depth = 0usize;
    s.chars()
        .filter(|c| match *c {
            OPEN => {
                depth += 1;
                false
            }
            CLOSE => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect()
}

struct Reader<'a> {
    c: std::iter::Peekable<std::str::Chars<'a>>,
    depth: usize,
}
impl Reader<'_> {
    fn spaces(&mut self) {
        while self.c.next_if(|c| c.is_whitespace()).is_some() {}
    }
    /// What is between the marks of a nested field, whose opening one was read.
    fn field(&mut self) -> Part {
        let (mut instr, mut text) = (String::new(), String::new());
        let (mut open, mut shown) = (0usize, false);
        for c in self.c.by_ref() {
            match c {
                OPEN => open += 1,
                CLOSE if open == 0 => break,
                CLOSE => open -= 1,
                MIDDLE if open == 0 => {
                    shown = true;
                    continue;
                }
                _ => {}
            }
            if shown { text.push(c) } else { instr.push(c) }
        }
        match read(&instr, self.depth + 1) {
            Some(x) => Part::If(Box::new(x)),
            None => Part::Field { instr: without_nested(&instr), text: unmarked(&text) },
        }
    }
    /// One piece: quoted, or up to a space or (`stop`) an operator.
    fn piece(&mut self, stop: bool) -> Option<Vec<Part>> {
        self.spaces();
        let quoted = self.c.next_if(|c| matches!(c, '"' | '“' | '”')).is_some();
        let mut v: Vec<Part> = vec![];
        let mut t = String::new();
        let mut any = quoted;
        while let Some(c) = self.c.peek().copied() {
            if !quoted && (c.is_whitespace() || stop && matches!(c, '=' | '<' | '>')) {
                break;
            }
            self.c.next();
            any = true;
            match c {
                '"' | '”' if quoted => break,
                OPEN => {
                    if !t.is_empty() {
                        v.push(Part::Text(std::mem::take(&mut t)));
                    }
                    v.push(self.field());
                    if v.len() > MAX_PARTS {
                        return None;
                    }
                }
                '\\' if quoted && matches!(self.c.peek(), Some('"' | '\\')) => t.extend(self.c.next()),
                CLOSE | MIDDLE => {}
                c => t.push(c),
            }
        }
        if !t.is_empty() {
            v.push(Part::Text(t));
        }
        any.then_some(v)
    }
    fn op(&mut self) -> Option<Op> {
        self.spaces();
        let a = self.c.next_if(|c| matches!(c, '=' | '<' | '>'))?;
        let b = self.c.next_if(|c| matches!((a, c), ('=', '=') | ('<', '>' | '=') | ('>', '=')));
        Some(match (a, b) {
            ('=', _) => Op::Equal,
            ('<', Some('>')) => Op::Different,
            ('<', Some(_)) => Op::AtMost,
            ('<', None) => Op::Less,
            (_, Some(_)) => Op::AtLeast,
            _ => Op::Greater,
        })
    }
}
fn read(s: &str, depth: usize) -> Option<Condition> {
    let t = s.trim_start();
    if depth > MAX_DEPTH || t.len() > MAX_INSTRUCTION || !t.get(..2)?.eq_ignore_ascii_case("IF") || !t[2..].starts_with(|c: char| c.is_whitespace() || matches!(c, '"' | '“' | OPEN)) {
        return None;
    }
    let mut r = Reader { c: t[2..].chars().peekable(), depth };
    let left = r.piece(true)?;
    let op = r.op()?;
    let right = r.piece(false)?;
    // What is left are switches, such as `\* MERGEFORMAT`.
    let text = |r: &mut Reader| {
        r.spaces();
        if r.c.peek().is_none_or(|c| *c == '\\') { Some(vec![]) } else { r.piece(false) }
    };
    let yes = text(&mut r)?;
    let no = text(&mut r)?;
    Some(Condition { left, op, right, yes, no })
}
/// The condition of an `IF` instruction, with its nested fields between marks.
pub fn parse(instr: &str) -> Option<Condition> {
    read(instr, 0)
}

/// Whether a text matches another with `*` and `?`, as Word compares.
fn matches(s: &str, pattern: &str) -> bool {
    if !pattern.contains(['*', '?']) {
        return s == pattern;
    }
    let (s, p): (Vec<char>, Vec<char>) = (s.chars().collect(), pattern.chars().collect());
    let (mut i, mut j) = (0, 0);
    // Where the last `*` was, and how far it reached.
    let mut star: Option<(usize, usize)> = None;
    while i < s.len() {
        if j < p.len() && p[j] == '*' {
            star = Some((j, i));
            j += 1;
        } else if j < p.len() && (p[j] == '?' || p[j] == s[i]) {
            (i, j) = (i + 1, j + 1);
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            (i, j) = (b + 1, a + 1);
        } else {
            return false;
        }
    }
    p[j..].iter().all(|c| *c == '*')
}
/// Longest pattern with `*` compared as such, and longest text: beyond them, as it is.
const MAX_PATTERN: usize = 128;
const MAX_MATCHED: usize = 10_000;

fn escape_quoted(s: &str) -> String {
    unmarked(s).replace('\\', "\\\\").replace('"', "\\\"")
}

impl Condition {
    /// Every field inside, those of the nested conditions included.
    pub fn each_field(&self, f: &mut dyn FnMut(&str)) {
        for p in [&self.left, &self.right, &self.yes, &self.no].into_iter().flatten() {
            match p {
                Part::Text(_) => {}
                Part::Field { instr, .. } => f(instr),
                Part::If(c) => c.each_field(f),
            }
        }
    }
    /// Changes what the nested fields show.
    pub fn refresh(&mut self, value: &dyn Fn(&str) -> Option<String>) {
        for p in [&mut self.left, &mut self.right, &mut self.yes, &mut self.no].into_iter().flatten() {
            match p {
                Part::Text(_) => {}
                Part::Field { instr, text } => {
                    if let Some(v) = value(instr) {
                        *text = v;
                    }
                }
                Part::If(c) => c.refresh(value),
            }
        }
    }
    /// The text it gives. `value` says what a field gives; without an answer, what it showed.
    pub fn evaluate(&self, value: &dyn Fn(&str) -> Option<String>) -> String {
        let join = |v: &[Part]| -> String {
            v.iter()
                .map(|p| match p {
                    Part::Text(t) => t.clone(),
                    Part::Field { instr, text } => value(instr).unwrap_or_else(|| text.clone()),
                    Part::If(c) => c.evaluate(value),
                })
                .collect()
        };
        join(if self.op.holds(join(&self.left).trim(), join(&self.right).trim()) { &self.yes } else { &self.no })
    }
    /// The condition as the runs of a paragraph, showing `text`.
    pub fn marks(&self, text: &str) -> Vec<Mark> {
        let mut v = vec![];
        self.write(Some(text), &mut v);
        v
    }
    fn write(&self, text: Option<&str>, v: &mut Vec<Mark>) {
        fn put(v: &mut Vec<Mark>, s: &str) {
            match v.last_mut() {
                Some(Mark::Instruction(t)) => t.push_str(s),
                _ => v.push(Mark::Instruction(s.into())),
            }
        }
        fn parts(v: &mut Vec<Mark>, p: &[Part], bare: bool) {
            // A field on its own goes without quotes, as Word writes it.
            let quoted = !(bare && matches!(p, [Part::Field { .. }]));
            if quoted {
                put(v, "\"");
            }
            for x in p {
                match x {
                    Part::Text(t) => put(v, &escape_quoted(t)),
                    Part::Field { instr, text } => {
                        v.extend([Mark::Begin, Mark::Instruction(unmarked(instr)), Mark::Separate, Mark::Text(unmarked(text)), Mark::End]);
                    }
                    Part::If(c) => c.write(None, v),
                }
            }
            put(v, if quoted { "\" " } else { " " });
        }
        v.extend([Mark::Begin, Mark::Instruction(" IF ".into())]);
        parts(v, &self.left, true);
        put(v, self.op.word());
        put(v, " ");
        parts(v, &self.right, true);
        parts(v, &self.yes, false);
        parts(v, &self.no, false);
        if let Some(t) = text {
            v.extend([Mark::Separate, Mark::Text(unmarked(t))]);
        }
        v.push(Mark::End);
    }

    // ---------- OpenDocument ----------

    /// As `text:condition` and the two texts. `None` if OpenDocument cannot say it: fields in
    /// the texts, or conditions inside others.
    pub fn to_odf(&self, base: &str, table: &str) -> Option<[String; 3]> {
        let text = |v: &[Part]| match v {
            [] => Some(String::new()),
            [Part::Text(t)] => Some(t.clone()),
            _ => None,
        };
        let operand = |v: &[Part]| match v {
            [Part::Field { instr, .. }] => {
                let w = words(instr);
                let n = w.get(1).filter(|n| !n.contains([']', '[', '"']))?;
                match w[0].to_ascii_uppercase().as_str() {
                    "MERGEFIELD" => Some(format!("[{base}.{table}.{n}]")),
                    "DOCVARIABLE" if is_name(n) => Some(n.clone()),
                    _ => None,
                }
            }
            v => {
                let t = text(v)?;
                let number = t.parse::<f64>().is_ok_and(|n| n.is_finite() && n.to_string() == t);
                // There is no way to write a quote inside them.
                if number && !matches!(self.op, Op::Equal | Op::Different) { Some(t) } else { (!t.contains('"')).then(|| format!("\"{t}\"")) }
            }
        };
        let op = match self.op {
            Op::Equal => "==",
            Op::Different => "!=",
            o => o.word(),
        };
        Some([format!("ooow:{} {op} {}", operand(&self.left)?, operand(&self.right)?), text(&self.yes)?, text(&self.no)?])
    }
    /// From `text:condition` and the two texts. `table` is the start of the names of the
    /// columns of the data the document uses, `is_user` says which names are user fields.
    pub fn from_odf(condition: &str, yes: &str, no: &str, table: Option<&str>, is_user: &dyn Fn(&str) -> bool) -> Option<Condition> {
        if condition.len() > MAX_INSTRUCTION {
            return None;
        }
        let c = condition.trim();
        let c = c.split_once(':').filter(|x| !x.0.is_empty() && x.0.chars().all(|c| c.is_ascii_alphanumeric())).map_or(c, |x| x.1);
        let field = |name: String| {
            let instr = |k: &str| format!(" {k} \"{}\" ", escape_quoted(&name));
            if is_user(&name) {
                return Some(vec![Part::Field { instr: instr("DOCVARIABLE"), text: String::new() }]);
            }
            let column = table.and_then(|t| name.strip_prefix(t)?.strip_prefix('.')).or_else(|| name.splitn(3, '.').nth(2)).filter(|c| !c.is_empty())?;
            Some(vec![Part::Field { instr: crate::word_fields::merge_instruction(column), text: format!("«{column}»") }])
        };
        let operand = |s: &mut &str| {
            *s = s.trim_start();
            if let Some(r) = s.strip_prefix('[') {
                let (n, r) = r.split_once(']')?;
                *s = r;
                return field(n.to_string());
            }
            if let Some(r) = s.strip_prefix('"') {
                let (t, r) = r.split_once('"')?;
                *s = r;
                return Some(if t.is_empty() { vec![] } else { vec![Part::Text(t.into())] });
            }
            let n = s.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.'))).unwrap_or(s.len());
            let (t, r) = s.split_at(n);
            *s = r;
            match t {
                "" => None,
                t if t.parse::<f64>().is_ok() => Some(vec![Part::Text(t.into())]),
                t => field(t.to_string()),
            }
        };
        let mut s = c;
        let left = operand(&mut s)?;
        s = s.trim_start();
        let ops = [("==", Op::Equal), ("!=", Op::Different), ("<>", Op::Different), (">=", Op::AtLeast), ("<=", Op::AtMost), (">", Op::Greater), ("<", Op::Less), ("NEQ ", Op::Different), ("EQ ", Op::Equal), ("GEQ ", Op::AtLeast), ("LEQ ", Op::AtMost), ("G ", Op::Greater), ("L ", Op::Less)];
        let (op, rest) = ops.iter().find_map(|(t, o)| Some((*o, s.get(..t.len()).filter(|x| x.eq_ignore_ascii_case(t)).map(|_| &s[t.len()..])?)))?;
        s = rest;
        let right = operand(&mut s)?;
        let text = |t: &str| if t.is_empty() { vec![] } else { vec![Part::Text(t.into())] };
        s.trim().is_empty().then(|| Condition { left, op, right, yes: text(yes), no: text(no) })
    }
}
/// A name that LibreOffice takes for one field in a formula.
fn is_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_alphabetic()) && n.chars().all(|c| c.is_alphanumeric() || c == '_')
}
/// An OpenDocument condition that `IF` does not have, kept in a field Word does not touch.
pub fn keep(odf: &[String; 3]) -> String {
    let [a, b, c] = odf.each_ref().map(|s| escape_quoted(s));
    format!(" ADDIN {KEPT} \"{a}\" \"{b}\" \"{c}\" ")
}
pub fn kept(instr: &str) -> Option<[String; 3]> {
    if instr.len() > MAX_INSTRUCTION {
        return None;
    }
    let mut w = words(instr).into_iter();
    if !w.next()?.eq_ignore_ascii_case("ADDIN") || w.next()? != KEPT {
        return None;
    }
    Some([w.next()?, w.next()?, w.next()?])
}
impl Op {
    /// Numbers are compared as such, and the rest as they are written.
    fn holds(self, a: &str, b: &str) -> bool {
        let order = match (parse_number(a), parse_number(b)) {
            (Some(x), Some(y)) => x.partial_cmp(&y),
            _ if matches!(self, Op::Equal | Op::Different) => {
                let same = if b.len() <= MAX_PATTERN && a.len() <= MAX_MATCHED { matches(a, b) } else { a == b };
                return same == (self == Op::Equal);
            }
            _ => Some(a.cmp(b)),
        };
        use std::cmp::Ordering::*;
        match self {
            Op::Equal => order == Some(Equal),
            Op::Different => order != Some(Equal),
            Op::Greater => order == Some(Greater),
            Op::Less => order == Some(Less),
            Op::AtLeast => matches!(order, Some(Greater | Equal)),
            Op::AtMost => matches!(order, Some(Less | Equal)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: &str) -> String {
        nested(&format!(" MERGEFIELD {n} "), &format!("«{n}»"))
    }
    /// The instruction a reader would hand over for some marks.
    fn read_back(v: &[Mark]) -> String {
        let mut stack: Vec<(String, String, bool)> = vec![];
        for m in v {
            match m {
                Mark::Begin => stack.push(Default::default()),
                Mark::Instruction(s) => stack.last_mut().unwrap().0.push_str(s),
                Mark::Separate => stack.last_mut().unwrap().2 = true,
                Mark::Text(s) => stack.last_mut().unwrap().1.push_str(s),
                Mark::End => {
                    let (i, t, _) = stack.pop().unwrap();
                    match stack.last_mut() {
                        Some(o) => o.0.push_str(&nested(&i, &t)),
                        None => return i,
                    }
                }
            }
        }
        panic!()
    }
    fn with(c: &Condition, name: &str, v: &str) -> String {
        c.evaluate(&|i| (words(i).get(1).map(String::as_str) == Some(name)).then(|| v.to_string()))
    }

    #[test]
    fn letters_for_each_person() {
        let c = parse(&format!(" IF {} = \"M\" \"Estimado \\\"Sr.\\\"\" \"Estimada\" \\* MERGEFORMAT ", field("Sexo"))).unwrap();
        assert_eq!((with(&c, "Sexo", "M").as_str(), with(&c, "Sexo", "F").as_str(), with(&c, "Sexo", "").as_str()), ("Estimado \"Sr.\"", "Estimada", "Estimada"));
        assert_eq!(parse(&read_back(&c.marks("x"))), Some(c));
        // Without quotes, without spaces, without the last text, and a chain with a field in it.
        let c = parse(&format!("if {}>=18 adulto", field("Edad"))).unwrap();
        assert_eq!((with(&c, "Edad", "18").as_str(), with(&c, "Edad", "9").as_str(), with(&c, "Edad", "1.200,5").as_str()), ("adulto", "", "adulto"));
        let inner = format!(" IF {} = \"2\" \"dos\" \"otro {}\" ", field("N"), field("N"));
        let c = parse(&format!(" IF {} = \"1\" \"uno\" \"{}\" ", field("N"), nested(&inner, "x"))).unwrap();
        assert_eq!(["1", "2", "7"].map(|v| with(&c, "N", v)), ["uno", "dos", "otro 7"]);
        assert_eq!(parse(&read_back(&c.marks(""))), Some(c));
        // Word's wildcards, and an empty value.
        let c = parse(&format!("IF {} <> \"28*\" \"fuera\" \"Madrid\"", field("CP"))).unwrap();
        assert_eq!((with(&c, "CP", "28x01").as_str(), with(&c, "CP", "08001").as_str()), ("Madrid", "fuera"));
        assert!(matches("abcabd", "a*b?") && !matches("abc", "a*d") && matches("", "**"));
    }

    #[test]
    fn as_opendocument() {
        let c = parse(&format!("IF {} = \"M\" \"él\" \"ella\"", field("Sexo"))).unwrap();
        let odf = c.to_odf("Datos", "Hoja1").unwrap();
        assert_eq!(odf, ["ooow:[Datos.Hoja1.Sexo] == \"M\"", "él", "ella"]);
        let user = |n: &str| n == "Tono";
        let back = |s: &str| Condition::from_odf(s, "él", "ella", Some("Datos.Hoja1"), &user);
        assert_eq!(back(&odf[0]), Some(c));
        // A column with dots, the names of LibreOffice, user fields, and numbers.
        assert_eq!(with(&back("ooow:[Datos.Hoja1.Tel. fijo] EQ \"\"").unwrap(), "Tel. fijo", ""), "él");
        assert_eq!(with(&back("ooow:Otra.tabla.Edad GEQ 18").unwrap(), "Edad", "20"), "él");
        assert_eq!(with(&back("Tono==1").unwrap(), "Tono", "1"), "él");
        assert!(back("ooow:Tono == 1").unwrap().to_odf("", "").unwrap()[0].starts_with("ooow:Tono == \"1\""));
        for bad in ["", "ooow:", "ooow:TRUE", "ooow:Tono == 1 AND Tono == 2", "ooow:[a.b.c", "ooow:Raro == 1", "ooow:Tono == \"a", "ooow:\u{e9}", ":::"] {
            assert_eq!(back(bad), None, "{bad}");
        }
        // What there is no way to say is kept as it was.
        let odd = ["ooow:page == 1 AND \"a\\b\"".to_string(), "si \"x\"".into(), String::new()];
        assert_eq!(kept(&keep(&odd)), Some(odd));
        assert!(parse(&format!("IF {} = 1 \"a {}\" \"\"", field("N"), field("M"))).unwrap().to_odf("a", "b").is_none());
    }

    #[test]
    fn hostile_instructions() {
        for bad in ["IF", "IF ", "IF a", "IF a b c", "IFX = 1 2", "IF \"a", "IF a =", "é", "I", "IF \u{FDD0}", "IF \u{FDD1} = "] {
            assert!(parse(bad).is_none_or(|c| c.evaluate(&|_| None).len() < 10), "{bad}");
        }
        // One inside another, many times; and a lot of them side by side.
        let mut s = "IF 1 = 1 a b".to_string();
        for _ in 0..200 {
            s = format!("IF 1 = 1 \"{}\" b", nested(&s, "x"));
        }
        assert!(parse(&s).is_none_or(|c| c.evaluate(&|_| None).len() < 10_000));
        let s = format!("IF 1 = 1 \"{}\" b", nested("X", "x").repeat(5000));
        assert_eq!(parse(&s), None);
        assert_eq!(parse(&format!("IF 1 = 1 \"{}\"", "x".repeat(MAX_INSTRUCTION))), None);
        assert!(!matches(&"a".repeat(MAX_MATCHED), &("*a".repeat(60) + "b")));
    }
}
