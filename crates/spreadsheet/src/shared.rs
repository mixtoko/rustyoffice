//! What takes most of the memory of a big sheet, that its copies share until one of them changes it. Undo
//! keeps a copy of the sheet as it was, and inserting a row changes none of its cells.
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub(crate) enum Shared<T> {
    Own(T),
    Common(Arc<T>),
}
impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        (**self).fmt(f)
    }
}
impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Shared::Own(T::default())
    }
}
impl<T: Clone> Clone for Shared<T> {
    fn clone(&self) -> Self {
        match self {
            Shared::Own(x) => Shared::Own(x.clone()),
            Shared::Common(x) => Shared::Common(x.clone()),
        }
    }
}
impl<T> From<T> for Shared<T> {
    fn from(x: T) -> Self {
        Shared::Own(x)
    }
}
impl<T> Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        match self {
            Shared::Own(x) => x,
            Shared::Common(x) => x,
        }
    }
}
impl<T: Clone + Default> DerefMut for Shared<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        if let Shared::Common(_) = self {
            self.part();
        }
        match self {
            Shared::Own(x) => x,
            // It has just stopped being so. Nothing more is done here: this goes inside each loop that adds cells.
            Shared::Common(_) => unreachable!(),
        }
    }
}
impl<T: Clone + Default> Shared<T> {
    #[cold]
    #[inline(never)]
    fn part(&mut self) {
        *self = Shared::Own(std::mem::take(self).into_inner());
    }
    pub fn into_inner(self) -> T {
        match self {
            Shared::Own(x) => x,
            Shared::Common(x) => Arc::unwrap_or_clone(x),
        }
    }
    /// Both are the same one, and it takes its bytes once.
    pub fn is(&self, o: &Self) -> bool {
        matches!((self, o), (Shared::Common(a), Shared::Common(b)) if Arc::ptr_eq(a, b))
    }
    /// The copies made from now on share it.
    fn share(&mut self) {
        if let Shared::Own(x) = self {
            *self = Shared::Common(Arc::new(std::mem::take(x)));
        }
    }
}
impl crate::Sheet {
    /// A copy of the sheet is going to be kept: what is big is not copied. Of a small one a copy is
    /// quicker than looking after it.
    pub(crate) fn share(&mut self) {
        // In the tests all of them, to see that nothing goes wrong.
        const BIG: usize = if cfg!(test) { 1 } else { 1 << 14 };
        if self.cells.len() >= BIG {
            self.cells.share();
        }
        if self.rows.len() >= BIG {
            self.rows.share();
        }
        if self.texts.len() >= BIG * 16 {
            self.texts.share();
        }
        if self.formulas.len() >= BIG {
            self.formulas.share();
        }
    }
}
impl crate::Workbook {
    /// The same for all the sheets that nobody else has.
    pub(crate) fn share(&mut self) {
        self.sheets.iter_mut().filter_map(Arc::get_mut).for_each(crate::Sheet::share);
    }
}
impl<T> FromIterator<T> for Shared<Vec<T>> {
    fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self {
        Shared::Own(i.into_iter().collect())
    }
}
impl<'a, T> IntoIterator for &'a Shared<Vec<T>> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
