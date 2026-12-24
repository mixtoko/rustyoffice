//! `Sheet1.A1`, `$Sheet1.A1:B3` and `'My sheet'.A1`: a cell of another sheet as LibreOffice
//! writes it. Who types it so gets `Sheet1!A1`, as long as there is a sheet called that.
use crate::functions::{quote_sheet, ref_a1, tokens, Token};
use crate::Workbook;

impl Workbook {
    /// A formula as it was typed, with the books and the sheets it reads as this program writes
    /// them; `None` if it is so already.
    pub(crate) fn typed(&self, t: &str, open: &mut dyn FnMut(&str) -> Result<usize, String>) -> Result<Option<String>, String> {
        let near = self.books.typed(t, open)?;
        Ok(with_marks(self, near.as_deref().unwrap_or(t)).or(near))
    }
}

/// Whether it is a cell, or the letters of a column that is followed by another one.
fn is_place(t: &str, v: &[Token], next: usize) -> bool {
    let column = |t: &str| (1..=3).contains(&t.trim_start_matches('$').len()) && t.trim_start_matches('$').bytes().all(|c| c.is_ascii_alphabetic());
    ref_a1(t).is_some() || column(t) && v.get(next) == Some(&Token::Op(":")) && matches!(v.get(next + 1), Some(Token::Ident(t)) if column(t.rsplit('.').next().unwrap_or(t)))
}

/// A sheet and a cell of it that start at the token `i`: the sheet, the cell and how many tokens.
fn at<'a>(l: &Workbook, v: &[Token<'a>], i: usize) -> Option<(usize, &'a str, usize)> {
    let sheet = |t: &str| l.sheet_index(t);
    let (s, cell, n) = match v.get(i)? {
        // `'My sheet'.A1`, with a `$` before or not.
        Token::Ident(t) if *t == "$" || t.starts_with('\'') => {
            let k = i + (*t == "$") as usize;
            let (Some(Token::Ident(t)), Some(Token::Op(".")), Some(Token::Ident(c))) = (v.get(k), v.get(k + 1), v.get(k + 2)) else { return None };
            let t = t.strip_prefix('\'')?.strip_suffix('\'')?.replace("''", "'");
            (sheet(&t)?, *c, k + 3 - i)
        }
        Token::Ident(t) if !t.contains(['[', '!']) => {
            let (s, c) = t.rsplit_once('.')?;
            if l.defined(t) {
                return None;
            }
            (sheet(s).or_else(|| sheet(s.strip_prefix('$')?))?, c, 1)
        }
        // `2026.A1`
        Token::Num(t) => {
            let Some(Token::Ident(c)) = v.get(i + 1) else { return None };
            (sheet(t.strip_suffix('.')?)?, *c, 2)
        }
        _ => return None,
    };
    (is_place(cell, v, i + n) && v.get(i + n) != Some(&Token::Op("("))).then_some((s, cell, n))
}

fn with_marks(l: &Workbook, t: &str) -> Option<String> {
    if !t.contains('.') {
        return None;
    }
    let v = tokens(t);
    let (mut o, mut i, mut any) = (String::with_capacity(t.len() + 8), 0, false);
    while let Some(x) = v.get(i) {
        let Some((s, cell, n)) = at(l, &v, i) else {
            o.push_str(match x {
                Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Ident(t) | Token::Op(t) => t,
            });
            i += 1;
            continue;
        };
        any = true;
        i += n;
        let name = &l.sheets[s].name;
        // The other corner may say its sheet too: the same one, or the last of several.
        let other = (v.get(i) == Some(&Token::Op(":"))).then(|| at(l, &v, i + 1)).flatten();
        match other {
            Some((z, end, n)) => {
                o.push_str(&if z == s { quote_sheet(name) } else { quote_sheet(&format!("{name}:{}", l.sheets[z].name)) });
                o.extend(["!", cell, ":", end]);
                i += 1 + n;
            }
            None => {
                o.push_str(&quote_sheet(name));
                o.extend(["!", cell]);
            }
        }
    }
    any.then_some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    #[test]
    fn a_sheet_and_a_dot_is_that_sheet() {
        let b = crate::blank::template("Enero").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        for (i, n) in ["Mi hoja", "2026", "Luz"].iter().enumerate() {
            let k = e.add_sheet(&mut l, i).unwrap();
            e.rename(&mut l, k, n).unwrap();
        }
        let first = l.sheets[0].name.clone();
        e.write(&mut l, 0, vec![(0, 0, "7".into()), (1, 0, "8".into())]).unwrap();
        e.write(&mut l, 1, vec![(0, 0, "20".into())]).unwrap();
        e.write(&mut l, 2, vec![(0, 0, "300".into())]).unwrap();
        for (typed, file) in [
            (format!("={first}.A1"), format!("{first}!A1")),
            (format!("=${}.$A$1*2", first.to_lowercase()), format!("{first}!$A$1*2")),
            (format!("=SUM({first}.A1:A2)"), format!("SUM({first}!A1:A2)")),
            (format!("=SUM({first}.A1:{first}.A2)"), format!("SUM({first}!A1:A2)")),
            (format!("=SUM({first}.A:A)"), format!("SUM({first}!A:A)")),
            ("='Mi hoja'.A1".into(), "'Mi hoja'!A1".into()),
            ("=$'Mi hoja'.$A1+1".into(), "'Mi hoja'!$A1+1".into()),
            ("=2026.A1".into(), "'2026'!A1".into()),
            (format!("=SUM({first}.A1:'Mi hoja'.A1)"), format!("SUM('{first}:Mi hoja'!A1:A1)")),
            (format!("=\"{first}.A1\""), format!("\"{first}.A1\"")),
        ] {
            e.write(&mut l, 3, vec![(0, 0, typed.clone())]).unwrap();
            assert_eq!(l.sheets[3].formula(0, 0).as_deref().unwrap_or(""), file, "{typed}");
        }
        assert_eq!(with_marks(&l, "Nada.A1+1.5*Luz.X"), None);
    }
}
