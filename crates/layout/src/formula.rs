//! Equations inside a line of text: measured by the `equations` crate, which caches them.
use crate::pages::Engine;
use crate::paragraph::{Atom, Kind};
use crate::{DrawList, SourcePos};
use render::{Face, Command};
use document::equations::{self, Drawn, Equation};
use document::PropC;
use std::sync::Arc;

pub(crate) fn atom(m: &mut Engine, e: &Equation, prop: &Arc<PropC>, face: Arc<Face>) -> Atom {
    let color = prop.color.unwrap_or(0);
    let d = equations::layout(e, prop.size, color, m.f);
    Atom { width: d.width, kind: Kind::Equation(d), cut: true, prop: prop.clone(), face, size: prop.size, rise: 0., note: None, offset: 0., source: SourcePos::default(), level: 0 }
}

/// Copies the equation's drawing orders with its baseline at `base`.
pub(crate) fn draw(d: &mut DrawList, e: &Drawn, x: f32, base: f32) {
    d.cmds.reserve(e.commands.len());
    for o in &e.commands {
        let mut o: Command = o.clone();
        crate::translate(&mut o, x, base);
        d.cmds.push(o);
    }
}
