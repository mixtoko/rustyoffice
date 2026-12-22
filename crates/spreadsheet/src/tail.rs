//! Changes to the XML of a sheet outside its cells.
use crate::edit::{err, Editor, R};
use crate::{dump, Workbook};
use ooxml::tree::Tree;

impl Editor {
    /// Runs `f` on the tree of sheet `i` without its cells, with the prefix of its elements.
    /// It has to be inside `whole`.
    pub(crate) fn tail<T>(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(&mut Tree, &str) -> R<T>) -> R<T> {
        if self.is_csv() {
            return Err("Un CSV solo guarda valores: guárdalo como Excel u ODS".into());
        }
        self.dump(l)?;
        let part = self.parts[i].clone();
        let x = crate::chunks::text(&self.package.part(&part).map_err(err)?).map_err(err)?;
        let (n, r) = dump::around(&x, |a, pre| Ok(f(a, pre)), |f, _, o| {
            o.push_str(f);
            Ok(())
        }).map_err(err)?;
        let r = r?;
        self.package.set(&part, n.into_bytes());
        Ok(r)
    }
}
