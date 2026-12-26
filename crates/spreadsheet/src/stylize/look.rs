//! Replacing by format: the cells found take another text, another look or both, in one step.
use super::Restyle;
use crate::edit::{bbox, Editor};
use crate::Workbook;

/// The changes a look asks for, in order; its named style, which goes first, apart.
fn restyles(look: &search::Format) -> Vec<Restyle> {
    let mut v = vec![];
    v.extend(look.font.clone().map(Restyle::Font));
    v.extend(look.size.map(Restyle::Size));
    v.extend(look.bold.map(Restyle::Bold));
    v.extend(look.italic.map(Restyle::Italic));
    v.extend(look.underline.map(Restyle::Underline));
    v.extend(look.strike.map(Restyle::Strike));
    v.extend(look.color.map(|c| Restyle::Color(Some(c))));
    v
}

impl Editor {
    /// Writes the new text of each cell, if it has one, and gives all of them the look.
    pub fn replace_cells(&mut self, l: &mut Workbook, i: usize, cells: Vec<(u32, u32, Option<crate::rich::Typed>)>, look: &search::Format) -> Result<(), String> {
        let places: Vec<(u32, u32)> = cells.iter().map(|x| (x.0, x.1)).collect();
        let texts: Vec<_> = cells.into_iter().filter_map(|(f, c, t)| Some((f, c, t?))).collect();
        if look.empty() {
            return self.write_rich(l, i, texts);
        }
        let Some(focus) = bbox(places.iter().copied()) else { return Ok(()) };
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatCells)?;
        self.whole(l, (i, focus), |e, l| {
            if !texts.is_empty() {
                e.unrecorded(|e| e.write_rich(l, i, texts))?;
            }
            let mut what = vec![];
            if let Some(s) = &look.style {
                let theme = l.styles.theme.clone();
                let k = e.table_styles()?.find_style(s, &theme)?;
                if crate::cell_styles::preset_index(s).is_some() {
                    e.with_theme()?;
                }
                e.refresh_styles(l)?;
                what.push(Restyle::NamedStyle(k));
            }
            what.extend(restyles(look));
            // Texts with several formats take it in each one.
            let singles: Vec<_> = places.iter().map(|p| crate::Range::single(p.0, p.1)).collect();
            e.restyle_runs(l, i, &singles, &|_, _, _| what.clone());
            let mut memo = Default::default();
            let mut v = Vec::with_capacity(places.len());
            for (f, c) in &places {
                let base = l.sheets[i].style(*f, *c);
                v.push((*f, *c, None, Some(e.restyled(l, &mut memo, base, what.clone())?)));
            }
            e.change_unrecorded(l, vec![(i, v)])?;
            e.grow_rows(l, i, places.iter().map(|x| x.0).collect());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;
    use search::Format;

    #[test]
    fn text_and_look_in_one_step() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let open = |b: &[u8]| (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap());
        let (mut l, mut e) = open(&b);
        e.write(&mut l, 0, vec![(0, 0, "cat".into()), (4, 2, "=1+1".into())]).unwrap();
        let look = Format { bold: Some(true), color: Some(0xC00000), style: Some("Good".into()), ..Default::default() };
        e.replace_cells(&mut l, 0, vec![(0, 0, Some("dog".into())), (4, 2, None)], &look).unwrap();
        let has = |l: &Workbook, f, c| l.styles.has_format(l.sheets[0].style(f, c), &look);
        assert!(has(&l, 0, 0) && has(&l, 4, 2) && !has(&l, 1, 1));
        let (g, _) = open(&e.bytes(&l).unwrap());
        assert!(has(&g, 0, 0) && has(&g, 4, 2));
        assert_eq!((g.visible(&g.sheets[0], 0, 0), g.visible(&g.sheets[0], 4, 2)), ("dog".into(), "2".into()));
        e.undo(&mut l, false);
        assert!(!has(&l, 0, 0) && !has(&l, 4, 2));
        assert_eq!(l.visible(&l.sheets[0], 0, 0), "cat");
        e.undo(&mut l, true);
        assert_eq!(l.visible(&l.sheets[0], 0, 0), "dog");
        assert!(has(&l, 4, 2));
    }
}
