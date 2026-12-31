//! What fills the tabs of a paragraph, such as the dots of an index. Only ODF has it.
use super::{Batch, Command, Fonts, Node, Paragraph};

/// Enough for any line, however small the letters are.
const MOST: f32 = 600.;

/// What fills each stop of the properties that say them, if something fills any.
pub(super) fn of(ppr: &Node) -> Vec<Option<char>> {
    let said = ooxml::odf_tabs::read(ppr, 64);
    if said.iter().all(|s| s.1 == ' ') {
        return vec![];
    }
    let filled = |t: &Node| t.num::<i64>("pos").and_then(|at| said.iter().find(|s| s.0 == at)).map(|s| s.1).filter(|c| *c != ' ');
    ppr.child("tabLst").map(|l| l.all_items("tab").map(filled).collect()).unwrap_or_default()
}
impl Paragraph {
    /// Fills the tab that is piece `k`, from `x` and `w` wide, with the letters it is written with. As
    /// in LibreOffice, from where it starts and with whole letters.
    pub(super) fn paint_leader(&self, k: usize, letter: usize, (x, w, base): (f32, f32, f32), f: &mut Fonts, o: &mut Batch) {
        let Some(&(_, sign)) = self.leaders.iter().find(|l| l.0 == k) else { return };
        let Some(e) = self.letters.get(letter) else { return };
        let one = f.shape_text(&e.face, sign.encode_utf8(&mut [0; 4]));
        let step = e.kept.dress(&one, e.spacing / e.size).width * e.size;
        if step <= 0. || w < step {
            return;
        }
        let n = (w / step + 0.01).min(MOST) as usize;
        let shape = e.kept.dress(&f.shape_text(&e.face, &sign.to_string().repeat(n)), e.spacing / e.size);
        let first = o.cmds.len();
        o.cmds.push(Command::Text { x, y: base - e.rise, size: e.size, color: e.ink(), shape, rotation: 0. });
        if e.kept.opacity < 100 {
            layout::faded(&mut o.cmds[first..], e.kept.opacity);
        }
    }
}
