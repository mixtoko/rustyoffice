//! RustyDraw: fill styles of the chosen shapes, and the page dialog (name, size and orientation).
use super::super::dialog::{Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::super::measures::{self, show as cm};
use super::*;
use ooxml::drawing_scale::{Scale, Unit};
use presentation::edit::{FillStyle, HATCHES};

/// Entries of the fill menu, in order; `None` is a separator.
const FILLS: [Option<(&str, FillStyle)>; 16] = [
    Some(("Color liso", FillStyle::Solid)),
    None,
    Some(("Degradado horizontal", FillStyle::Gradient(0))),
    Some(("Degradado vertical", FillStyle::Gradient(1))),
    Some(("Degradado diagonal", FillStyle::Gradient(2))),
    Some(("Degradado radial", FillStyle::Gradient(3))),
    None,
    Some((HATCHES[0].0, FillStyle::Hatch(HATCHES[0].1))),
    Some((HATCHES[1].0, FillStyle::Hatch(HATCHES[1].1))),
    Some((HATCHES[2].0, FillStyle::Hatch(HATCHES[2].1))),
    Some((HATCHES[3].0, FillStyle::Hatch(HATCHES[3].1))),
    Some((HATCHES[5].0, FillStyle::Hatch(HATCHES[5].1))),
    None,
    Some(("Sin transparencia", FillStyle::Transparency(0))),
    Some(("Transparencia del 50 %", FillStyle::Transparency(50))),
    Some(("Transparencia del 75 %", FillStyle::Transparency(75))),
];

/// Page sizes offered, in millimetres, portrait.
pub(in crate::ui::impress) const SIZES: [(&str, f32, f32); 10] = [("A0", 841., 1189.), ("A1", 594., 841.), ("A2", 420., 594.), ("A3", 297., 420.), ("A4", 210., 297.), ("A5", 148., 210.), ("A6", 105., 148.), ("Carta", 215.9, 279.4), ("Legal", 215.9, 355.6), ("Pantalla 16:9", 190.5, 338.67)];
const PT_MM: f32 = 72. / 25.4;

fn cmd(c: DrawCmd) -> Action {
    Action::Impress(Op::Drawing(OpD::Tool(c)))
}

impl App {
    pub(super) fn fill_menu(&mut self) {
        let v: Vec<bar::Choice> = FILLS.iter().enumerate().map(|(k, e)| e.map_or_else(rule, |(n, _)| op(n, "", cmd(DrawCmd::Fill(k as u8)))))
            .chain([rule(), op("Área…", "", cmd(DrawCmd::AreaDialog)), op("Rellenar con una imagen…", "", cmd(DrawCmd::PictureFill))])
            .collect();
        self.menu_op(Op::Drawing(OpD::Tool(DrawCmd::FillMenu)), v);
    }
    pub(super) fn set_fill(&mut self, k: u8, ids: Vec<u32>) {
        let Some(Some((_, s))) = FILLS.get(k as usize) else { return };
        let s = *s;
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_estilo_relleno(v.current, &ids, s));
    }
    pub(super) fn open_page_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let ((w, h), v_num) = (v.sizes(), v.num());
        let Some(e) = v.editor.as_mut() else { return };
        let name = e.nombre_pagina(i).unwrap_or_default();
        let (a, b) = (w.min(h) / PT_MM, w.max(h) / PT_MM);
        let size = SIZES.iter().position(|s| (s.1 - a).abs() < 1. && (s.2 - b).abs() < 1.).unwrap_or(SIZES.len());
        let several = v_num > 1 && i < presentation::edit::MASTER;
        let (scale, margins) = (e.scale(), e.margins());
        let d = PageDialog { unit: scale.unit, size, landscape: w > h, was: (size, w > h, w, h), margins, scope: several.then_some(Scope::This) };
        let mut texts = vec![(NAME, name), (WIDTH, cm(w)), (HEIGHT, cm(h)), (PAPER, scale.paper.to_string()), (REAL, scale.real.to_string())];
        texts.extend((MARGIN..).zip(margins.map(cm)));
        self.open_dialog(Box::new(d), texts, NAME);
    }
}

const NAME: u8 = 10;
const SIZE: u8 = 11;
const ORIENTATION: u8 = 12;
const WIDTH: u8 = 13;
const HEIGHT: u8 = 14;
const SCOPE: u8 = 15;
const PAPER: u8 = 16;
const REAL: u8 = 17;
const UNIT: u8 = 18;
/// The margins, from here on: left, top, right and bottom.
const MARGIN: u8 = 19;

/// The pages the size is for.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    This,
    All,
}

struct PageDialog {
    /// Index in `SIZES`, or its length for a custom size.
    size: usize,
    landscape: bool,
    /// Both as the dialog opened, and the size the page had.
    was: (usize, bool, f32, f32),
    margins: [f32; 4],
    /// Of the dimension lines.
    unit: Unit,
    /// Nothing to choose with only one page, or on a master.
    scope: Option<Scope>,
}

impl PageDialog {
    /// Size in points of the choice.
    fn size(&self, d: &Dialog) -> Result<(f32, f32), String> {
        // Not touched: the exact size, not the rounded one that is offered.
        let (size, landscape, w, h) = self.was;
        if (self.size, self.landscape) == (size, landscape) && (self.size < SIZES.len() || (d.text(WIDTH), d.text(HEIGHT)) == (cm(w).as_str(), cm(h).as_str())) {
            return Ok((w, h));
        }
        let (w, h) = match SIZES.get(self.size) {
            Some(s) => (s.1 * PT_MM, s.2 * PT_MM),
            None => {
                let n = |id, was, what| measures::kept(d.text(id), was).ok_or_else(|| trf!("{}: escribe un número", crate::lang::tr(what)));
                return Ok((n(WIDTH, self.was.2, "Ancho")?, n(HEIGHT, self.was.3, "Alto")?));
            }
        };
        Ok(if self.landscape { (h, w) } else { (w, h) })
    }
}

impl Content for PageDialog {
    fn title(&self) -> String {
        "Página".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut sizes: Vec<String> = SIZES.iter().map(|s| s.0.to_string()).collect();
        sizes.push("Personalizado".into());
        let mut v = vec![
            vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 280. }],
            vec![Control::Label("Tamaño".into()), Control::Dropdown { id: SIZE, width: 180., options: sizes, selected: self.size }],
        ];
        if self.size < SIZES.len() {
            v.push(vec![Control::Label("Orientación".into()), Control::Dropdown { id: ORIENTATION, width: 180., options: vec!["Vertical".into(), "Horizontal".into()], selected: self.landscape as usize }]);
        } else {
            v.push(vec![Control::Label(units::label("Ancho (cm)")), Control::TextField { id: WIDTH, width: 80. }, Control::Label(units::label("Alto (cm)")), Control::TextField { id: HEIGHT, width: 80. }]);
        }
        if let Some(s) = self.scope {
            v.push(vec![Control::Label("Aplicar a".into()), Control::Dropdown { id: SCOPE, width: 180., options: vec!["Esta página".into(), "Todas las páginas".into()], selected: s as usize }]);
        }
        let margin = |k: u8, t: &str| [Control::Column(130., vec![vec![Control::Label(units::label(t))]]), Control::TextField { id: MARGIN + k, width: 60. }];
        v.push(vec![Control::Label("Márgenes de todas las páginas".into())]);
        v.push(margin(0, "Izquierda (cm)").into_iter().chain(margin(2, "Derecha (cm)")).collect());
        v.push(margin(1, "Arriba (cm)").into_iter().chain(margin(3, "Abajo (cm)")).collect());
        let units = Unit::ALL.iter().map(|u| u.name().to_string()).collect();
        v.push(vec![Control::Label("Escala".into()), Control::TextField { id: PAPER, width: 60. }, Control::Label(":".into()), Control::TextField { id: REAL, width: 80. }, Control::Label("Unidad de las cotas".into()), Control::Dropdown { id: UNIT, width: 70., options: units, selected: self.unit as usize }]);
        v.push(vec![Control::Muted("Las formas se quedan donde están".into())]);
        v
    }
    fn touch(&mut self, _app: &mut App, _d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(SIZE, k) => self.size = (k as usize).min(SIZES.len()),
            Act::Choose(SCOPE, k) => self.scope = Some(if k == 0 { Scope::This } else { Scope::All }),
            Act::Choose(UNIT, k) => self.unit = Unit::ALL[k as usize % Unit::ALL.len()],
            Act::Choose(ORIENTATION, k) => self.landscape = k == 1,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (w, h) = self.size(d)?;
        let name = d.text(NAME).to_string();
        let scope = self.scope;
        let mut margins = [0f32; 4];
        for ((m, was), id) in margins.iter_mut().zip(self.margins).zip(MARGIN..) {
            *m = if d.text(id).trim().is_empty() { 0. } else { measures::kept(d.text(id), was).filter(|v| *v >= 0.).ok_or("los márgenes son números, como 1,5")? };
        }
        let whole = |id| d.text(id).trim().parse::<u32>().ok();
        let scale = whole(PAPER).zip(whole(REAL)).and_then(|(a, b)| Scale::new(a, b, self.unit)).ok_or("la escala son dos números enteros, como 1 : 100")?;
        app.with_slides(|v, _| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let sizes = |e: &Editor| (e.sizes(), e.size_of(i), e.mixed_sizes());
            let before = sizes(e);
            // One undo step, all or nothing.
            let r = e.group(|e| {
                match scope {
                    Some(Scope::This) => e.set_page_size(&[i], w, h)?,
                    _ => e.poner_tamano(w, h)?,
                }
                e.set_margins(margins)?;
                e.set_scale(scale)?;
                e.poner_nombre_pagina(i, &name)
            });
            if r.is_err() && sizes(e) != before {
                e.undo(false);
            }
            r
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}
