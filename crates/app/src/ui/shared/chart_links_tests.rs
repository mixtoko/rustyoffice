use super::super::super::tests::Bench;
use super::*;
use crate::clip::{self, Memory, Offer};
use crate::ui::impress::paste_special::{Kind, Special};
use ooxml::chart::preset;
use ooxml::Package;

const TARGET: &str = "libro%20de%20a%C3%B1o.xlsx";

/// A workbook with a chart, saved in `path` if there is one, and the chart copied.
fn copied(path: Option<&Path>, kind: usize) -> (Bench, Memory) {
    let mut b = Bench::new();
    b.action(Action::New);
    b.paint();
    b.app.edit(|e, v| {
        let t = [["", "Norte"], ["ene", "3"], ["feb", "5"]];
        e.write(&mut v.workbook, 0, t.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect())?;
        e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 2, c1: 1 }, kind)
    });
    if let Some(p) = path {
        save(&mut b, p);
    }
    b.paint();
    b.app.sheet_view().unwrap().selected = Some(0);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    let m = Memory(Some(Offer::new(s, b.app.take_extra())));
    (b, m)
}
fn save(b: &mut Bench, p: &Path) {
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, p.to_path_buf());
}
/// Writes in the cell of the first value, and saves.
fn change(b: &mut Bench, value: &str, p: &Path) {
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(1, 1, value.into())])).unwrap();
    save(b, p);
}
fn blank(slides: bool) -> Bench {
    let mut b = Bench::new();
    if slides { b.app.new_presentation() } else { b.app.new_document() }
    b.paint();
    b
}
fn paste(b: &mut Bench, m: &mut Memory, k: Kind) {
    let ask = if matches!(b.app.view(), Some(View::Word(_))) { Action::Shared(Cmd::PasteSpecial(Special::Ask)) } else { crate::ui::impress::deck::deck(crate::ui::impress::DeckCmd::PasteSpecial) };
    assert_eq!(b.app.make(ask), Some(WindowCommand::Paste));
    b.app.paste_from(m);
    b.paint();
    let names = [Kind::Chart, Kind::Linked, Kind::Picture];
    b.app.dialog_action(Act::Choose(10, names.iter().position(|n| *n == k).unwrap() as u16));
    b.app.dialog_action(Act::Accept);
    let a = b.app.shared.chosen.take().expect("something chosen");
    assert_eq!(b.app.make(a), Some(WindowCommand::Paste));
    b.app.paste_from(m);
    b.paint();
}
fn links(b: &mut Bench) -> Vec<(ChartPlace, String)> {
    let v = b.app.linked_charts();
    let v = v.unwrap_or_else(|| panic!("{:?} {}", b.app.tabs[0].path, note(b)));
    v.into_iter().map(|(at, l)| (at, l.target)).collect()
}
fn chart(b: &mut Bench) -> Chart {
    let at = links(b)[0].0;
    b.app.chart_of(at).unwrap()
}
fn first(b: &mut Bench) -> Option<f64> {
    chart(b).series().next().unwrap().values[0]
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}
fn said(b: &Bench) -> String {
    b.app.dialog.as_ref().and_then(|d| d.note.clone()).unwrap_or_default()
}
fn list(b: &mut Bench) {
    b.app.make(Action::Shared(Cmd::ChartLinks(LinkOp::List)));
    b.paint();
    assert!(b.app.dialog.is_some(), "{}", note(b));
}
fn read_now(b: &mut Bench) {
    b.wait_for(|e| matches!(e, Event::Brought(m) if matches!(*m.2, Read::Charts(_))));
    b.paint();
}
fn update(b: &mut Bench) -> String {
    list(b);
    b.app.dialog_action(Act::Button(UPDATE));
    if said(b).is_empty() {
        read_now(b);
    }
    let s = said(b);
    b.app.dialog_action(Act::Cancel);
    s
}
fn open(p: &Path) -> Bench {
    let mut b = Bench::new();
    b.app.open(p.to_path_buf());
    b.wait();
    b.paint();
    b
}
fn values(g: &Chart) -> Vec<Option<f64>> {
    g.series().next().unwrap().values.clone()
}

#[test]
fn it_reads_its_workbook_only_when_asked_and_in_any_format() {
    let dir = testdir::TempDir::new("chart-links");
    let book = dir.join("libro de año.xlsx");
    for kind in [preset::LINES, preset::COUNT + 1] {
        for name in ["t.docx", "t.odt", "t.pptx", "t.odp", "t.odg"] {
            let (mut c, mut m) = copied(Some(&book), kind);
            let mut b = blank(name.ends_with('p') || name.contains("pp"));
            if name.ends_with(".odg") {
                b = Bench::new();
                b.app.new_drawing();
                b.paint();
            }
            paste(&mut b, &mut m, Kind::Linked);
            let all = links(&mut b);
            assert_eq!(all.len(), 1, "{name} {}", note(&b));
            assert!(all[0].1.starts_with("file:///") && all[0].1.ends_with(TARGET), "{}", all[0].1);
            let refs = chart(&mut b).series().next().unwrap().refs.clone();
            assert!(refs[2].as_deref().unwrap().starts_with("'[libro de año.xlsx]"), "{refs:?}");
            save(&mut b, &dir.join(name));
            change(&mut c, "30", &book);
            // Opened again it is as it was saved, and it does not become changed by it.
            let mut b = open(&dir.join(name));
            assert_eq!((first(&mut b), chart(&mut b).series().next().unwrap().refs.clone(), links(&mut b)[0].1.clone()), (Some(3.), refs.clone(), all[0].1.clone()), "{name}");
            assert_eq!(update(&mut b), "1 gráfico actualizado", "{name}");
            assert_eq!((first(&mut b), chart(&mut b).series().next().unwrap().refs.clone()), (Some(30.), refs), "{name}");
            // One step, and with nothing new, none.
            b.app.make(Action::Undo);
            assert_eq!(first(&mut b), Some(3.), "{name}");
            b.app.make(Action::Redo);
            assert_eq!(first(&mut b), Some(30.), "{name}");
            save(&mut b, &dir.join(name));
            assert_eq!(update(&mut b), "1 gráfico actualizado");
            // In the color of the errors it would seem that it went wrong.
            b.paint();
            assert_eq!(b.pixels_of(b.app.wrong_color()), 0);
            assert!(!b.app.tabs[0].is_modified(), "{name}");
            // Without the workbook it goes on as it is.
            std::fs::remove_file(&book).unwrap();
            let mut b = open(&dir.join(name));
            list(&mut b);
            b.app.dialog_action(Act::Button(UPDATE));
            assert!(said(&b).contains("Ninguno de esos libros"), "{name} {}", said(&b));
            b.paint();
            assert!(b.pixels_of(b.app.wrong_color()) > 0);
            b.app.dialog_action(Act::Cancel);
            assert_eq!((first(&mut b), b.app.tabs[0].is_modified()), (Some(30.), false), "{name}");
            // And with its data inside there is no link left, nor a trace of the path.
            list(&mut b);
            b.app.dialog_action(Act::Button(BREAK));
            assert_eq!(said(&b), "1 gráfico con sus datos dentro", "{name}");
            b.app.dialog_action(Act::Cancel);
            assert!(links(&mut b).is_empty());
            let after = dir.join(&format!("roto-{name}"));
            save(&mut b, &after);
            let mut b = open(&after);
            assert!(links(&mut b).is_empty(), "{name}");
            {
                let mut q = Package::from_bytes(std::fs::read(&after).unwrap()).unwrap();
                let names: Vec<String> = q.names().map(String::from).collect();
                for n in names {
                    let p = q.part(&n).unwrap();
                    assert!(!String::from_utf8_lossy(&p).contains("a%C3%B1o") && !String::from_utf8_lossy(&p).contains("chartLink"), "{name} {n}");
                }
            }
            b.app.make(Action::Undo);
        }
    }
}
#[test]
fn a_workbook_without_a_file_cannot_be_linked() {
    let (_c, mut m) = copied(None, preset::LINES);
    for slides in [false, true] {
        let mut b = blank(slides);
        paste(&mut b, &mut m, Kind::Linked);
        assert!(links(&mut b).is_empty() && note(&b).contains("Guarda antes el libro"), "{}", note(&b));
        // The other ways are the usual ones.
        paste(&mut b, &mut m, Kind::Chart);
        let place = b.app.chart_place();
        assert!(links(&mut b).is_empty() && (slides == place.is_some() || !slides));
        paste(&mut b, &mut m, Kind::Picture);
        assert!(!note(&b).contains("No se ha podido"), "{}", note(&b));
    }
}
/// The document says the path: whatever it says, nothing else than a workbook of this computer is read.
#[test]
fn what_is_not_a_workbook_of_this_computer_is_not_read() {
    let dir = testdir::TempDir::new("chart-links-no");
    let book = dir.join("libro.xlsx");
    let (_c, mut m) = copied(Some(&book), preset::LINES);
    let mut b = blank(false);
    paste(&mut b, &mut m, Kind::Linked);
    let doc = b.app.writer_editor(|e| e.bytes().unwrap()).unwrap();
    let good = links(&mut b)[0].1.clone();
    std::fs::write(dir.join("program.xlsx"), b"#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("garbage.xlsx"), b"PK\x03\x04 nothing").unwrap();
    std::fs::write(dir.join("text.txt"), b"1").unwrap();
    std::fs::create_dir(dir.join("folder.xlsx")).unwrap();
    std::fs::File::create(dir.join("huge.xlsx")).unwrap().set_len(300 << 20).unwrap();
    let here = good.strip_suffix("libro.xlsx").unwrap().to_string();
    let mut all: Vec<String> = ["program.xlsx", "garbage.xlsx", "text.txt", "folder.xlsx", "huge.xlsx", "missing.xlsx"].iter().map(|n| format!("{here}{n}")).collect();
    all.extend(["http://127.0.0.1:9/a.xlsx", "https://a.example/a.xlsx", "file://server/share/a.xlsx", "file:////server/share/a.xlsx", "//server/a.xlsx", "\\\\server\\a.xlsx", "smb://server/a.xlsx", "file:///dev/zero", "file:///proc/self/environ", "", "#", "javascript:1"].map(String::from));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.xlsx")).unwrap();
        all.push(format!("{here}zero.xlsx"));
    }
    for t in all {
        let mut q = Package::from_bytes(doc.clone()).unwrap();
        let n = q.names().find(|n| n.contains("charts/_rels")).unwrap().to_string();
        let x = String::from_utf8(q.part(&n).unwrap()).unwrap();
        assert!(x.contains(&good));
        q.set(&n, x.replace(&good, &t).into_bytes());
        std::fs::write(dir.join("t.docx"), q.write().unwrap()).unwrap();
        let mut b = open(&dir.join("t.docx"));
        let before = chart(&mut b);
        let clock = testdir::CpuTimer::start();
        let s = update(&mut b);
        assert!(!s.is_empty() && !s.contains("actualizado"), "{t}: {s}");
        assert!(clock.elapsed().as_secs_f32() < 5., "{t}: {:?}", clock.elapsed());
        assert_eq!((chart(&mut b), b.app.tabs[0].is_modified(), links(&mut b)[0].1.clone()), (before, false, t.clone()), "{t}");
    }
}
#[test]
fn another_source_a_lost_sheet_and_one_changed_meanwhile() {
    let dir = testdir::TempDir::new("chart-links-source");
    let (one, two) = (dir.join("uno.xlsx"), dir.join("dos.xlsx"));
    let (mut c, mut m) = copied(Some(&one), preset::COLUMNS);
    change(&mut c, "8", &two);
    for slides in [false, true] {
        let mut b = blank(slides);
        paste(&mut b, &mut m, Kind::Linked);
        paste(&mut b, &mut m, Kind::Linked);
        assert_eq!(links(&mut b).len(), 2);
        list(&mut b);
        let Some(WindowCommand::Files(id, what @ FilesFor::Link)) = b.app.make(Action::Dialog(Act::Button(SOURCE))) else { panic!("asks for a file") };
        b.app.handle_event(Event::Files(id, what, vec![two.clone()]));
        read_now(&mut b);
        assert_eq!(said(&b), "2 gráficos actualizados");
        b.app.dialog_action(Act::Cancel);
        assert!(links(&mut b).iter().all(|l| l.1.ends_with("/dos.xlsx")) && first(&mut b) == Some(8.));
        assert_eq!(chart(&mut b).series().next().unwrap().refs[2].as_deref().map(|r| r.starts_with("[dos.xlsx]")), Some(true));
        // Both at once are one step.
        b.app.make(Action::Undo);
        assert!(links(&mut b).iter().all(|l| l.1.ends_with("/uno.xlsx")) && first(&mut b) == Some(3.));
        // Undone while it is read: what comes is for another chart.
        list(&mut b);
        b.app.dialog_action(Act::Button(UPDATE));
        let v = links(&mut b);
        assert!(b.app.break_charts(&[v[0].0]) == Ok((1, 0)));
        read_now(&mut b);
        assert!(said(&b).contains("ha cambiado mientras se leía"), "{}", said(&b));
        b.app.dialog_action(Act::Cancel);
        assert_eq!(links(&mut b).len(), 1);
    }
    // A sheet that is not there any more.
    let mut b = blank(false);
    paste(&mut b, &mut m, Kind::Linked);
    c.app.edit(|e, v| e.rename(&mut v.workbook, 0, "Otra")).unwrap();
    save(&mut c, &one);
    let s = update(&mut b);
    assert!(s.contains("ya no tiene la hoja") && s.contains("Se queda lo que hay"), "{s}");
    assert_eq!(first(&mut b), Some(3.));
}
/// Those of several workbooks are asked about with their paths before any is read.
#[test]
fn all_at_once_after_seeing_every_path() {
    let dir = testdir::TempDir::new("chart-links-all");
    let mut b = blank(false);
    for i in 0..9 {
        let (_c, mut m) = copied(Some(&dir.join(&format!("libro {i}.xlsx"))), preset::LINES);
        paste(&mut b, &mut m, Kind::Linked);
    }
    list(&mut b);
    b.app.dialog_action(Act::Button(ALL));
    b.paint();
    assert!(b.app.brought.busy.is_none());
    let mut asked = 0;
    while b.app.brought.busy.is_none() {
        b.app.dialog_action(Act::Accept);
        b.paint();
        asked += 1;
        assert!(asked < 10);
    }
    assert!(asked > 1);
    read_now(&mut b);
    assert_eq!(said(&b), "9 gráficos actualizados");
}
/// The data is not here to be typed, and any other change leaves the link.
#[test]
fn the_dialog_of_the_chart_says_where_its_data_is() {
    use crate::ui::dialog::Open;
    let dir = testdir::TempDir::new("chart-links-dialog");
    let (_c, mut m) = copied(Some(&dir.join("libro.xlsx")), preset::LINES);
    let mut b = blank(true);
    paste(&mut b, &mut m, Kind::Linked);
    let (at, was) = (links(&mut b)[0].0, chart(&mut b));
    assert!(b.app.chart_place() == Some(at));
    assert_eq!(b.app.chart_link_choices().len(), 2);
    b.app.make(Action::Dialog(Act::Open(Open::Chart)));
    b.app.dialog_action(Act::Choose(0, 0));
    b.paint();
    b.app.dialog_action(Act::Choose(10, preset::COLUMNS as u16));
    b.app.dialog_action(Act::Accept);
    let now = chart(&mut b);
    assert_eq!((values(&now), now.series().next().unwrap().refs.clone(), links(&mut b).len()), (values(&was), was.series().next().unwrap().refs.clone(), 1));
    b.app.make(Action::Shared(Cmd::ChartLinks(LinkOp::Break)));
    assert!(links(&mut b).is_empty() && note(&b).contains("datos dentro"), "{}", note(&b));
    let (g, book) = {
        let ChartPlace::Slide(i, Some(id)) = at else { panic!() };
        let f = &mut b.app.fonts;
        let View::Slides(v) = &mut b.app.tabs[0].view else { panic!() };
        v.editor.as_mut().unwrap().chart(i, id, f).unwrap()
    };
    assert_eq!(values(&g), values(&was));
    let l = ::spreadsheet::Workbook::from_package(&mut Package::from_bytes(book.unwrap()).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 2, 1), "5");
    // For the rest of programs what was copied is as before.
    assert_eq!(m.0.as_ref().unwrap().formats().collect::<Vec<_>>(), [clip::SHAPES, clip::PNG]);
}

/// The document with its only linked chart `n` times: `spread` puts each one on a slide of its own, and `books`
/// gives each one another workbook.
fn many(doc: Vec<u8>, n: usize, spread: bool, books: bool) -> Vec<u8> {
    let mut q = Package::from_bytes(doc).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let chart = names.iter().find(|n| n.contains("/charts/chart") && n.ends_with(".xml")).unwrap().clone();
    let (dir, file) = chart.rsplit_once('/').unwrap();
    let rels = format!("{dir}/_rels/{file}.rels");
    let (xml, chart_rels) = (text(&mut q, &chart), text(&mut q, &rels));
    let host = names.iter().find(|n| *n == "word/document.xml" || n.starts_with("ppt/slides/slide")).unwrap().clone();
    let host_rels = ooxml::parts::rels_path(&host);
    let (body, links) = (text(&mut q, &host), text(&mut q, &host_rels));
    let link = links.split("<Relationship ").find(|r| r.contains("/charts/")).map(|r| format!("<Relationship {}/>", r.split("/>").next().unwrap())).unwrap();
    let id = link.split("Id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let other = |k: usize| chart_rels.replace(".xlsx", &if books { format!("-{k}.xlsx") } else { ".xlsx".into() });
    let mut types = text(&mut q, "[Content_Types].xml");
    let mut over = String::new();
    for k in 0..n {
        let p = format!("{dir}/chart9{k}.xml");
        over += &format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>");
        q.set(&p, xml.clone().into_bytes());
        q.set(&ooxml::parts::rels_path(&p), other(k).into_bytes());
    }
    let leads = |k: usize, id: &str| {
        let l = link.replace(&chart_rels_name(&link), &format!("chart9{k}.xml"));
        l.replace(&format!("Id=\"{}\"", l.split("Id=\"").nth(1).unwrap().split('"').next().unwrap()), &format!("Id=\"{id}\""))
    };
    let (open, close) = if host.starts_with("word") { ("<w:p", "</w:p>") } else { ("<p:graphicFrame", "</p:graphicFrame>") };
    let at = body.find(&format!("\"{id}\"")).unwrap();
    let from = body[..at].match_indices(open).filter(|m| body[m.0 + open.len()..].starts_with(['>', ' '])).last().unwrap().0;
    let to = at + body[at..].find(close).unwrap() + close.len();
    let one = &body[from..to];
    if spread && host.starts_with("ppt") {
        let (mut list, mut main) = (String::new(), text(&mut q, "ppt/_rels/presentation.xml.rels"));
        for k in 0..n {
            let p = format!("ppt/slides/slide9{k}.xml");
            q.set(&p, body.clone().into_bytes());
            q.set(&ooxml::parts::rels_path(&p), links.replace(&link, &leads(k, &id)).into_bytes());
            over += &format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>");
            list += &format!("<p:sldId id=\"{}\" r:id=\"rIdS{k}\"/>", 5000 + k);
            main = main.replace("</Relationships>", &format!("<Relationship Id=\"rIdS{k}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide9{k}.xml\"/></Relationships>"));
        }
        let pres = text(&mut q, "ppt/presentation.xml");
        let (a, b) = (pres.find("<p:sldIdLst>").unwrap() + 12, pres.find("</p:sldIdLst>").unwrap());
        q.set("ppt/presentation.xml", format!("{}{list}{}", &pres[..a], &pres[b..]).into_bytes());
        q.set("ppt/_rels/presentation.xml.rels", main.into_bytes());
    } else {
        let words = if host.starts_with("word") { "<w:p><w:r><w:t>Some words of a long document, before each chart.</w:t></w:r></w:p>".repeat(5) } else { String::new() };
        let all: String = (0..n).map(|k| format!("{}{words}", one.replace(&format!("\"{id}\""), &format!("\"rIdC{k}\"")).replacen(" id=\"", &format!(" id=\"{}", k + 1), 1))).collect();
        q.set(&host, format!("{}{all}{}", &body[..from], &body[to..]).into_bytes());
        q.set(&host_rels, links.replace("</Relationships>", &format!("{}</Relationships>", (0..n).map(|k| leads(k, &format!("rIdC{k}"))).collect::<String>())).into_bytes());
    }
    types = types.replace("</Types>", &format!("{over}</Types>"));
    q.set("[Content_Types].xml", types.into_bytes());
    q.write().unwrap()
}
fn chart_rels_name(link: &str) -> String {
    link.split("/charts/").nth(1).unwrap().split('"').next().unwrap().to_string()
}

/// A document in `dir` with `n` charts, linked to `libro.xlsx` or to another workbook each, and that workbook changed
/// since they were pasted.
fn with_many(dir: &testdir::TempDir, n: usize, slides: bool, spread: bool, books: bool) -> Bench {
    let book = dir.join("libro.xlsx");
    let (mut c, mut m) = copied(Some(&book), preset::LINES);
    let mut b = blank(slides);
    paste(&mut b, &mut m, Kind::Linked);
    change(&mut c, "30", &book);
    let p = dir.join(if slides { "t.pptx" } else { "t.docx" });
    save(&mut b, &p);
    std::fs::write(&p, many(std::fs::read(&p).unwrap(), n, spread, books)).unwrap();
    let mut b = open(&p);
    assert_eq!(links(&mut b).len(), n);
    b
}
fn firsts(b: &mut Bench) -> Vec<Option<f64>> {
    let all = b.app.linked_charts().unwrap();
    b.app.charts_of(&all, &mut MOST_READ.clone()).into_iter().map(|g| g.unwrap().series().next().unwrap().values[0]).collect()
}
/// What is read when the charts are updated, by the file that was seen.
fn jobs(b: &mut Bench, file: PathBuf) -> Vec<Job> {
    let all = b.app.linked_charts().unwrap();
    let charts = b.app.charts_of(&all, &mut MOST_READ.clone());
    let target = all[0].1.target.clone();
    // As the application gives it: on a Mac the folder of what is temporary is behind a link.
    // On Windows the real path begins with `\\?\`, which the application never gives.
    let file = if cfg!(windows) { file } else { file.parent().unwrap().canonicalize().unwrap().join(file.file_name().unwrap()) };
    vec![Job { target, file, new: None, charts: all.into_iter().zip(charts).map(|((at, l), g)| (at, l.part, g.unwrap())).collect() }]
}
#[test]
fn many_at_once_are_one_step() {
    for (slides, spread) in [(false, false), (true, false), (true, true)] {
        let dir = testdir::TempDir::new("chart-links-many");
        let mut b = with_many(&dir, 30, slides, spread, false);
        assert_eq!(update(&mut b), "30 gráficos actualizados");
        assert_eq!(firsts(&mut b), [Some(30.); 30]);
        b.app.make(Action::Undo);
        assert_eq!(firsts(&mut b), [Some(3.); 30]);
        b.app.make(Action::Redo);
        let p = dir.join(if slides { "r.pptx" } else { "r.docx" });
        save(&mut b, &p);
        testdir::package::check("many linked charts", &std::fs::read(&p).unwrap());
        let mut b = open(&p);
        assert_eq!(firsts(&mut b), [Some(30.); 30]);
        // Those that do not fit stay linked, and the rest have their data inside.
        let at: Vec<_> = links(&mut b).into_iter().map(|l| l.0).collect();
        let one = data::size(&chart(&mut b));
        assert_eq!(b.app.break_some(&at, one * 12 + 1), Ok((12, 18)));
        assert_eq!(links(&mut b).len(), 18);
        assert!(b.app.break_some(&at, one - 1).is_err() && links(&mut b).len() == 18);
        b.app.make(Action::Undo);
        assert_eq!(links(&mut b).len(), 30);
        // Nor what the document itself takes, when they are read to be changed.
        let all = b.app.linked_charts().unwrap();
        let mut left = 0;
        assert!(b.app.charts_of(&all, &mut left).iter().all(Option::is_none));
    }
}
/// Limits are for all the charts together. What does not fit stays as it was, and it is said.
#[test]
fn what_is_read_at_once_has_limits() {
    for slides in [false, true] {
        let dir = testdir::TempDir::new("chart-links-limits");
        let mut b = with_many(&dir, 4, slides, false, false);
        let file = dir.join("libro.xlsx");
        let size = std::fs::metadata(&file).unwrap().len();
        let never = || false;
        let v = jobs(&mut b, file.clone());
        let was = v[0].charts[0].2.clone();
        let mut l = u64::MAX;
        load(&escaped(&file).unwrap(), None).unwrap().linked_chart(&was, &mut l).unwrap();
        let one = u64::MAX - l;
        // Of the four, two.
        let r = read(v, 0, Limits { bytes: size, cells: one * 2 + 1 }, &never);
        let (s, good) = b.app.put_chart_books(r);
        assert!(!good);
        assert!(s.starts_with("2 gráficos actualizados. ") && s.contains(FULL) && s.contains("y 1 más") && s.contains("Se queda lo que hay"), "{s}");
        assert_eq!(firsts(&mut b), [Some(30.), Some(30.), Some(3.), Some(3.)]);
        b.app.make(Action::Undo);
        // The bytes are of all the workbooks: here, the same one twice.
        let mut v = jobs(&mut b, file.clone());
        let half = v[0].charts.split_off(2);
        let target = v[0].target.clone();
        let again = v[0].file.clone();
        v.push(Job { target, file: again, new: None, charts: half });
        let r = read(v, 0, Limits { bytes: size * 2 - 1, cells: MOST_IN_ALL }, &never);
        assert!(r.0[0].charts.is_ok() && r.0[1].charts.as_ref().is_err_and(|e| e == FULL));
        // And those that were not even taken from the document.
        let (s, _) = b.app.put_chart_books(ChartsRead(vec![], 3));
        assert!(s.contains(FULL) && s.contains("y 2 más"), "{s}");
        assert_eq!(firsts(&mut b), [Some(3.); 4]);
    }
}
#[test]
fn to_stop_leaves_everything_as_it_was() {
    for slides in [false, true] {
        let dir = testdir::TempDir::new("chart-links-stop");
        let mut b = with_many(&dir, 5, slides, false, false);
        let v = jobs(&mut b, dir.join("libro.xlsx"));
        // It is looked at before each chart, not only before the workbook.
        let asked = std::cell::Cell::new(0);
        let r = read(v, 0, LIMITS, &|| {
            asked.set(asked.get() + 1);
            asked.get() > 3
        });
        assert_eq!((asked.get(), r.0[0].charts.is_err()), (4, true));
        list(&mut b);
        b.app.dialog_action(Act::Button(UPDATE));
        assert!(b.app.brought.busy.is_some(), "{}", said(&b));
        b.app.dialog_action(Act::Cancel);
        assert!(b.app.dialog.is_none() && b.app.brought.busy.is_none());
        b.wait_for(|e| matches!(e, Event::Brought(m) if matches!(*m.2, Read::Charts(_))));
        assert_eq!((firsts(&mut b), b.app.tabs[0].is_modified()), (vec![Some(3.); 5], false));
    }
}
/// The path that was seen is of another file when it is read.
#[test]
#[cfg(unix)]
fn a_file_changed_for_a_link_is_not_read() {
    let dir = testdir::TempDir::new("chart-links-swap");
    let mut b = with_many(&dir, 1, false, false, false);
    let file = dir.join("libro.xlsx");
    let other = dir.join("otro.xlsx");
    std::fs::rename(&file, &other).unwrap();
    std::os::unix::fs::symlink(&other, &file).unwrap();
    let v = jobs(&mut b, file.clone());
    let r = read(v, 0, LIMITS, &|| false);
    assert!(r.0[0].charts.is_err());
    // With the same one in its place it is read: it was for the link.
    std::fs::remove_file(&file).unwrap();
    std::fs::rename(&other, &file).unwrap();
    let v = jobs(&mut b, file);
    assert!(read(v, 0, LIMITS, &|| false).0[0].charts.is_ok());
}
#[test]
fn the_list_of_workbooks_has_an_end() {
    let dir = testdir::TempDir::new("chart-links-list");
    let n = MAX_BOOKS + 5;
    let mut b = with_many(&dir, n, true, false, true);
    let all = b.app.linked_charts().unwrap();
    let last = all[n - 1].1.target.clone();
    let mut l = Links { tab: 0, base: None, list: vec![], rest: 0, selected: 0, asked: vec![], more: vec![], accepted: vec![], working: false };
    l.reread(all.clone(), None);
    assert_eq!((l.list.len(), l.rest), (MAX_BOOKS, 5));
    // That of the chosen chart is there wherever it is.
    l.reread(all, Some(last.clone()));
    assert_eq!((l.list.len(), l.rest, l.list.iter().filter(|b| b.target == last).count()), (MAX_BOOKS, 5, 1));
    list(&mut b);
    assert!(b.app.dialog.is_some());
}

/// With the chart chosen, the ribbon has its links in view, with little room too: not in a menu inside another.
#[test]
fn the_ribbon_has_them_at_hand() {
    use crate::ui::ribbon::Op;
    crate::ui::ribbon::in_test(true);
    let dir = testdir::TempDir::new("chart-links-ribbon");
    let (_c, mut m) = copied(Some(&dir.join("libro de año.xlsx")), preset::LINES);
    for slides in [false, true] {
        let mut b = blank(slides);
        paste(&mut b, &mut m, Kind::Linked);
        match links(&mut b)[0].0 {
            ChartPlace::Word(Some(id)) => b.app.choose_object(id),
            ChartPlace::Slide(_, Some(id)) => b.app.slides().unwrap().sel = vec![id],
            _ => panic!(),
        }
        // The tab of the chart goes after the others.
        b.app.paint(&mut vec![0; 1366 * 768], 1366, 768, 1.);
        let tab = b.app.areas.iter().filter(|z| matches!(z.1, Action::Ribbon(Op::Tab(_)))).map(|z| z.1).last().unwrap();
        b.app.make(tab);
        for w in [1366, 900, 700] {
            b.app.paint(&mut vec![0; w * 768], w, 768, 1.);
            // With no room at all, its group is a button.
            let link = Action::Shared(Cmd::ChartLinks(LinkOp::List));
            let groups: Vec<Action> = b.app.areas.iter().map(|z| z.1).filter(|a| matches!(a, Action::Ribbon(Op::Group(_)))).collect();
            for g in groups {
                if b.app.areas.iter().any(|z| z.1 == link) {
                    break;
                }
                b.app.make(g);
                b.app.paint(&mut vec![0; w * 768], w, 768, 1.);
            }
            let there = |a: Action| b.app.areas.iter().any(|z| z.1 == a);
            assert!(there(Action::Shared(Cmd::ChartLinks(LinkOp::List))), "{slides} {w}: {:?}", b.app.areas.iter().map(|z| z.1).filter(|a| matches!(a, Action::Ribbon(_))).collect::<Vec<_>>());
        }
    }
}
