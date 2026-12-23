//! Areas of a picture with a link (`ooxml::image_map`), in the properties of the picture.
use super::*;
use crate::link::ClickAction;
use ooxml::image_map::ImageMap;

fn props(s: &mut Elem) -> Option<&mut Elem> {
    s.child_mut("nvPicPr")?.child_mut("cNvPr")
}

impl Editor {
    /// Those of a picture: none if it has no map, and nothing if it is no picture.
    pub fn image_map(&mut self, i: usize, id: u32) -> Option<ImageMap> {
        let mut x = self.xml(i).ok()?.0.clone();
        let mut sites = sites_mut(Self::shape_mut(&mut x, id).ok()?);
        Some(ImageMap::of_elem(props(sites.first_mut()?)?).unwrap_or_default())
    }
    /// Leaves it with these areas.
    pub fn set_image_map(&mut self, i: usize, id: u32, map: &ImageMap) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let mut s = Self::shape_mut(&mut x.0, id)?.clone();
            let mut any = false;
            for s in sites_mut(&mut s) {
                if let Some(p) = props(s) {
                    map.put(&mut x.0, p);
                    any = true;
                }
            }
            if !any {
                return Err("eso no es una imagen".into());
            }
            *Self::shape_mut(&mut x.0, id)? = s;
            Ok(())
        })
    }
    /// What a link that was clicked does. Those of an image map say the slide by its name, as in ODF,
    /// or by its number after a word: «Slide 2».
    pub fn action_at(&mut self, target: &str) -> Option<ClickAction> {
        if let Some(a) = self.action_of(target) {
            return Some(a);
        }
        let name = target.strip_prefix('#')?;
        let name = name.strip_suffix("|page").unwrap_or(name);
        let n = self.num();
        if let Some(k) = (0..n).find(|k| self.nombre_pagina(*k).as_deref() == Some(name)) {
            return Some(ClickAction::Slide(k));
        }
        let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let k: usize = name[word.len()..].parse().ok()?;
        ((1..=n).contains(&k) && !word.starts_with(':') && word.chars().filter(|c| *c == ' ').count() <= 1).then(|| ClickAction::Slide(k - 1))
    }
}
