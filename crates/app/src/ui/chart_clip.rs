//! Copied charts: for the other programs of the suite, the chart with its data, to go on editing
//! it; for the rest, how it looks. Each is made only when someone asks.
use super::clip_io::Picture;
use super::*;
use crate::clip::{self, Render};
use ooxml::chart::{carry, link, Chart};
use presentation::edit::ClippedChart;
use std::sync::OnceLock;

/// What a copied chart hands out.
struct ChartOut {
    /// Its part, if it was found, and its workbook, if it had one of its own.
    part: Option<Vec<u8>>,
    book: Option<Vec<u8>>,
    /// With what it shows now.
    chart: Chart,
    theme: ooxml::theme::Theme,
    /// Where its workbook is, empty if nowhere yet, and the chart with its references to it.
    link: Option<(String, Chart)>,
    /// In points.
    size: (f32, f32),
    description: Option<String>,
    picture: Picture,
    made: OnceLock<Vec<u8>>,
}
impl ChartOut {
    fn bytes(&self) -> &[u8] {
        self.made.get_or_init(|| {
            let both = match (&self.part, &self.book) {
                (Some(p), Some(b)) => Ok((p.clone(), b.clone())),
                (p, _) => carry::detached(p.as_deref(), &self.chart, &self.theme),
            };
            let mut b = both.map(|(xml, book)| ClippedChart { xml, book, size: self.size, description: self.description.clone() }.bytes_with(&self.theme)).unwrap_or_default();
            if let (Some((target, g)), false) = (&self.link, b.is_empty()) {
                ClippedChart::add_link(&mut b, target, &if target.is_empty() { vec![] } else { link::part(self.part.as_deref(), g, &self.theme) });
            }
            b
        })
    }
}
impl Render for ChartOut {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::SHAPES, clip::PNG]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        match mime {
            clip::SHAPES => Some(self.bytes().to_vec()).filter(|b| !b.is_empty()),
            _ => self.picture.render(mime),
        }
    }
}

/// The last chart copied in a workbook: pasted in the same one, it goes on reading its cells.
pub(super) struct Copied {
    tab: u64,
    /// Its place in the file, which it keeps wherever it is moved to.
    part: Option<String>,
    out: Arc<ChartOut>,
}

impl App {
    pub(super) fn chart_in_sheet(&mut self) -> bool {
        let Some(View::Sheet(v)) = self.view() else { return false };
        let (Some(k), Some(h)) = (v.selected, v.sheet()) else { return false };
        h.objects.get(k).is_some_and(|o| matches!(o.content, ::spreadsheet::Content::Chart(_)))
    }
    pub(super) fn copy_sheet_chart(&mut self) -> Option<()> {
        // For what the chart has and is not known here. Without it, it goes as it is understood.
        self.load_editing();
        let fonts = &mut self.fonts;
        let p = self.tabs.get_mut(self.current)?;
        let View::Sheet(v) = &mut p.view else { return None };
        let (k, h) = (v.selected?, v.sheet()?);
        let o = h.objects.get(k)?;
        let ::spreadsheet::Content::Chart(g) = &o.content else { return None };
        let [_, _, w, hh] = ::spreadsheet::objects::bbox(&h, &o.anchor).map(|v| v as f32);
        let chart = v.workbook.drawn_chart(g, v.idx);
        let commands = render::charts::draw_at(&chart, [0., 0., w, hh], 96. / 72., fonts);
        let (name, part) = p.editor.as_mut().and_then(|e| e.chart_source(&v.workbook, v.idx, k)).unzip();
        let target = if p.path.as_os_str().is_empty() { Some(String::new()) } else { std::path::absolute(&p.path).ok().and_then(|f| ::spreadsheet::books::target_of(&f)) };
        let link = target.map(|t| {
            let mut g = if t.is_empty() { Chart::default() } else { v.workbook.chart_for_link(g, v.idx) };
            link::name_book(&mut g, &link::book_name(&t), &h.name);
            (t, g)
        });
        let out = Arc::new(ChartOut { part, book: None, link, chart, theme: v.workbook.styles.theme.clone(), size: (w * 0.75, hh * 0.75), description: None, picture: Picture { commands, area: [0., 0., w, hh], ppi: 96. }, made: OnceLock::new() });
        self.chart_copy = Some(Copied { tab: p.id, part: name, out: out.clone() });
        self.outgoing = Some(out);
        Some(())
    }
    /// The chart chosen in a document. False if there is none, or it is in a group.
    pub(super) fn copy_writer_chart(&mut self) -> bool {
        let Some(id) = self.selected_object_id() else { return false };
        let Some(View::Word(v)) = self.view() else { return false };
        if v.with_editor(|e| e.is_only_a_chart(id)) != Some(true) {
            return false;
        }
        let Some([_, _, w, h]) = self.chosen_box() else { return false };
        let fonts = &mut self.fonts;
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        let Some((chart, (part, book), description, theme)) = v.with_editor_mut(|e| Some((e.chart(id)?.0, e.copy_chart(id)?, e.alt_text(id), e.theme()))).flatten() else { return false };
        let commands = render::charts::draw(&chart, 0., 0., w, h, fonts);
        self.outgoing = Some(Arc::new(ChartOut { part: Some(part), book: Some(book), link: None, chart, theme, size: (w, h), description, picture: Picture { commands, area: [0., 0., w, h], ppi: 72. }, made: OnceLock::new() }));
        true
    }
    /// A chart copied in any of the programs, in the document or the sheet. False if that is not
    /// what there is.
    pub(super) fn paste_chart(&mut self, b: &[u8]) -> bool {
        let Some(c) = clip::guarded(|| ClippedChart::read(b)) else { return false };
        let description = c.description.as_deref();
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                self.notify(e);
                return true;
            }
            self.edit_word(|e, s| e.paste_chart(s, &c.xml, &c.book, c.size, description));
            return true;
        }
        if !self.can_edit() {
            return true;
        }
        let Some((sheet, _, at)) = self.active() else { return true };
        let size = (c.size.0 as f64 / 0.75, c.size.1 as f64 / 0.75);
        let id = self.tabs.get(self.current).map(|p| p.id);
        let own = self.chart_copy.as_ref().filter(|x| Some(x.tab) == id && x.out.made.get().is_some_and(|m| m == b)).map(|x| (x.part.clone(), x.out.clone()));
        let name = crate::lang::tr("Datos del gráfico");
        let done = self.edit(|e, v| {
            let l = &mut v.workbook;
            if let Some((part, out)) = &own {
                // As it is now, if it is still there: rows may have gone in above its data.
                let now = part.as_ref().zip(out.part.as_ref()).and_then(|(p, b)| e.chart_now(l, p, b));
                if let Some(xml) = now.as_ref().or(out.part.as_ref()) {
                    if let Some(k) = e.copy_of_chart(l, sheet, at, size, xml, description)? {
                        return Ok((k, None));
                    }
                }
            }
            e.paste_chart(l, sheet, at, size, &c.xml, name, description).map(|(k, n)| (k, Some(n)))
        });
        if let Some((k, name)) = done {
            if let Some(v) = self.sheet_view() {
                v.selected = Some(k);
            }
            if let Some(n) = name {
                self.notify(trf!("Los datos del gráfico están en la hoja «{}»", n));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer, Ready};
    use ooxml::chart::preset;

    fn sheet_with_chart() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b.paint();
        b.app.edit(|e, v| {
            let t = [["", "Norte", "=1+1"], ["ene", "3", "1"], ["feb", "5", "2"]];
            e.write(&mut v.workbook, 0, t.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect())?;
            e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 2, c1: 1 }, preset::LINES)
        });
        b.paint();
        b.app.sheet_view().unwrap().selected = Some(0);
        b
    }
    fn copy(b: &mut Bench, a: Action) -> Memory {
        let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied") };
        // As the window does: asked for more than once, and through the other program's bytes.
        Memory(Some(Offer::new(s, b.app.take_extra())))
    }
    fn charts(b: &mut Bench) -> Vec<(usize, Chart)> {
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        v.workbook.sheets.iter().enumerate().flat_map(|(i, h)| h.objects.iter().filter_map(move |o| if let ::spreadsheet::Content::Chart(g) = &o.content { Some((i, (**g).clone())) } else { None })).collect()
    }
    fn values(g: &Chart) -> Vec<Option<f64>> {
        g.series().next().unwrap().values.clone()
    }
    fn in_document(b: &mut Bench) -> Option<(Chart, Option<Vec<u8>>, [f32; 4])> {
        b.paint();
        let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        let bbox = v.pages[0].objects.first()?.bbox;
        let e = v.editor_mut().unwrap();
        let id = (1..5000).find(|i| e.is_chart(*i))?;
        e.chart(id).map(|(g, k)| (g, k, bbox))
    }
    fn in_slide(b: &mut Bench) -> Option<(Chart, Option<Vec<u8>>, [f32; 4])> {
        b.paint();
        let f = &mut b.app.fonts;
        let Some(View::Slides(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        let i = v.current;
        let e = v.editor.as_mut().unwrap();
        let id = (1..5000).find(|s| e.is_chart(i, *s))?;
        let bbox = e.draw(i, f).unwrap().1.iter().find(|s| s.id == id).unwrap().bbox;
        e.chart(i, id, f).map(|(g, k)| (g, k, bbox))
    }
    fn has_numbers(book: &[u8]) {
        let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(book.to_vec()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((l.visible(&l.sheets[0], 0, 1), l.visible(&l.sheets[0], 2, 1)), ("Norte".into(), "5".into()));
    }

    #[test]
    fn from_a_sheet_to_a_document_a_slide_and_back() {
        let mut c = sheet_with_chart();
        let mut m = copy(&mut c, Action::Copy);
        // For any other program it is a picture.
        assert_eq!(m.0.as_ref().unwrap().formats().collect::<Vec<_>>(), [clip::SHAPES, clip::PNG]);
        assert!(image::load_from_memory(&m.0.as_ref().unwrap().get(clip::PNG).unwrap()).is_ok());

        let mut w = Bench::new();
        w.app.make(Action::NewDocument);
        w.paint();
        w.app.paste_from(&mut m);
        let (g, book, bbox) = in_document(&mut w).expect("a chart in the document");
        assert_eq!((preset::kind_of(&g), values(&g)), (preset::LINES, vec![Some(3.), Some(5.)]));
        has_numbers(&book.unwrap());
        assert!((bbox[2] - 360.).abs() < 1. && (bbox[3] - 217.5).abs() < 1., "{bbox:?}");
        w.app.make(Action::Undo);
        assert!(in_document(&mut w).is_none(), "one step");
        w.app.make(Action::Redo);
        assert!(in_document(&mut w).is_some());

        let mut s = Bench::new();
        s.app.new_presentation();
        s.paint();
        s.app.paste_from(&mut m);
        let (g, book, bbox) = in_slide(&mut s).expect("a chart on the slide");
        assert_eq!(values(&g), [Some(3.), Some(5.)]);
        has_numbers(&book.unwrap());
        let (pw, _) = s.app.slides().unwrap().sizes();
        assert!((bbox[0] + bbox[2] / 2. - pw / 2.).abs() < 1. && (bbox[2] - 360.).abs() < 1., "in the middle: {bbox:?}");

        // From the slide to the document and to another workbook.
        let mut m = copy(&mut s, Action::Copy);
        assert!(m.0.as_ref().unwrap().formats().any(|f| f == clip::PNG));
        w.app.new_document();
        w.paint();
        w.app.paste_from(&mut m);
        assert_eq!(values(&in_document(&mut w).unwrap().0), [Some(3.), Some(5.)]);
        let mut other = Bench::new();
        other.action(Action::New);
        other.paint();
        other.app.paste_from(&mut m);
        let v = charts(&mut other);
        assert_eq!((v.len(), v[0].0), (1, 0));
        assert_eq!(v[0].1.series().next().unwrap().refs[2].as_deref(), Some("'Datos del gráfico'!$B$2:$B$3"));
        assert!(other.app.tabs[other.app.current].note.as_deref().is_some_and(|n| n.contains("Datos del gráfico")));
        let Some(View::Sheet(v)) = other.app.view() else { panic!() };
        assert_eq!((v.workbook.sheets.len(), v.idx, v.workbook.visible(&v.workbook.sheets[1], 1, 0)), (2, 0, "ene".into()));
        // What is saved is read again, and one step takes it all away.
        let b = other.app.tabs[other.app.current].bytes().unwrap();
        let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((l.sheets.len(), l.sheets[0].objects.len(), l.warnings.len()), (2, 1, 0));
        other.app.make(Action::Undo);
        let Some(View::Sheet(v)) = other.app.view() else { panic!() };
        assert_eq!((v.workbook.sheets.len(), v.workbook.sheets[0].objects.len()), (1, 0));
    }

    /// Excel leaves in its charts of 2016 a hidden name, and nothing of what the cells have: pasted
    /// elsewhere they have the same as those that keep a copy.
    #[test]
    fn those_of_excel_come_with_their_data() {
        let d = testdir::TempDir::new("chart-names");
        for kind in preset::COUNT..preset::COUNT + ::ooxml::chart::modern::COUNT {
            let mut c = sheet_with_chart();
            c.app.edit(|e, v| {
                e.remove_object(&mut v.workbook, 0, 0)?;
                e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 2, c1: 1 }, kind)
            });
            let full = c.app.tabs[c.app.current].bytes().unwrap();
            let mut q = ooxml::Package::from_bytes(full.clone()).unwrap();
            let names: Vec<String> = q.names().map(String::from).collect();
            let mut v: Vec<(String, Vec<u8>)> = names.into_iter().map(|n| { let b = q.part(&n).unwrap(); (n, b) }).collect();
            assert!(testdir::charts::like_excel(&mut v) > 0);
            v.into_iter().filter(|p| p.0.starts_with("xl/")).for_each(|(n, b)| q.set(&n, b));
            let pasted = |name: &str, b: Vec<u8>| {
                let p = d.join(name);
                std::fs::write(&p, b).unwrap();
                let mut c = Bench::new();
                c.app.open(p);
                c.wait();
                c.app.sheet_view().unwrap().selected = Some(0);
                let mut m = copy(&mut c, Action::Copy);
                let shown = |g: &Chart| g.series().map(|s| (s.name.clone(), s.categories.clone(), s.values.clone())).collect::<Vec<_>>();
                let mut w = Bench::new();
                w.app.make(Action::NewDocument);
                w.paint();
                w.app.paste_from(&mut m);
                let (g, book, _) = in_document(&mut w).expect("a chart in the document");
                assert!(book.is_some());
                let mut s = Bench::new();
                s.app.new_presentation();
                s.paint();
                s.app.paste_from(&mut m);
                let (h, _, _) = in_slide(&mut s).expect("a chart on the slide");
                let mut o = Bench::new();
                o.action(Action::New);
                o.paint();
                o.app.paste_from(&mut m);
                [shown(&g), shown(&h), shown(&charts(&mut o)[0].1)]
            };
            let (with, without) = (pasted("with.xlsx", full), pasted("without.xlsx", q.write().unwrap()));
            assert!(with[0].iter().any(|s| s.2.iter().flatten().any(|v| *v > 0.)), "{kind} {with:?}");
            assert_eq!(with, without, "{kind}");
        }
    }

    #[test]
    fn a_chart_of_a_document_is_copied_too() {
        let mut c = sheet_with_chart();
        let mut m = copy(&mut c, Action::Copy);
        let mut w = Bench::new();
        w.app.make(Action::NewDocument);
        w.paint();
        w.app.paste_from(&mut m);
        w.paint();
        let at = {
            let Some(View::Word(v)) = w.app.view() else { panic!() };
            let o = v.pages[0].objects[0].bbox;
            v.to_screen(0, o)
        };
        let (x, y) = (at[0] + at[2] / 2., at[1] + at[3] / 2.);
        w.app.move_to(x, y);
        w.app.press(x, y, Mods::default(), 1);
        w.app.release(x, y);
        w.paint();
        let mut m = copy(&mut w, Action::Cut);
        assert!(in_document(&mut w).is_none(), "cut");
        assert!(m.0.as_ref().unwrap().get(clip::PNG).is_some());
        w.app.paste_from(&mut m);
        let (g, book, bbox) = in_document(&mut w).unwrap();
        assert_eq!(values(&g), [Some(3.), Some(5.)]);
        has_numbers(&book.unwrap());
        assert!((bbox[2] - 360.).abs() < 1., "{bbox:?}");
    }

    #[test]
    fn in_its_own_workbook_it_reads_the_same_cells() {
        let mut b = sheet_with_chart();
        let mut m = copy(&mut b, Action::Copy);
        // Two rows above the data, after copying.
        b.app.edit(|e, v| e.insert(&mut v.workbook, 0, ::spreadsheet::edit::Axis2::Rows, 0, 2));
        b.paint();
        b.app.paste_from(&mut m);
        let v = charts(&mut b);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].1.series().next().unwrap().refs, v[0].1.series().next().unwrap().refs);
        assert!(v[1].1.series().next().unwrap().refs[2].as_deref().unwrap().ends_with("!$B$4:$B$5"));
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        assert_eq!(v.workbook.sheets.len(), 1, "no sheet for its data");
        // Cut and pasted, the same.
        b.app.sheet_view().unwrap().selected = Some(0);
        let mut m = copy(&mut b, Action::Cut);
        assert_eq!(charts(&mut b).len(), 1);
        b.app.paste_from(&mut m);
        assert_eq!(charts(&mut b).len(), 2);
        // Another workbook of the same window has not those cells.
        b.app.make(Action::New);
        b.paint();
        b.app.paste_from(&mut m);
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        assert_eq!(v.workbook.sheets.len(), 2);
    }

    /// What is in view once saved: how many groups there are, and the values of its charts.
    fn saved(b: &mut Bench) -> (usize, Vec<Vec<Option<f64>>>) {
        let p = &mut b.app.tabs[b.app.current];
        let main = match p.view {
            View::Sheet(_) => "xl/drawings/drawing1.xml",
            View::Slides(_) => "ppt/slides/slide1.xml",
            _ => "word/document.xml",
        };
        let bytes = p.bytes().unwrap();
        testdir::package::check(main, &bytes);
        let mut q = ooxml::Package::from_bytes(bytes).unwrap();
        let (mut groups, mut ids) = (0, vec![]);
        if let Ok(b) = q.part(main) {
            ooxml::tree::Tree::read(&b).unwrap().root.walk(&mut |e| {
                groups += (e.is("wgp") || e.is("grpSp")) as usize;
                ids.extend(Some(e).filter(|e| e.is("chart")).and_then(|e| e.attr("id")));
            });
        }
        let rels = q.relationships(main);
        let charts = ids.iter().map(|id| values(&ooxml::chart::parts::chart_of(&mut q, &rels.get(id).unwrap().target, &Default::default()).unwrap())).collect();
        (groups, charts)
    }
    /// What each line of the first page is glued to, by the texts of the shapes with those numbers.
    fn glued(b: &mut Bench) -> Vec<[Vec<String>; 2]> {
        let p = &mut b.app.tabs[b.app.current];
        let main = match p.view {
            View::Sheet(_) => "xl/drawings/drawing1.xml",
            View::Slides(_) => "ppt/slides/slide1.xml",
            _ => "word/document.xml",
        };
        let part = ooxml::Package::from_bytes(p.bytes().unwrap()).unwrap().part(main).unwrap();
        let (mut texts, mut lines) = (vec![], vec![]);
        ooxml::tree::Tree::read(&part).unwrap().root.walk(&mut |e| {
            if e.is("sp") || e.is("wsp") {
                let (mut id, mut said) = (None, String::new());
                e.walk(&mut |e| {
                    if e.is("cNvPr") {
                        id = e.attr("id");
                    } else if e.is("t") {
                        said += &e.text();
                    }
                });
                texts.push((id.unwrap_or_default(), said));
            }
            if e.is("cNvCxnSpPr") || e.is("cNvCnPr") {
                lines.push(["stCxn", "endCxn"].map(|k| e.child(k).and_then(|c| c.attr("id"))));
            }
        });
        let of = |id: Option<String>| texts.iter().filter(|t| Some(&t.0) == id.as_ref()).map(|t| t.1.clone()).collect();
        lines.into_iter().map(|l| l.map(of)).collect()
    }
    /// A group with a chart and a line glued between two shapes keeps both wherever it is pasted.
    #[test]
    fn a_group_goes_with_its_chart_and_its_lines() {
        use ::spreadsheet::joints::Join;
        use ::spreadsheet::shapes::Shape;
        let mut c = sheet_with_chart();
        c.app.edit(|e, v| {
            let l = &mut v.workbook;
            for (text, x) in [("Uno", 500.), ("Dos", 800.)] {
                e.insert_shape(l, 0, [x, 300., 80., 40.], &Shape { text: text.into(), ..Shape::new("rect") })?;
            }
            let join = |object, site| Some(Join { object, member: 0, site });
            e.insert_line(l, 0, [(580., 320.), (800., 320.)], [join(1, 3), join(2, 1)], &Shape::new("bentConnector3"))?;
            e.group_items(l, 0, &[0, 1, 2, 3])
        });
        c.paint();
        c.app.sheet_view().unwrap().selected = Some(0);
        let line = [vec!["Uno".to_string()], vec!["Dos".to_string()]];
        let one = vec![Some(3.), Some(5.)];
        assert_eq!((saved(&mut c), glued(&mut c)), ((1, vec![one.clone()]), vec![line.clone()]));
        let mut m = copy(&mut c, Action::Copy);
        // Beside it, each line with its own shapes.
        c.app.paste_from(&mut m);
        c.paint();
        assert_eq!((saved(&mut c), glued(&mut c)), ((2, vec![one.clone(); 2]), vec![line.clone(); 2]));
        // To another workbook, to a slide and to a text, and from each of those to all of them again.
        let mut from = vec![m];
        for step in 0..4 {
            let mut m = from.remove(0);
            for to in 0..3 {
                let mut b = Bench::new();
                match to {
                    0 => drop(b.app.make(Action::New)),
                    1 => drop(b.app.make(Action::NewDocument)),
                    _ => b.app.new_presentation(),
                }
                b.paint();
                b.app.paste_from(&mut m);
                b.paint();
                let why = format!("{step} to {to}: {:?}", b.app.tabs[0].note);
                assert_eq!((saved(&mut b).1, glued(&mut b)), (vec![one.clone()], vec![line.clone()]), "{why}");
                if step > 0 {
                    continue;
                }
                match b.app.view() {
                    Some(View::Sheet(_)) => b.app.sheet_view().unwrap().selected = Some(0),
                    Some(View::Word(_)) => {
                        let View::Word(v) = &b.app.tabs[0].view else { panic!() };
                        let o = &v.pages[0].objects[0];
                        let id = v.editor().unwrap().object_at(document::edit::TextPos { p: o.source.p, i: o.source.begin }).unwrap();
                        b.app.choose_objects(&[id]);
                    }
                    _ => {
                        let v = b.app.slides().unwrap();
                        let id = v.shapes().last().unwrap().id;
                        v.sel = vec![id];
                    }
                }
                from.push(copy(&mut b, Action::Copy));
            }
        }
    }
    /// A group is copied, cut and pasted with its chart, in each program and between them.
    #[test]
    fn a_group_goes_with_its_chart() {
        let mut c = sheet_with_chart();
        c.app.edit(|e, v| {
            e.insert_shape(&mut v.workbook, 0, [500., 300., 80., 40.], &::spreadsheet::shapes::Shape::new("ellipse"))?;
            e.group_items(&mut v.workbook, 0, &[0, 1])
        });
        c.paint();
        c.app.sheet_view().unwrap().selected = Some(0);
        let one = vec![Some(3.), Some(5.)];
        assert_eq!(saved(&mut c), (1, vec![one.clone()]));
        let inside = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets[0].charts().map(|(_, g)| g.series().next().unwrap().refs[2].clone().unwrap()).collect::<Vec<_>>();
        let sheets = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets.len();
        // In its own workbook, with the cells that it had.
        let mut m = copy(&mut c, Action::Copy);
        assert!(c.app.tabs[0].note.is_none());
        c.app.edit(|e, v| e.insert(&mut v.workbook, 0, ::spreadsheet::edit::Axis2::Rows, 0, 2));
        c.app.paste_from(&mut m);
        c.paint();
        let r = inside(&mut c);
        assert!(r.len() == 2 && r[0] == r[1] && r[0].ends_with("$B$4:$B$5") && sheets(&mut c) == 1, "{r:?}");
        assert_eq!(saved(&mut c), (2, vec![one.clone(); 2]));
        c.app.make(Action::Undo);
        assert_eq!(inside(&mut c).len(), 1);
        c.app.sheet_view().unwrap().selected = Some(0);
        let mut cut = copy(&mut c, Action::Cut);
        assert_eq!(inside(&mut c).len(), 0);
        c.app.paste_from(&mut cut);
        assert_eq!((inside(&mut c), sheets(&mut c)), (r[..1].to_vec(), 1));

        // To each of the programs, and from each to all of them.
        let mut from = vec![("sheet", m)];
        for step in 0..3 {
            let (name, mut m) = from.remove(0);
            assert!(m.0.as_ref().unwrap().formats().any(|f| f == clip::PNG), "{name}");
            for to in 0..3 {
                let mut b = Bench::new();
                match to {
                    0 => drop(b.app.make(Action::New)),
                    1 => drop(b.app.make(Action::NewDocument)),
                    _ => b.app.new_presentation(),
                }
                b.paint();
                let before = saved(&mut b);
                b.app.paste_from(&mut m);
                b.paint();
                let now = saved(&mut b);
                if let Some(View::Sheet(v)) = b.app.view() {
                    assert_eq!(v.idx, 0);
                }
                assert!(now.0 >= 1 && now.1 == [one.clone()], "{name} {now:?} {:?}", b.app.tabs[0].note);
                b.app.make(Action::Undo);
                assert_eq!(saved(&mut b), before, "{name}: one step");
                b.app.make(Action::Redo);
                b.paint();
                match b.app.view() {
                    Some(View::Sheet(_)) => {
                        assert_eq!((inside(&mut b), sheets(&mut b)), (vec!["'Datos del gráfico'!$B$2:$B$3".to_string()], 2));
                        continue;
                    }
                    Some(View::Word(_)) => {
                        let View::Word(v) = &b.app.tabs[0].view else { panic!() };
                        let o = &v.pages[0].objects[0];
                        let id = v.editor().unwrap().object_at(document::edit::TextPos { p: o.source.p, i: o.source.begin }).unwrap();
                        b.app.choose_objects(&[id]);
                    }
                    _ => {
                        let v = b.app.slides().unwrap();
                        let id = v.shapes().last().unwrap().id;
                        v.sel = vec![id];
                    }
                }
                let again = copy(&mut b, Action::Copy);
                assert!(b.app.tabs[0].note.is_none(), "{name}: {:?}", b.app.tabs[0].note);
                // Twice in the same place.
                let mut here = copy(&mut b, Action::Copy);
                b.app.paste_from(&mut here);
                b.paint();
                let now = saved(&mut b);
                assert_eq!((now.0 % 2, now.1), (0, vec![one.clone(); 2]), "{name}");
                if step == 0 {
                    from.push((if matches!(b.app.view(), Some(View::Word(_))) { "document" } else { "slide" }, again));
                }
            }
        }
    }

    #[test]
    fn broken_charts_are_pasted_as_a_picture_or_not_at_all() {
        let mut c = sheet_with_chart();
        let m = copy(&mut c, Action::Copy);
        let good = m.0.unwrap().get(clip::SHAPES).unwrap().to_vec();
        for n in (0..good.len()).step_by(good.len() / 23) {
            for new in [Action::New, Action::NewDocument] {
                let mut b = Bench::new();
                b.action(new);
                b.paint();
                b.app.paste_from(&mut Memory(Some(Offer::new(String::new(), Some(Arc::new(Ready(clip::SHAPES, Arc::new(good[..n].to_vec()))))))));
                b.paint();
            }
        }
    }
}
