//! The look that new shapes, lines and text boxes have: the one that was made the usual one.
use super::*;
use ooxml::theme::next::{self, Kind, Next};

impl Editor {
    /// The theme of a slide, as its place in the list of masters.
    pub(super) fn theme_at(&mut self, i: usize) -> Option<usize> {
        let k = self.master_of(i)? - MASTER;
        let master = self.state.infos.get(k)?.master;
        let is = |x: &MasterInfo| x.class == MasterKind::Theme;
        let j = self.state.infos.iter().position(|x| is(x) && x.master == master).or_else(|| self.state.infos.iter().position(is))?;
        Some(MASTER + j)
    }
    /// The next shapes, lines or text boxes will look like this one. Tells which of them.
    pub fn make_usual(&mut self, i: usize, id: u32) -> R<Kind> {
        let shape = scoped(&self.xml(i)?.0).and_then(|t| t.elems().find(|e| e.id == id)).filter(|e| matches!(e.local(), "sp" | "cxnSp")).cloned();
        let shape = shape.ok_or("Eso no es una forma")?;
        let j = self.theme_at(i).ok_or("la presentación no tiene tema")?;
        self.make(None, |e| {
            next::remember(&mut e.touch(j)?.0, &shape, None).ok_or("el tema está dañado")?;
            Ok(Kind::of(&shape))
        })
    }
    /// Puts something and gives it the usual look, if there is one of its kind.
    pub(super) fn put_usual(&mut self, i: usize, kind: Kind, put: impl FnOnce(&mut Self) -> R<u32>) -> R<u32> {
        let next = self.theme_at(i).and_then(|j| Next::read(&self.xml(j).ok()?.0, kind));
        let Some(next) = next else { return put(self) };
        self.group(|e| {
            let id = put(e)?;
            e.make(None, |e| {
                let x = e.touch(i)?;
                let mut f = Self::shape_mut(&mut x.0, id)?.clone();
                if next.put(&mut x.0, &mut f).is_some() {
                    next.put_letters(&mut x.0, &mut f);
                    *Self::shape_mut(&mut x.0, id)? = f;
                }
                Ok(id)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_ones_look_like_it_until_it_is_undone() {
        let mut e = Editor::blank_drawing();
        let shape = |e: &mut Editor, id: u32| {
            let mut o = String::new();
            e.xml(0).unwrap().0.root.find(id).unwrap().write(&mut o);
            o
        };
        let c = [10., 10., 100., 100.];
        let one = e.insert_shape(0, 0, c).unwrap();
        let before = shape(&mut e, one);
        assert!(!before.contains("solidFill"), "{before}");
        e.set_color(0, &[one], false, Some(101 << 24 | 0xED7D31)).unwrap();
        e.set_line(0, &[one], Some(4.), None).unwrap();
        assert_eq!(e.make_usual(0, one).unwrap(), Kind::Shape);
        let two = e.insert_shape(0, 2, c).unwrap();
        let x = shape(&mut e, two);
        assert!(x.contains("w=\"50800\"") && x.contains("<a:solidFill>") && x.contains("prst=\"ellipse\"") && x.contains("p:style"), "{x}");
        let line = e.insert_line(0, (0., 0.), (50., 50.), ["none", "triangle"], [None, None]).unwrap();
        assert!(shape(&mut e, line).contains("w=\"19050\""), "lines have their own");
        e.set_line(0, &[line], Some(6.), None).unwrap();
        assert_eq!(e.make_usual(0, line).unwrap(), Kind::Line);
        let other = e.insert_line(0, (0., 0.), (50., 50.), ["none", "oval"], [None, None]).unwrap();
        let x = shape(&mut e, other);
        assert!(x.contains("w=\"76200\"") && x.contains("type=\"oval\"") && !x.contains("triangle"), "{x}");
        // One step each; and it is in the file.
        e.undo(false);
        e.undo(false);
        let again = e.insert_line(0, (0., 0.), (50., 50.), ["none", "none"], [None, None]).unwrap();
        assert!(shape(&mut e, again).contains("w=\"19050\""));
        let b = e.bytes().unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        // The notes have a theme too.
        let names: Vec<String> = q.names().filter(|n| n.starts_with("ppt/theme/") && n.ends_with(".xml")).map(String::from).collect();
        let t: String = names.iter().map(|n| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap()).collect();
        assert!(t.contains("<a:spDef><a:spPr><a:solidFill>") && !t.contains("lnDef"), "{t}");
    }
}
