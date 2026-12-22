//! What is drawn over the slides during the show, kept as freehand lines.
use super::*;

/// A line of the pen, in slide points. The highlighter is see-through.
#[derive(Clone, Debug, PartialEq)]
pub struct InkStroke {
    pub points: Vec<(f32, f32)>,
    pub color: u32,
    pub width: f32,
    /// From 0 to 1.
    pub opacity: f32,
}

impl Editor {
    /// Adds the strokes of each slide as shapes, all in one step to undo.
    pub fn insert_ink(&mut self, slides: &[(usize, Vec<InkStroke>)]) -> R<()> {
        self.group(|e| {
            for (i, v) in slides {
                for s in v {
                    // A dot is a very short line: with round ends it is seen as one.
                    let mut points = s.points.clone();
                    if points.len() == 1 {
                        points.push((points[0].0 + 0.1, points[0].1));
                    }
                    let id = e.insert_freeform(*i, &points, false)?;
                    e.ink_line(*i, id, s)?;
                }
            }
            Ok(())
        })
    }
    fn ink_line(&mut self, i: usize, id: u32, s: &InkStroke) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let alpha = if s.opacity < 1. { format!("<{pa}:alpha val=\"{}\"/>", (s.opacity.clamp(0., 1.) * 100_000.).round() as i64) } else { String::new() };
            let ln = x.0.from_text(&format!("<{pa}:ln w=\"{}\" cap=\"rnd\"><{pa}:solidFill><{pa}:srgbClr val=\"{:06X}\">{alpha}</{pa}:srgbClr></{pa}:solidFill><{pa}:round/></{pa}:ln>", emu(s.width.clamp(0.1, 200.)), s.color & 0xFFFFFF));
            let f = Self::shape_mut(&mut x.0, id)?;
            let sp = f.child_mut("spPr").ok_or("la forma está dañada")?;
            sp.remove("ln");
            insert(sp, ln, &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"]);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_becomes_lines_in_one_step() {
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        let before = e.draw(1, &mut Fonts::default()).unwrap().1.len();
        let pen = InkStroke { points: vec![(10., 10.), (50., 60.), (90., 20.)], color: 0xE03131, width: 3., opacity: 1. };
        let marker = InkStroke { points: vec![(100., 100.)], color: 0xFFD43B, width: 14., opacity: 0.4 };
        e.insert_ink(&[(0, vec![pen.clone()]), (1, vec![pen, marker])]).unwrap();
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        let (p, shapes) = e.draw(1, &mut Fonts::default()).unwrap();
        assert_eq!(shapes.len(), before + 2);
        let lines: Vec<(u32, f32)> = p.commands.iter().filter_map(|c| match c {
            Command::Figure(f) => f.stroke.map(|s| (s.color, (s.alpha * 100.).round() / 100.)),
            _ => None,
        }).collect();
        assert_eq!(lines[lines.len() - 2..], [(0xE03131, 1.), (0xFFD43B, 0.4)]);
        let mut e = Editor::blank();
        e.insert_ink(&[(0, vec![InkStroke { points: vec![(1., 1.)], color: 0, width: 1., opacity: 1. }; 3])]).unwrap();
        assert!(e.undo(false) && !e.undo(false));
    }
}
