//! Outline: grouped rows and columns. Excel says the level of each one, and in the one after a folded
//! group that it is folded; ODF puts them inside `table-row-group` and `table-column-group`.
use super::write_ods::skip_ooxml;
use ooxml::xml::{Ev, Reader};

const MAX_ROWS: u32 = 1_048_576;
/// As in Excel and LibreOffice.
const MAX_LEVEL: u32 = 7;

/// Rows or columns from the first to the second (excluded): their level and whether they are hidden.
pub(super) type Stretch = (u32, u32, u32, bool);

struct Group {
    begin: u32,
    end: u32,
    folded: bool,
}
/// The groups of one axis, to open and close them on the way.
#[derive(Default)]
pub(super) struct Groups {
    /// By where they begin, each one before those inside it.
    all: Vec<Group>,
    next: usize,
    /// Where the open ones end.
    open: Vec<u32>,
}
impl Groups {
    /// From stretches in order, and the ones that say that the group before them is folded.
    pub fn new(v: &[Stretch], marks: &[u32]) -> Groups {
        let mut all: Vec<Group> = vec![];
        let mut open: Vec<usize> = vec![];
        let mut at = 0;
        for &(begin, end, level, hidden) in v.iter().filter(|x| x.0 < x.1) {
            let level = level.min(MAX_LEVEL) as usize;
            open.truncate(if begin == at { level } else { 0 });
            while open.len() < level {
                open.push(all.len());
                all.push(Group { begin, end, folded: true });
            }
            for i in &open {
                all[*i].end = end;
                all[*i].folded &= hidden;
            }
            at = end;
        }
        // Inside a folded one everything is hidden, and only the mark tells which are folded too:
        // the rest are open when that one opens.
        let mut around: Vec<(u32, bool)> = vec![];
        for g in all.iter_mut() {
            around.retain(|x| x.0 > g.begin);
            if let Some(&(end, true)) = around.last() {
                g.folded &= g.end != end && marks.binary_search(&g.end).is_ok();
            }
            let within = around.last().is_some_and(|x| x.1);
            around.push((g.end, within || g.folded));
        }
        Groups { all, next: 0, open: vec![] }
    }
    /// Of the rows of a sheet.
    pub fn of_rows(data: &[u8]) -> Groups {
        let mut v: Vec<Stretch> = vec![];
        let mut marks: Vec<u32> = vec![];
        if memchr::memmem::find(data, b"outlineLevel").is_none() {
            return Groups::default();
        }
        let Ok(mut l) = Reader::new(data) else { return Groups::default() };
        let mut auto = 0;
        while let Ok(ev) = l.next() {
            match ev {
                Ev::Open if l.name() == b"row" => {
                    let f = l.attr_num::<u32>("r").filter(|r| *r >= 1 && *r <= MAX_ROWS).map_or(auto, |r| r - 1);
                    let level = l.attr_num::<u32>("outlineLevel").unwrap_or(0);
                    let hidden = matches!(l.attr_bool(b"hidden"), Some(b"1" | b"true"));
                    if f >= auto && matches!(l.attr_bool(b"collapsed"), Some(b"1" | b"true")) {
                        marks.push(f);
                    }
                    if f >= auto && level > 0 {
                        match v.last_mut() {
                            Some(x) if x.1 == f && x.2 == level && x.3 == hidden => x.1 = f + 1,
                            _ => v.push((f, f + 1, level, hidden)),
                        }
                    }
                    auto = auto.max(f + 1);
                    if skip_ooxml(&mut l).is_err() {
                        break;
                    }
                }
                Ev::End => break,
                _ => {}
            }
        }
        Self::new(&v, &marks)
    }
    /// Where they begin and end.
    pub fn edges(&self) -> impl Iterator<Item = u32> + '_ {
        self.all.iter().flat_map(|g| [g.begin, g.end])
    }
    /// The first edge after `at`, once there.
    pub fn next_edge(&self, at: u32) -> u32 {
        let begin = self.all.get(self.next).map_or(u32::MAX, |g| g.begin);
        self.open.iter().copied().filter(|e| *e > at).min().unwrap_or(u32::MAX).min(begin)
    }
    /// Something opens or closes on reaching `at`.
    pub fn changes(&self, at: u32) -> bool {
        self.open.last().is_some_and(|e| *e <= at) || self.all.get(self.next).is_some_and(|g| g.begin <= at)
    }
    /// Closes and opens what there is on reaching `at`. `tag` is `row` or `column`.
    pub fn reach(&mut self, at: u32, tag: &str, t: &mut String) {
        while self.open.last().is_some_and(|e| *e <= at) {
            self.open.pop();
            t.push_str(&format!("</table:table-{tag}-group>"));
        }
        while let Some(g) = self.all.get(self.next).filter(|g| g.begin <= at) {
            self.next += 1;
            if g.end > at {
                self.open.push(g.end);
                t.push_str(&format!("<table:table-{tag}-group{}>", if g.folded { " table:display=\"false\"" } else { "" }));
            }
        }
    }
}

/// Where one is while reading an axis of an ODS.
#[derive(Default)]
pub(super) struct Reading {
    /// The open groups: whether each one is folded.
    open: Vec<bool>,
    /// One that was folded has just ended: the next row or column says so.
    pub folded: bool,
    /// The deepest level.
    pub max: u32,
}
impl Reading {
    pub fn open(&mut self, folded: bool) {
        self.open.push(folded);
        self.max = self.max.max(self.level());
    }
    pub fn close(&mut self) {
        self.folded |= self.open.pop() == Some(true);
    }
    pub fn level(&self) -> u32 {
        (self.open.len() as u32).min(MAX_LEVEL)
    }
}

/// The attributes of a row or column in Excel.
pub(super) fn attributes(o: &mut String, level: u32, folded: bool) {
    if level > 0 {
        o.push_str(&format!(" outlineLevel=\"{level}\""));
    }
    if folded {
        o.push_str(" collapsed=\"1\"");
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ods, workbook};
    use super::super::{from_xlsx, to_xlsx};
    use super::*;
    use ooxml::Package;

    fn part(b: &[u8], n: &str) -> String {
        String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
    }
    fn written(v: &[Stretch], marks: &[u32], until: u32) -> String {
        let mut g = Groups::new(v, marks);
        let mut t = String::new();
        for i in 0..=until {
            g.reach(i, "row", &mut t);
            t.push_str(&i.to_string());
        }
        t.replace("table:table-row-group", "g").replace(" table:display=\"false\"", "-")
    }
    #[test]
    fn groups_nest() {
        assert_eq!(written(&[(1, 2, 1, false), (2, 4, 2, true), (4, 5, 1, false)], &[4], 6), "0<g>1<g->23</g>4</g>56");
        assert_eq!(written(&[(0, 2, 2, true), (2, 3, 1, false), (4, 5, 9, false)], &[], 5), format!("<g><g->01</g>2</g>3{}4{}5", "<g>".repeat(7), "</g>".repeat(7)));
        assert_eq!(written(&[], &[], 1), "01");
        // In a folded one, those that say so are folded too, and the others are not.
        let inside = [(1, 2, 1, true), (2, 3, 2, true), (3, 4, 1, true), (4, 5, 2, true), (5, 6, 1, true)];
        assert_eq!(written(&inside, &[3, 6], 6), "0<g->1<g->2</g>3<g>4</g>5</g>6");
        assert_eq!(written(&[(0, 2, 2, true)], &[2], 2), "<g-><g>01</g></g>2");
    }

    /// LibreOffice did not find the groups of an ODS, and neither did we.
    #[test]
    fn the_outline_goes_to_ods_and_back() {
        let cell = |n: u32| format!("<table:table-cell office:value-type=\"float\" office:value=\"{n}\"/>");
        let row = |n: u32, more: &str| format!("<table:table-row{more}>{}</table:table-row>", cell(n));
        let hidden = " table:visibility=\"collapse\"";
        let body = format!(
            "<table:table table:name=\"H\"><table:table-column/><table:table-column-group table:display=\"false\"><table:table-column table:number-columns-repeated=\"2\"{hidden}/></table:table-column-group><table:table-column table:number-columns-repeated=\"9\"/><table:table-row-group><table:table-header-rows>{}</table:table-header-rows><table:table-row-group table:display=\"false\">{}<table:table-row{hidden}><table:table-cell/></table:table-row></table:table-row-group>{}</table:table-row-group><table:table-row table:number-rows-repeated=\"1000000\"><table:table-cell/></table:table-row></table:table>",
            row(1, ""),
            row(2, hidden).repeat(2),
            row(3, "")
        );
        let x = to_xlsx(&ods("", &body, "", "")).unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        let s = part(&x.bytes, "xl/worksheets/sheet1.xml");
        for z in ["<row r=\"1\" outlineLevel=\"1\"", "<row r=\"2\" hidden=\"1\" outlineLevel=\"2\"", "<row r=\"4\" hidden=\"1\" outlineLevel=\"2\"", "<row r=\"5\" outlineLevel=\"1\" collapsed=\"1\"", "outlineLevelRow=\"2\" outlineLevelCol=\"1\""] {
            assert!(s.contains(z), "{z}: {s}");
        }
        assert!(!s.contains("<row r=\"6\""), "{s}");
        let l = workbook(&x.bytes);
        let e = &l.sheets[0].outline;
        assert_eq!((0..5).map(|f| e.rows.level(f)).collect::<Vec<_>>(), [1, 2, 2, 2, 1]);
        assert_eq!((0..4).map(|c| e.columns.level(c)).collect::<Vec<_>>(), [0, 1, 1, 0]);
        assert_eq!((e.collapsed_rows.iter().copied().collect::<Vec<_>>(), e.collapsed_cols.iter().copied().collect::<Vec<_>>()), (vec![4], vec![3]));

        let again = from_xlsx(&x.bytes).unwrap();
        let c = part(&again.bytes, "content.xml");
        assert!(c.contains("<table:table-column-group table:display=\"false\"><table:table-column "), "{c}");
        assert!(c.contains("<table:table-row-group><table:table-header-rows><table:table-row"), "{c}");
        assert!(c.contains("</table:table-header-rows><table:table-row-group table:display=\"false\"><table:table-row "), "{c}");
        assert_eq!((c.matches("<table:table-row-group").count(), c.matches("</table:table-row-group>").count()), (2, 2));
        let l2 = workbook(&to_xlsx(&again.bytes).unwrap().bytes);
        assert_eq!(l2.sheets[0].outline, *e);
    }

    /// A group folded in the last row of the table, and equal rows inside one.
    #[test]
    fn folded_at_the_end() {
        let row = "<table:table-row table:number-rows-repeated=\"50\" table:visibility=\"collapse\"><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row>";
        let body = format!("<table:table table:name=\"H\">{}<table:table-row-group table:display=\"false\">{row}</table:table-row-group></table:table>", row.replace(" table:visibility=\"collapse\"", ""));
        let x = to_xlsx(&ods("", &body, "", "")).unwrap().bytes;
        let e = workbook(&x).sheets[0].outline.clone();
        assert_eq!((e.rows.level(49), e.rows.level(50), e.rows.level(99), e.rows.level(100)), (0, 1, 1, 0));
        assert!(e.collapsed_rows.contains(&100));
        let c = part(&from_xlsx(&x).unwrap().bytes, "content.xml");
        assert_eq!(c.matches("<table:table-row-group").count(), 1);
        assert_eq!(workbook(&to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes).sheets[0].outline, e);
    }
}
