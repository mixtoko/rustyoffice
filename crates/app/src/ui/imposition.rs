//! Which pages come out and how: ranges, notes pages, slide handouts, outlines and comments.
//! How they go on the paper is in `sheets`.
use render::{Fonts, Command};
use layout::{Page, PageLink, PageList};
use presentation::{Notes, NotesPage};
use super::poster::Tiles;
use super::sheets::Sheets;
use std::sync::{Arc, Mutex};

/// Pages shared between threads; those of a workbook are drawn as they are asked for.
pub type Pages = Arc<dyn PageList + Send + Sync>;

/// The paper of the country, upright, in points.
pub fn sheet() -> (f32, f32) {
    ooxml::paper::usual_size()
}

/// Pages of a range like "1-3, 5, 8-" (from 1), in the written order.
/// What is wrong with it is said of pages, or of `slides`.
pub fn page_range(s: &str, total: usize, slides: bool) -> Result<Vec<usize>, String> {
    let none = || if slides { "no hay diapositivas" } else { "no hay páginas" }.to_string();
    if total == 0 {
        return Err(none());
    }
    let mut v = vec![];
    let num = |x: &str| x.trim().parse::<usize>().map_err(|_| if slides { trf!("«{}» no es un número de diapositiva", x.trim()) } else { trf!("«{}» no es un número de página", x.trim()) });
    for part in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once(['-', '–']) {
            Some((a, b)) => (if a.trim().is_empty() { 1 } else { num(a)? }, if b.trim().is_empty() { total } else { num(b)? }),
            None => (num(part)?, num(part)?),
        };
        if a == 0 || b == 0 {
            return Err(if slides { "las diapositivas empiezan en 1" } else { "las páginas empiezan en 1" }.into());
        }
        // Pages past the end are skipped, like LibreOffice does.
        if a > total && b > total {
            continue;
        }
        let (a, b) = (a.min(total.max(1)), b.min(total));
        if a <= b {
            v.extend(a - 1..b);
        } else {
            v.extend((b.max(1) - 1..a).rev());
        }
        if v.len() > 100_000 {
            break;
        }
    }
    if v.is_empty() {
        return Err(if slides { trf!("escribe diapositivas entre 1 y {}, como 1-3, 5", total) } else { trf!("escribe páginas entre 1 y {}, como 1-3, 5", total) });
    }
    Ok(v)
}

/// What is printed from a presentation.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Content {
    #[default]
    Pages,
    /// Each slide with its notes below.
    Notes,
    /// Several slides per page: 1 to 9, and with 3, lines to write on.
    Booklet(u8),
    /// The titles and texts of the slides, without the slides.
    Outline,
}
impl Content {
    pub fn per_page(self) -> usize {
        match self {
            Content::Booklet(n) => n.clamp(1, 9) as usize,
            _ => 1,
        }
    }
    /// Output pages for that many chosen ones.
    pub fn how_many(self, selected: usize) -> usize {
        selected.div_ceil(self.per_page())
    }
    /// Output page where chosen page number `i` ends up.
    pub fn place(self, i: usize) -> usize {
        i / self.per_page()
    }
}

/// Moves and scales a drawing order: new point = point · k + offset.
pub fn scale_cmd(o: &mut Command, k: f32, dx: f32, dy: f32) {
    let p = |x: &mut f32, y: &mut f32| (*x, *y) = (*x * k + dx, *y * k + dy);
    match o {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } | Command::Clip { x, y, w, h } => {
            p(x, y);
            (*w, *h) = (*w * k, *h * k);
        }
        Command::Line { x0, y0, x1, y1, thickness, .. } => {
            p(x0, y0);
            p(x1, y1);
            *thickness *= k;
        }
        Command::Polygon { points, .. } => points.iter_mut().for_each(|q| p(&mut q.0, &mut q.1)),
        Command::Figure(g) => {
            g.transform(&|q| (q.0 * k + dx, q.1 * k + dy));
            if let Some(t) = &mut g.stroke {
                t.thickness *= k;
            }
        }
        Command::Text { x, y, size, .. } => {
            p(x, y);
            *size *= k;
        }
        Command::EndClip | Command::ScreenOnly(_) => {}
    }
}

/// Puts a whole page, scaled, inside another.
pub fn put(target: &mut Page, p: &Page, k: f32, dx: f32, dy: f32) {
    target.commands.push(Command::Clip { x: dx, y: dy, w: p.width * k, h: p.height * k });
    let mut moved: Vec<Command> = p.commands.iter().cloned().map(|mut o| {
        scale_cmd(&mut o, k, dx, dy);
        o
    }).collect();
    render::for_paper(&mut moved);
    target.commands.append(&mut moved);
    target.commands.push(Command::EndClip);
    let move_to = |e: &PageLink| PageLink { turn: e.turn, bbox: [e.bbox[0] * k + dx, e.bbox[1] * k + dy, e.bbox[2] * k, e.bbox[3] * k], target: e.target.clone() };
    target.links.extend(p.links.iter().map(move_to));
    target.comments.extend(p.comments.iter().map(move_to));
}

/// Scale and position so a page fits centred in a box.
pub fn fit(p: (f32, f32), c: [f32; 4]) -> (f32, f32, f32) {
    let k = (c[2] / p.0.max(1.)).min(c[3] / p.1.max(1.)).max(0.);
    (k, c[0] + (c[2] - p.0 * k) / 2., c[1] + (c[3] - p.1 * k) / 2.)
}

/// Header, date, footer and number of the notes of slide `i` of those in `page`, on the paper of the country.
pub fn notes_edges(page: &NotesPage, i: usize, f: &mut Fonts) -> Vec<Command> {
    edges(page, page.numbers.get(i).copied().unwrap_or(i) as i64 + page.first, f)
}
/// The same with that number: a handout has several slides, and its own.
fn edges(page: &NotesPage, number: i64, f: &mut Fonts) -> Vec<Command> {
    use presentation::edit::{date_shown, FooterDate};
    let (w, h) = sheet();
    let (size, face) = (11., f.find(page.font.as_deref().unwrap_or("Carlito"), false, false));
    let date = match &page.date {
        Some(FooterDate::Auto(k)) => date_shown(*k),
        Some(FooterDate::Fixed(s)) => s.clone(),
        None => String::new(),
    };
    let number = if page.number { number.to_string() } else { String::new() };
    let mut o = vec![];
    for (left, right, y, top) in [(&page.header, &date, 34., 8.), (&page.footer, &number, h - 26., h - 50.)] {
        // What is on the right takes what it needs, up to half the page, and the left has the rest.
        let all = w - 80.;
        let needs = f.width(&face, right) * size;
        let half = if needs > 0. { needs.min(all / 2.) } else { 0. };
        for (t, w, right) in [(left, if needs > 0. { all - half - 16. } else { all }, false), (right, half, true)] {
            if t.is_empty() {
                continue;
            }
            let x = |width: f32| if right { 40. + all - width } else { 40. };
            if !t.contains('\n') && f.width(&face, t) * size <= w + 0.01 {
                let shape = f.shape_text(&face, t);
                o.push(Command::Text { x: x(shape.width * size), y, size, color: 0x404040, shape, rotation: 0. });
                continue;
            }
            // In several lines, with smaller letters if they are many.
            // More letters than those do not fit even with the smallest.
            let t: String = t.chars().take(5000).collect();
            let mut run = [crate::text::Run { text: t, face: face.clone(), size, color: 0x404040, underline: false, strike: false, rise: 0. }];
            let lines = loop {
                let v = crate::text::compose(&run, Some(w), f32::MAX, f);
                if v.iter().map(|l| l.height()).sum::<f32>() <= ROOM || run[0].size <= 3.5 {
                    break v;
                }
                run[0].size -= 0.5;
            };
            let mut y = top;
            for l in &lines {
                l.paint(&run, x(l.width), y + l.asc, &mut o);
                y += l.height();
            }
        }
    }
    o
}
/// The most that a header or a footer of several lines takes.
const ROOM: f32 = 42.;

/// The notes of a slide, with their place on the paper: down to its foot if they do not fit in their box.
fn written(notes: &[Notes], page: &NotesPage, slide: usize, f: &mut Fonts) -> Option<(super::impress::rich::Rich, [f32; 4])> {
    let n = notes.get(slide).filter(|n| !n.text.trim().is_empty())?;
    let (w, h) = sheet();
    let (k, x, y) = fit(page.size, [0., 0., w, h]);
    let b = page.body;
    let top = y + b[1] * k;
    let r = super::impress::rich::layout(f, n, page.font.as_deref().unwrap_or("Carlito"), b[2] * k, page.letters * k);
    Some((r, [x + b[0] * k, top, b[2] * k, (b[3] * k).max(h - EDGE - top)]))
}
/// Room for the header and for the footer.
const EDGE: f32 = 54.;
fn rows_in(r: &super::impress::rich::Rich, room: f32) -> usize {
    ((room / r.step) as usize).max(1)
}
/// The pages with notes: of which of the chosen slides, and from which row of them. What does not fit
/// under its slide goes on in pages without it.
fn note_pages(notes: &[Notes], page: &NotesPage, selected: &[usize], f: &mut Fonts) -> Vec<(usize, usize)> {
    let mut v = vec![];
    for (k, i) in selected.iter().enumerate() {
        v.push((k, 0));
        if let Some((r, b)) = written(notes, page, *i, f) {
            let each = rows_in(&r, sheet().1 - 2. * EDGE);
            v.extend((rows_in(&r, b[3])..r.len()).step_by(each).map(|row| (k, row)));
        }
    }
    v
}
/// The notes of a slide from a row on.
fn notes_go_on((r, b): &(super::impress::rich::Rich, [f32; 4]), page: &NotesPage, slide: usize, row: usize, f: &mut Fonts) -> Page {
    let (w, h) = sheet();
    let mut p = Page { width: w, height: h, ..Default::default() };
    let end = (row + rows_in(r, h - 2. * EDGE)).min(r.len());
    r.paint(&mut p.commands, b[0], EDGE - row as f32 * r.step, 0x202020, row..end);
    p.commands.extend(notes_edges(page, slide, f));
    p
}

/// Output page `i` for the `selected` slides.
pub fn output(font: &dyn PageList, notes: &[Notes], page: &NotesPage, selected: &[usize], c: Content, i: usize, f: &mut Fonts) -> Option<Page> {
    let n = c.per_page();
    let mut chunk: Vec<_> = selected.iter().skip(i * n).take(n).filter_map(|j| font.page(*j)).collect();
    if chunk.is_empty() {
        return None;
    }
    if c == Content::Pages {
        let mut p = chunk.swap_remove(0).into_owned();
        render::for_paper(&mut p.commands);
        return Some(p);
    }
    let (w, h) = sheet();
    let mut p = Page { width: w, height: h, ..Default::default() };
    let frame = |p: &mut Page, k: f32, x: f32, y: f32, d: &Page| p.commands.extend(render::frame(x, y, d.width * k, d.height * k, 0.5, 0x808080));
    match c {
        Content::Notes => {
            let d = &*chunk[0];
            // The page of the notes master, on the paper of the country.
            let (kp, px, py) = fit(page.size, [0., 0., w, h]);
            let at = |b: [f32; 4]| [px + b[0] * kp, py + b[1] * kp, b[2] * kp, b[3] * kp];
            let (k, x, y) = fit((d.width, d.height), at(page.slide));
            put(&mut p, d, k, x, y);
            frame(&mut p, k, x, y, d);
            if let Some((r, b)) = written(notes, page, selected[i], f) {
                r.paint(&mut p.commands, b[0], b[1], 0x202020, 0..rows_in(&r, b[3]).min(r.len()));
            }
            p.commands.extend(notes_edges(page, selected[i], f));
        }
        Content::Booklet(_) => {
            // Three: one column with lines beside to write on. Four or six: two columns.
            let (cols, rows) = match n {
                1..=3 => (1, n),
                4..=6 => (2, n.div_ceil(2)),
                _ => (3, n.div_ceil(3)),
            };
            let (x0, y0, aw, ah) = (40., 48., w - 80., h - 96.);
            let lined = n == 3;
            let (cw, ch) = (if lined { aw * 0.5 } else { aw / cols as f32 }, ah / rows as f32);
            for (j, d) in chunk.iter().enumerate() {
                let (cx, cy) = (x0 + (j % cols) as f32 * cw, y0 + (j / cols) as f32 * ch);
                let (k, x, y) = fit((d.width, d.height), [cx + 8., cy + 8., cw - 16., ch - 16.]);
                put(&mut p, d, k, x, y);
                frame(&mut p, k, x, y, d);
                if lined {
                    let mut ly = y + 18.;
                    while ly < y + d.height * k {
                        p.commands.push(Command::Line { x0: x0 + aw * 0.55, y0: ly, x1: x0 + aw, y1: ly, thickness: 0.5, color: 0xA0A0A0, dash: render::Dash::Solid });
                        ly += 22.;
                    }
                }
            }
        }
        Content::Pages | Content::Outline => {}
    }
    if let Content::Booklet(_) = c {
        p.commands.extend(edges(&page.of_handouts(), i as i64 + 1, f));
    }
    Some(p)
}

/// Where the comments of a text go.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Comments {
    #[default]
    No,
    /// As notes of the PDF, to open with the mouse.
    Notes,
    /// Beside the text, which is made smaller.
    Margin,
    /// On pages of their own, after the text.
    End,
    /// Those pages and nothing else.
    Only,
}
impl Comments {
    pub const ALL: [Comments; 5] = [Comments::No, Comments::Notes, Comments::Margin, Comments::End, Comments::Only];
}
/// The odd pages (`Some(true)`) or the even ones, by their number in the document.
pub fn parity(v: Vec<usize>, odd: Option<bool>) -> Vec<usize> {
    match odd {
        Some(odd) => v.into_iter().filter(|i| (i % 2 == 0) == odd).collect(),
        None => v,
    }
}

/// Title and lines, with their level, of a slide.
pub type Topic = (String, Vec<(u8, String)>);

/// The pages that come out, before they go on the paper.
pub struct Source {
    pub font: Pages,
    pub notes: Arc<Vec<Notes>>,
    pub page: NotesPage,
    pub selected: Vec<usize>,
    pub content: Content,
    pub comments: Comments,
    /// Pages written for the occasion: the outline, or the comments.
    extra: Vec<Page>,
    /// With `Content::Notes`, what each page has: see `note_pages`.
    parts: Vec<(usize, usize)>,
    /// The last notes that went on in more pages, with their slide: laid out once for all of them.
    last: Mutex<Option<(usize, Arc<(super::impress::rich::Rich, [f32; 4])>)>>,
    /// Each page on several sheets.
    tiles: Option<Tiles>,
}
impl Source {
    pub fn new(font: Pages, notes: Arc<Vec<Notes>>, page: NotesPage, topics: &[Topic], selected: Vec<usize>, content: Content, comments: Comments, f: &mut Fonts) -> Source {
        let extra = match (content, comments) {
            (Content::Outline, _) => outline(topics, &selected, f),
            (_, Comments::End | Comments::Only) => comment_pages(font.ready().unwrap_or(&[]), &selected, f),
            _ => vec![],
        };
        let parts = if content == Content::Notes { note_pages(&notes, &page, &selected, f) } else { vec![] };
        Source { font, notes, page, selected, content, comments, extra, parts, last: Mutex::default(), tiles: None }
    }
    /// The page where the chosen one number `k` comes out.
    pub fn place(&self, k: usize) -> usize {
        match self.content {
            Content::Notes => self.parts.partition_point(|p| *p < (k, 0)),
            c => c.place(k),
        }
    }
    fn own(&self) -> usize {
        match self.content {
            _ if self.comments == Comments::Only => 0,
            Content::Outline => 0,
            Content::Notes => self.parts.len(),
            c => c.how_many(self.selected.len()),
        }
    }
    pub fn count(&self) -> usize {
        self.tiles.as_ref().map_or_else(|| self.whole(), Tiles::count)
    }
    fn whole(&self) -> usize {
        self.own() + self.extra.len()
    }
    /// Splits the pages, if that is how they go on the paper.
    pub fn for_paper(&mut self, s: &Sheets) {
        self.tiles = None;
        self.tiles = s.poster.map(|p| Tiles::new(p, s.size(), (0..self.whole()).filter_map(|i| self.size(i))));
    }
    /// They are the pages of the document, all of them and just as they are.
    pub fn as_is(&self) -> bool {
        self.tiles.is_none() && self.content == Content::Pages && matches!(self.comments, Comments::No | Comments::Notes) && self.selected.len() == self.font.len() && self.selected.iter().enumerate().all(|(k, i)| k == *i)
    }
    /// Size of a page that comes out, without making it.
    pub fn size(&self, i: usize) -> Option<(f32, f32)> {
        if let Some(t) = &self.tiles {
            return (i < t.count()).then(|| t.size());
        }
        let n = self.own();
        if i >= n {
            return self.extra.get(i - n).map(|p| (p.width, p.height));
        }
        match self.content {
            Content::Pages => self.font.size(*self.selected.get(i)?),
            _ => Some(sheet()),
        }
    }
    /// Pages of the document that go on that one.
    pub fn used_by(&self, i: usize) -> &[usize] {
        let i = self.tiles.as_ref().map_or(Some(i), |t| t.page_of(i)).unwrap_or(usize::MAX);
        let n = self.content.per_page();
        let i = if self.content == Content::Notes { self.parts.get(i).map_or(usize::MAX, |p| p.0) } else { i };
        if i >= self.own() { &[] } else { &self.selected[(i * n).min(self.selected.len())..((i + 1) * n).min(self.selected.len())] }
    }
    pub fn page(&self, i: usize, f: &mut Fonts) -> Option<Page> {
        match &self.tiles {
            Some(t) => t.sheet(i, &self.whole_page(t.page_of(i)?, f)?, f),
            None => self.whole_page(i, f),
        }
    }
    fn whole_page(&self, i: usize, f: &mut Fonts) -> Option<Page> {
        let n = self.own();
        if i >= n {
            return self.extra.get(i - n).cloned();
        }
        let i = match self.parts.get(i) {
            Some(&(k, 0)) => k,
            Some(&(k, row)) => {
                let slide = *self.selected.get(k)?;
                let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
                let there = match &*last {
                    Some((s, r)) if *s == slide => r.clone(),
                    _ => Arc::new(written(&self.notes, &self.page, slide, f)?),
                };
                *last = Some((slide, there.clone()));
                return Some(notes_go_on(&there, &self.page, slide, row, f));
            }
            None => i,
        };
        let p = output(&*self.font, &self.notes, &self.page, &self.selected, self.content, i, f)?;
        Some(if self.comments == Comments::Margin && self.content == Content::Pages { beside(&p, f) } else { p })
    }
}

/// A paragraph of a page written here.
struct Item {
    text: String,
    size: f32,
    bold: bool,
    left: f32,
    before: f32,
    color: u32,
}
/// Pages with those paragraphs, one after another.
fn flow(items: &[Item], f: &mut Fonts) -> Vec<Page> {
    const M: f32 = 56.;
    let (w, h) = sheet();
    let fresh = || Page { width: w, height: h, ..Default::default() };
    let mut v = vec![fresh()];
    let mut y = M;
    for it in items {
        let face = f.find("Carlito", it.bold, false);
        let run = [crate::text::Run { text: it.text.chars().take(50_000).collect(), face, size: it.size, color: it.color, underline: false, strike: false, rise: 0. }];
        let lines = crate::text::compose(&run, Some(w - 2. * M - it.left), f32::MAX, f);
        if y > M {
            y += it.before;
        }
        // A title does not stay alone at the foot of the page.
        if it.bold && y + 4. * it.size > h - M {
            y = h;
        }
        for l in lines {
            if y + l.height() > h - M {
                if v.len() >= 3000 {
                    return v;
                }
                v.push(fresh());
                y = M;
            }
            if let Some(p) = v.last_mut() {
                l.paint(&run, M + it.left, y + l.asc, &mut p.commands);
            }
            y += l.height();
        }
    }
    v
}
fn outline(topics: &[Topic], selected: &[usize], f: &mut Fonts) -> Vec<Page> {
    let mut v = vec![];
    for i in selected {
        let Some((title, lines)) = topics.get(*i) else { continue };
        v.push(Item { text: format!("{}. {}", i + 1, title.trim()), size: 14., bold: true, left: 0., before: 12., color: 0 });
        v.extend(lines.iter().filter(|l| !l.1.trim().is_empty()).map(|(level, s)| Item { text: format!("• {}", s.trim()), size: 11., bold: false, left: 18. + 16. * *level as f32, before: 2., color: 0x202020 }));
    }
    flow(&v, f)
}
/// Who wrote a comment and when, to go before it.
fn signature(c: &document::Comment) -> String {
    let day = c.date.get(..10).unwrap_or("");
    match (c.author.trim(), day) {
        (a, "") => a.to_string(),
        ("", d) => d.to_string(),
        (a, d) => format!("{a} · {d}"),
    }
}
fn comment_pages(font: &[Page], selected: &[usize], f: &mut Fonts) -> Vec<Page> {
    let mut v = vec![];
    for i in selected {
        let Some(p) = font.get(*i).filter(|p| !p.balloons.is_empty()) else { continue };
        v.push(Item { text: trf!("Página {}", i + 1), size: 13., bold: true, left: 0., before: 14., color: 0 });
        for g in &p.balloons {
            // Replies go further in.
            let left = if g.data.parent.is_some() { 24. } else { 8. };
            let s = signature(&g.data);
            if !s.is_empty() {
                v.push(Item { text: s, size: 9., bold: false, left, before: 6., color: 0x606060 });
            }
            v.push(Item { text: g.data.text.trim().to_string(), size: 11., bold: false, left, before: 1., color: 0 });
        }
    }
    if v.is_empty() {
        return vec![];
    }
    v.insert(0, Item { text: crate::lang::tr("Comentarios").to_string(), size: 17., bold: true, left: 0., before: 0., color: 0 });
    flow(&v, f)
}
/// The page made smaller, with its comments on the right.
fn beside(p: &Page, f: &mut Fonts) -> Page {
    if p.balloons.is_empty() {
        return p.clone();
    }
    const K: f32 = 0.74;
    let mut o = Page { width: p.width, height: p.height, ..Default::default() };
    let dy = p.height * (1. - K) / 2.;
    put(&mut o, p, K, 0., dy);
    let (x, w) = (p.width * K + 6., p.width * (1. - K) - 16.);
    o.commands.push(Command::Rect { x: p.width * K, y: 0., w: 0.5, h: p.height, color: 0xC0C0C0 });
    // The letters shrink until they all fit.
    let mut size = 8f32;
    let boxes = loop {
        let v: Vec<_> = p
            .balloons
            .iter()
            .map(|g| {
                let mut runs = vec![];
                let s = signature(&g.data);
                if !s.is_empty() {
                    runs.push(crate::text::Run { text: s + "\n", face: f.find("Carlito", true, false), size, color: 0x404040, underline: false, strike: false, rise: 0. });
                }
                runs.push(crate::text::Run { text: g.data.text.trim().chars().take(5000).collect(), face: f.find("Carlito", false, false), size, color: 0, underline: false, strike: false, rise: 0. });
                let lines = crate::text::compose(&runs, Some(w - 8.), f32::MAX, f);
                let h = lines.iter().map(|l| l.height()).sum::<f32>() + 6.;
                (g, runs, lines, h)
            })
            .collect();
        let all: f32 = v.iter().map(|b| b.3 + 4.).sum();
        if all <= p.height - 24. || size <= 3.5 {
            break v;
        }
        size -= 0.5;
    };
    // Each next to its place, pushed down by the one above and up by the ones below.
    let mut below: f32 = boxes.iter().map(|b| b.3 + 4.).sum();
    let mut top = 12f32;
    for (g, runs, lines, h) in &boxes {
        let mark = (g.x * K, (g.y + g.h) * K + dy);
        let y = (g.y * K + dy).min(p.height - 12. - below).max(top);
        o.commands.push(Command::Line { x0: mark.0, y0: mark.1, x1: x, y1: y + 6., thickness: 0.4, color: 0xB08000, dash: render::Dash::Dashed });
        o.commands.push(Command::Rect { x, y, w, h: *h, color: 0xFFF6D6 });
        o.commands.extend(render::frame(x, y, w, *h, 0.4, 0xB08000));
        let mut yy = y + 3.;
        for l in lines {
            l.paint(runs, x + 4., yy + l.asc, &mut o.commands);
            yy += l.height();
        }
        top = y + h + 4.;
        below -= h + 4.;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals() {
        assert_eq!(page_range("1-3, 5", 10, false).unwrap(), [0, 1, 2, 4]);
        assert_eq!(page_range(" 8- ", 10, false).unwrap(), [7, 8, 9]);
        assert_eq!(page_range("-2;10", 10, false).unwrap(), [0, 1, 9]);
        assert_eq!(page_range("3-1", 10, false).unwrap(), [2, 1, 0]);
        assert_eq!(page_range("2-99", 4, false).unwrap(), [1, 2, 3]);
        assert!(page_range("0", 4, false).is_err());
        assert!(page_range("a-b", 4, false).is_err());
        assert!(page_range("  ", 4, false).is_err());
        assert!(page_range("9", 4, false).unwrap_err().contains("entre 1 y 4"));
        assert_eq!(page_range("1-", 0, false).unwrap_err(), "no hay páginas");
        for (s, total) in [("1-", 0), ("a", 4), ("0", 4), ("9", 4)] {
            let e = page_range(s, total, true).unwrap_err();
            assert!(e.contains("diapositiva") && !e.contains("página"), "{e}");
        }
    }

    fn slide(n: u32) -> Page {
        let mut p = Page { width: 720., height: 405., ..Default::default() };
        p.commands.push(Command::Rect { x: 10., y: 10., w: 100., h: 50., color: n });
        p.links.push(PageLink { turn: 0., bbox: [0., 0., 720., 405.], target: "https://a.b".into() });
        p
    }

    #[test]
    fn notes_and_handouts() {
        let d: Vec<Page> = (0..7).map(slide).collect();
        let notes: Vec<Notes> = (0..7).map(|i| Notes::from(format!("Nota {i} ").repeat(40).trim())).collect();
        let look = NotesPage { header: "Course".into(), number: true, ..Default::default() };
        let mut f = Fonts::default();
        let selected: Vec<usize> = (0..7).collect();
        assert_eq!(output(&d, &notes, &look, &selected, Content::Pages, 2, &mut f).unwrap().commands.len(), 1);
        let p = output(&d, &notes, &look, &selected, Content::Notes, 3, &mut f).unwrap();
        assert_eq!((p.width, p.height), sheet());
        // The slide fits on top, whole and scaled, with its link in place.
        let Some(Command::Rect { w, color: 3, .. }) = p.commands.iter().find(|o| matches!(o, Command::Rect { .. })) else { panic!() };
        assert!((w - p.links[0].bbox[2] * 100. / 720.).abs() < 0.1);
        assert!((p.links[0].bbox[2] - look.slide[2] * sheet().0 / look.size.0).abs() < 0.1);
        let texts = p.commands.iter().filter(|o| matches!(o, Command::Text { .. })).count();
        assert!(texts > 3, "las notas van debajo, en varias líneas");
        // The number is that of the slide, whatever else is printed.
        let number = |look: &NotesPage, selected: &[usize], i: usize, f: &mut Fonts| {
            let p = output(&d, &notes, look, selected, Content::Notes, i, f).unwrap();
            p.commands.iter().rev().find_map(|o| if let Command::Text { shape, .. } = o { Some(shape.text.to_string()) } else { None }).unwrap()
        };
        assert_eq!(number(&look, &[2, 5], 1, &mut f), "6");
        assert_eq!(number(&NotesPage { first: 10, numbers: vec![0, 3, 4], ..look.clone() }, &[1, 2], 0, &mut f), "13");
        // Six per page: 7 give 2 pages, the second with a single slide.
        let c = Content::Booklet(6);
        assert_eq!((c.how_many(7), c.place(6)), (2, 1));
        // With the header, and the number of the page and not that of a slide.
        let p = output(&d, &notes, &NotesPage { first: 10, ..look.clone() }, &selected, c, 1, &mut f).unwrap();
        let texts: Vec<String> = p.commands.iter().filter_map(|o| if let Command::Text { shape, .. } = o { Some(shape.text.to_string()) } else { None }).collect();
        assert!(texts.contains(&"Course".to_string()) && texts.last().unwrap() == "2", "{texts:?}");
        // Nine: three columns.
        let q = output(&d, &notes, &look, &selected, Content::Booklet(9), 0, &mut f).unwrap();
        assert_eq!(q.commands.iter().filter(|o| matches!(o, Command::Rect { w, .. } if (*w - q.links[0].bbox[2] * 100. / 720.).abs() < 0.1)).count(), 7);
        let p = output(&d, &notes, &look, &selected, c, 1, &mut f).unwrap();
        assert_eq!(p.commands.iter().filter(|o| matches!(o, Command::Rect { .. })).count(), 1);
        assert!(output(&d, &notes, &look, &selected, c, 2, &mut f).is_none());
        // Three per page come with lines to write on.
        let p = output(&d, &notes, &look, &selected, Content::Booklet(3), 0, &mut f).unwrap();
        assert!(p.commands.iter().filter(|o| matches!(o, Command::Line { thickness, .. } if *thickness == 0.5)).count() > 12);
    }

    #[test]
    fn long_notes_go_on_in_other_pages() {
        let mut f = Fonts::default();
        let long: Vec<String> = (0..300).map(|i| format!("Line {i}.")).collect();
        let notes: Vec<Notes> = ["short", &long.join("\n"), "", "last"].map(Notes::from).into();
        let font: Pages = Arc::new((0..4).map(slide).collect::<Vec<_>>());
        let src = Source::new(font, Arc::new(notes), NotesPage { number: true, ..Default::default() }, &[], vec![0, 1, 2, 3], Content::Notes, Comments::No, &mut f);
        let n = src.count();
        assert!(n > 6 && n < 20, "{n}");
        let texts = |i: usize, f: &mut Fonts| -> Vec<(f32, String)> {
            src.page(i, f).unwrap().commands.iter().filter_map(|o| if let Command::Text { shape, y, .. } = o { Some((*y, shape.text.trim().to_string())) } else { None }).collect()
        };
        // Each line once, in order, inside the paper; and the number of the slide in all of them.
        let mut seen = vec![];
        for i in 1..n - 2 {
            let mut v = texts(i, &mut f);
            assert_eq!(v.pop().unwrap().1, "2");
            assert!(v.iter().all(|t| t.0 > 40. && t.0 < sheet().1 - 40.));
            assert_eq!(src.used_by(i), [1]);
            seen.extend(v.into_iter().map(|t| t.1).filter(|t| t.starts_with("Line")));
        }
        assert_eq!(seen, long);
        assert_eq!((0..4).map(|k| src.place(k)).collect::<Vec<_>>(), [0, 1, n - 2, n - 1]);
        assert!(texts(n - 1, &mut f).iter().any(|t| t.1 == "last") && src.page(n, &mut f).is_none());
    }
    /// The one on the right is not written over, nothing leaves the paper and no word is missing.
    #[test]
    fn long_headers_have_several_lines() {
        use presentation::edit::FooterDate;
        let mut f = Fonts::default();
        let (w, h) = sheet();
        for n in [3, 25, 60, 150] {
            let words: Vec<String> = (0..n).map(|i| format!("word{i}")).collect();
            let page = NotesPage { header: words.join(" "), footer: words.join(" "), date: Some(FooterDate::Fixed("30 December 2026".into())), number: true, ..Default::default() };
            for of in [notes_edges(&page, 0, &mut f), edges(&page.of_handouts(), 1, &mut f)] {
                let t: Vec<(f32, f32, f32, f32, String)> = of.iter().filter_map(|c| if let Command::Text { x, y, size, shape, .. } = c { Some((*x, *y, x + shape.width * size - if shape.text.ends_with(' ') { size * 0.2 } else { 0. }, *size, shape.text.trim().to_string())) } else { None }).collect();
                assert!(t.iter().all(|t| t.0 >= 39. && t.2 <= w - 39. && (t.1 > 6. && t.1 < EDGE || t.1 > h - EDGE && t.1 < h - 6.)), "{n}: {t:?}");
                for head in [true, false] {
                    let own: Vec<_> = t.iter().filter(|t| (t.1 < EDGE) == head).collect();
                    let all: Vec<&str> = own.iter().flat_map(|t| t.4.split(' ')).filter(|s| s.starts_with("word")).collect();
                    assert_eq!(all, words);
                    let right = own.iter().find(|t| !t.4.contains("word")).unwrap();
                    assert!(own.iter().filter(|t| t.4.contains("word")).all(|t| t.2 < right.0), "{n}: {own:?}");
                }
            }
        }
    }

    #[test]
    fn scales_everything() {
        let mut g = render::Figure { contours: vec![(vec![(1., 1.), (2., 2.)], false)], stroke: Some(render::Stroke { thickness: 2., color: 0, alpha: 1., dash: render::Dash::Solid, cap: Default::default(), join: Default::default() }), ..Default::default() };
        let mut o = Command::Figure(Box::new(g.clone()));
        scale_cmd(&mut o, 0.5, 10., 20.);
        g.transform(&|q| (q.0 * 0.5 + 10., q.1 * 0.5 + 20.));
        let Command::Figure(h) = o else { panic!() };
        assert_eq!(h.contours, g.contours);
        assert_eq!(h.stroke.unwrap().thickness, 1.);
        assert_eq!(fit((200., 100.), [0., 0., 100., 100.]), (0.5, 0., 25.));
    }

    fn commented(n: usize, text: &str) -> Page {
        let mut p = Page { width: 595., height: 842., ..Default::default() };
        p.balloons = (0..n).map(|i| layout::Balloon { x: 100., y: 100. + i as f32, h: 12., comment: i, data: Arc::new(document::Comment { author: "Ana".into(), date: "2026-01-02T10:00:00Z".into(), text: text.into(), ..Default::default() }) }).collect();
        p
    }
    #[test]
    fn comments_in_the_margin_never_leave_the_page() {
        let mut f = Fonts::default();
        for (n, text) in [(1, "Corto"), (12, "Uno que ocupa varias líneas en una columna estrecha como la del margen")] {
            let p = beside(&commented(n, text), &mut f);
            assert_eq!((p.width, p.height), (595., 842.));
            let bottom = p.commands.iter().filter_map(|o| if let Command::Text { y, .. } = o { Some(*y) } else { None }).fold(0f32, f32::max);
            assert!(bottom > 0. && bottom < 842., "{bottom}");
            assert_eq!(p.commands.iter().filter(|o| matches!(o, Command::Rect { color: 0xFFF6D6, .. })).count(), n);
        }
        // A page without comments stays as it is.
        assert!(beside(&commented(0, ""), &mut f).commands.is_empty());
    }
    #[test]
    fn comments_and_outline_on_their_own_pages() {
        let mut f = Fonts::default();
        let font = Arc::new(vec![commented(0, ""), commented(2, "Texto")]);
        let s = |c, f: &mut Fonts| Source::new(font.clone(), Arc::default(), Default::default(), &[], vec![0, 1], Content::Pages, c, f);
        assert_eq!((s(Comments::No, &mut f).count(), s(Comments::End, &mut f).count(), s(Comments::Only, &mut f).count()), (2, 3, 1));
        assert!(s(Comments::No, &mut f).as_is() && !s(Comments::End, &mut f).as_is() && !s(Comments::Margin, &mut f).as_is());
        let topics: Vec<Topic> = (0..60).map(|i| (format!("Título {i}"), vec![(0, "Uno".into()), (1, "Dos".into())])).collect();
        let o = Source::new(Arc::new(vec![Page::default(); 60]), Arc::default(), Default::default(), &topics, (0..60).collect(), Content::Outline, Comments::No, &mut f);
        assert!(o.count() > 2 && o.page(0, &mut f).unwrap().commands.len() > 20 && o.page(o.count(), &mut f).is_none());
    }
    #[test]
    fn odd_and_even() {
        assert_eq!(parity(vec![0, 1, 2, 5], Some(true)), [0, 2]);
        assert_eq!(parity(vec![0, 1, 2, 5], Some(false)), [1, 5]);
        assert_eq!(parity(vec![3], None), [3]);
    }
}
