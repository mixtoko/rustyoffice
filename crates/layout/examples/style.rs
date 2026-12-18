//! Changes the size of the most used paragraph style and times what the editor does: the
//! visible pages first (a glimpse from the nearest milestone) and then the whole document.
use document::edit::Editor;
use std::time::Instant;

fn main() {
    for f in std::env::args_os().skip(1) {
        let Ok(mut e) = std::fs::read(&f).map_err(|e| e.to_string()).and_then(Editor::new) else {
            println!("no editable");
            continue;
        };
        let mut fu = render::Fonts::default();
        let t = Instant::now();
        let (p, h) = layout::layout_editable(&e.doc, &mut fu);
        let before = t.elapsed().as_secs_f32() * 1000.;
        let Some(x) = e.list_styles().into_iter().filter(|x| !x.character).max_by_key(|x| x.uses) else { continue };
        let mut d = x.data.clone();
        d.size += 2.;
        let s = e.start();
        let t = Instant::now();
        e.modify_style((s, s), &x.id, &d).unwrap();
        e.take_change();
        let change = t.elapsed().as_secs_f32() * 1000.;
        let half = p.len() / 2;
        let t = Instant::now();
        let v = layout::preview(&e.doc, &mut fu, half, 3, &h).map_or(0, |x| x.1.len());
        let view = t.elapsed().as_secs_f32() * 1000.;
        let t = Instant::now();
        let (q, _) = layout::layout_editable(&e.doc, &mut fu);
        let all = t.elapsed().as_secs_f32() * 1000.;
        println!("{} páginas ({before:.0} ms); estilo con {} usos: cambio {change:.1} ms, {v} páginas visibles {view:.1} ms, todo en segundo plano {all:.0} ms -> {} páginas", p.len(), x.uses, q.len());
    }
}
