//! The ranges of a sheet that can be written although it is protected (`protectedRanges`), some with a password of
//! their own. The passwords are kept as those of the sheets: only their hash (`Keys`).
use crate::dump::{insert, ORDER};
use crate::edit::{Editor, R};
use crate::key::{xlsx, Keys, MAX_SPINS};
use crate::{Range, Workbook};
use ooxml::light_sort::LightSort as _;
use ooxml::tree::Child;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::sync::Arc;

/// More ranges, or areas in one, are neither shown nor asked about.
const MOST: usize = 1000;
/// Attributes with a hash. Those of `Keys::attributes`.
const HASH: [&str; 5] = ["password", "algorithmName", "hashValue", "saltValue", "spinCount"];

#[derive(Clone, Debug, PartialEq)]
pub struct Allowed {
    pub name: String,
    pub areas: Vec<Range>,
    pub lock: Lock,
    /// Which one of the file it is: what is not understood of it stays.
    pub(crate) from: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Lock {
    None,
    Key(Keys),
    /// Only for some users of a network, which is not known here.
    Users,
}
impl Allowed {
    pub fn new(name: String, areas: Vec<Range>) -> Allowed {
        Allowed { name, areas, lock: Lock::None, from: None }
    }
    /// Asks for that password; an empty one, for none.
    pub fn set_key(&mut self, key: &str) {
        self.lock = if key.is_empty() { Lock::None } else { Lock::Key(Keys::new_items(key, false)) };
    }
}

pub(crate) fn read(n: &Node) -> Arc<[Allowed]> {
    let one = |(k, r): (usize, &Node)| {
        let attr = |k: &str| r.attr(k).map(String::from);
        let given = |k: &str| r.attr(k).is_some_and(|v| !v.is_empty());
        let lock = if given("securityDescriptor") || r.child("securityDescriptor").is_some() {
            Lock::Users
        } else if HASH[..3].iter().any(|k| given(k)) {
            // One that cannot be made out is not opened by any.
            Lock::Key(Keys::read(&attr, false))
        } else {
            Lock::None
        };
        let mut name = r.attr("name").unwrap_or("").to_string();
        ooxml::unescape(&mut name);
        Allowed { name, areas: r.attr("sqref").unwrap_or("").split_whitespace().take(MOST).filter_map(Range::read).collect(), lock, from: Some(k) }
    };
    n.all_items("protectedRange").enumerate().take(MOST).map(one).collect()
}

impl Workbook {
    /// Whether a password would let that cell of a protected sheet be written.
    pub fn asks_for_key(&self, i: usize, f: u32, c: u32) -> bool {
        self.sheets.get(i).is_some_and(|h| h.protected && h.allowed_ranges.iter().any(|a| matches!(a.lock, Lock::Key(_)) && a.areas.iter().any(|r| r.contains(f, c))) && !self.is_open(h, f, c))
    }
    /// Opens the ranges with that cell that have that password, until the workbook is closed or the sheet is
    /// protected again. The file does not change.
    pub fn open_range(&mut self, i: usize, f: u32, c: u32, key: &str) -> R<()> {
        let h = self.sheets.get(i).ok_or("No existe esa hoja")?;
        let (mut unknown, mut left_out) = (false, false);
        let mut open = vec![];
        // All of them together take no longer than what one alone can ask for, and those with the same salt go once.
        let mut left = MAX_SPINS;
        let mut known: HashMap<(String, Vec<u8>, u32), Option<Vec<u8>>> = HashMap::new();
        let mut spun = |a: &str, salt: &[u8], n: u32| {
            known.entry((a.into(), salt.into(), n)).or_insert_with(|| {
                if n <= MAX_SPINS && n > left {
                    left_out = true;
                    return None;
                }
                left -= n.min(left);
                xlsx(a, key, salt, n)
            }).clone()
        };
        let spins = |k: &Keys| k.xlsx.as_ref().map_or(0, |x| x.3);
        let mut locked: Vec<(&Allowed, &Keys)> = h.allowed_ranges.iter().filter_map(|a| if let Lock::Key(k) = &a.lock { Some((a, k)) } else { None }).filter(|x| x.0.areas.iter().any(|r| r.contains(f, c))).collect();
        // Those that take less, first.
        locked.light_sort_by_key(|x| spins(x.1));
        for (a, k) in locked {
            // Without a hash that is understood any would do.
            match k.any().then(|| k.opener_with(key, &mut spun)).flatten() {
                Some(true) => open.extend(a.areas.iter().copied()),
                Some(false) => {}
                None => unknown = true,
            }
        }
        if open.is_empty() {
            return Err(if left_out {
                "Demasiados rangos de esta celda tienen contraseña: no se han probado todos"
            } else if unknown {
                "Esta protección usa un cifrado que RustyOffice no conoce: quítala en Excel o Calc"
            } else {
                "La contraseña no es correcta"
            }
            .into());
        }
        Arc::make_mut(&mut self.sheets[i]).open_ranges.extend(open);
        Ok(())
    }
}

impl Editor {
    /// Leaves those ranges, in that order. Only while the sheet is not protected.
    pub fn set_allowed_ranges(&mut self, l: &mut Workbook, i: usize, v: Vec<Allowed>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.protected {
            return Err("La hoja está protegida".into());
        }
        if v.len() > MOST || v.iter().any(|a| a.areas.len() > MOST) {
            return Err("Son demasiados rangos".into());
        }
        for (k, a) in v.iter().enumerate() {
            let n = a.name.to_lowercase();
            if n.trim().is_empty() || n.chars().count() > 255 || n.contains(char::is_control) {
                return Err("Ese nombre no vale".into());
            }
            if v[..k].iter().any(|b| b.name.to_lowercase() == n) {
                return Err("Ya hay un rango con ese nombre".into());
            }
            if a.areas.is_empty() {
                return Err("Escribe un rango, como A1:C10".into());
            }
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.edit_sheet(l, i, |a, pre| {
                let at = a.root.children.iter().position(|c| matches!(c, Child::E(e) if e.is("protectedRanges")));
                let old = at.map(|k| a.root.children.remove(k));
                let was: Vec<_> = match &old {
                    Some(Child::E(e)) => e.elems().filter(|e| e.is("protectedRange")).cloned().collect(),
                    _ => vec![],
                };
                let mut list = a.new(&format!("{pre}protectedRanges"));
                for x in &v {
                    let mut e = x.from.and_then(|k| was.get(k)).cloned().unwrap_or_else(|| a.new(&format!("{pre}protectedRange")));
                    if x.lock != Lock::Users {
                        HASH.iter().for_each(|k| e.remove_attr(k));
                    }
                    if let Lock::Key(k) = &x.lock {
                        k.attributes(false).iter().for_each(|(k, v)| e.set_attr(k, v));
                    }
                    e.set_attr("sqref", &x.areas.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" "));
                    e.set_attr("name", &x.name);
                    list.children.push(Child::E(e));
                }
                // Those that are more than were read stay as they are.
                list.children.extend(was.into_iter().skip(MOST).map(Child::E));
                if !list.children.is_empty() {
                    insert(&mut a.root, list, ORDER);
                }
            })?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.allowed_ranges = v.into_iter().enumerate().map(|(k, a)| Allowed { from: Some(k), ..a }).collect();
            h.close_ranges();
            Ok(())
        })
    }
}
impl crate::Sheet {
    /// Only what asks for nothing is open.
    pub(crate) fn close_ranges(&mut self) {
        self.open_ranges = self.allowed_ranges.iter().filter(|a| a.lock == Lock::None).flat_map(|a| a.areas.iter().copied()).take(MOST).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protection::Permissions;

    fn r(s: &str) -> Vec<Range> {
        s.split(' ').map(|r| Range::read(r).unwrap()).collect()
    }
    fn part(e: &mut Editor, l: &Workbook) -> (Vec<u8>, String) {
        let b = e.bytes(l).unwrap();
        let x = String::from_utf8(ooxml::Package::from_bytes(b.clone()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        (b, x)
    }
    fn open(b: Vec<u8>) -> (Workbook, Editor) {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
    }
    fn write(e: &mut Editor, l: &mut Workbook, f: u32, c: u32) -> bool {
        e.write(l, 0, vec![(f, c, "x".into())]).is_ok()
    }

    #[test]
    fn made_saved_and_opened() {
        let (mut l, mut e) = open(crate::blank::template("H").write().unwrap());
        let mut keyed = Allowed::new("precios & más".into(), r("C1:C9"));
        keyed.set_key("clave");
        e.set_allowed_ranges(&mut l, 0, vec![Allowed::new("libre".into(), r("A1:A3 B7")), keyed]).unwrap();
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        let (b, x) = part(&mut e, &l);
        assert!(x.contains("<protectedRange sqref=\"A1:A3 B7\" name=\"libre\"/>") && x.contains("hashValue") && !x.contains("clave"), "{x}");
        let (mut l, mut e) = open(b);
        assert_eq!([(2, 0), (6, 1), (0, 1), (3, 2)].map(|(f, c)| write(&mut e, &mut l, f, c)), [true, true, false, false]);
        assert_eq!([(2, 0), (0, 1), (3, 2)].map(|(f, c)| l.asks_for_key(0, f, c)), [false, false, true]);
        assert!(l.open_range(0, 3, 2, "Clave").is_err() && l.open_range(0, 0, 1, "clave").is_err() && l.open_range(0, 3, 2, "").is_err());
        l.open_range(0, 3, 2, "clave").unwrap();
        assert!(write(&mut e, &mut l, 3, 2) && !write(&mut e, &mut l, 0, 1) && !l.asks_for_key(0, 3, 2));
        assert!(e.set_allowed_ranges(&mut l, 0, vec![]).is_err());
        // It is still closed in the file, and here once protected again.
        assert!(open(part(&mut e, &l).0).0.asks_for_key(0, 3, 2));
        e.unprotect_sheet(&mut l, 0, "").unwrap();
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        assert!(l.asks_for_key(0, 3, 2));
        e.unprotect_sheet(&mut l, 0, "").unwrap();
        // Rows above: they go with their cells.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 2).unwrap();
        assert_eq!(l.sheets[0].allowed_ranges[1].areas, r("C3:C11"));
        // The password is still the one it had if another thing changes, and nothing is left without ranges.
        let mut v = l.sheets[0].allowed_ranges.to_vec();
        (v[1].areas, v[1].name) = (r("D1"), "otro".into());
        e.set_allowed_ranges(&mut l, 0, v[1..].to_vec()).unwrap();
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        l.open_range(0, 0, 3, "clave").unwrap();
        e.unprotect_sheet(&mut l, 0, "").unwrap();
        e.set_allowed_ranges(&mut l, 0, vec![]).unwrap();
        assert!(!part(&mut e, &l).1.contains("protectedRange"));
        e.undo(&mut l, false).unwrap();
        assert!(part(&mut e, &l).1.contains("name=\"otro\""));
    }
    #[test]
    fn what_another_program_wrote_stays() {
        let mut q = crate::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let users = "securityDescriptor=\"O:WDG:WDD:(A;;CC;;;WD)\"";
        let x = format!("<sheetData/><protectedRanges><protectedRange sqref=\"A1\" name=\"a\" {users}/><protectedRange sqref=\"B1\" name=\"b\" algorithmName=\"RARO\" hashValue=\"AA==\"/><protectedRange sqref=\"C1\" name=\"c\" password=\"zz\"/></protectedRanges>");
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &x).into_bytes());
        let (mut l, mut e) = open(q.write().unwrap());
        let mut v = l.sheets[0].allowed_ranges.to_vec();
        assert_eq!(v[0].lock, Lock::Users);
        v[0].name = "nuevo".into();
        e.set_allowed_ranges(&mut l, 0, v).unwrap();
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        assert_eq!([0, 1, 2].map(|c| l.is_open(&l.sheets[0], 0, c)), [false; 3]);
        // Neither one with an unknown cipher nor one that is not a hash is opened by any.
        assert!([1, 2].iter().all(|c| ["", "x"].iter().all(|k| l.open_range(0, 0, *c, k).is_err())));
        let x = part(&mut e, &l).1;
        assert!(x.contains(users) && x.contains("name=\"nuevo\"") && x.contains("algorithmName=\"RARO\""), "{x}");
    }
    /// As many ranges with one cell as a file wants, each one with a password that takes long.
    #[test]
    fn many_passwords_in_a_cell() {
        let mut q = crate::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let slow = |k: usize| format!("<protectedRange sqref=\"A1\" name=\"r{k}\" algorithmName=\"SHA-1\" hashValue=\"AAAA\" saltValue=\"{}\" spinCount=\"500000\"/>", ooxml::key::base64(&k.to_le_bytes()));
        let many: String = (0..1000).map(slow).collect();
        let mut own = Allowed::new("own".into(), r("A1"));
        own.set_key("clave");
        let Lock::Key(k) = &own.lock else { panic!() };
        let attrs: String = k.attributes(false).iter().map(|(k, v)| format!(" {k}=\"{v}\"")).collect();
        let x = format!("<sheetData/><protectedRanges>{many}<protectedRange sqref=\"A1\" name=\"own\"{attrs}/></protectedRanges>");
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &x).into_bytes());
        let (mut l, mut e) = open(q.write().unwrap());
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        let t = testdir::CpuTimer::start();
        let wrong = l.open_range(0, 0, 0, "otra").unwrap_err();
        assert!(wrong.starts_with("Demasiados"), "{wrong}");
        // The one that takes less is tried, although it is behind all the others.
        l.open_range(0, 0, 0, "clave").unwrap();
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }
    #[test]
    fn names_and_areas() {
        let (mut l, mut e) = open(crate::blank::template("H").write().unwrap());
        let one = |n: &str, a: Vec<Range>| Allowed::new(n.into(), a);
        for v in [vec![one(" ", r("A1"))], vec![one("a", vec![])], vec![one("a", r("A1")), one("A", r("B1"))], vec![one("a\nb", r("A1"))]] {
            assert!(e.set_allowed_ranges(&mut l, 0, v).is_err());
        }
    }
}
