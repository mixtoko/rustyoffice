//! The looks and the palettes of a chart, put over one that was already in the file, as LibreOffice
//! reads them in each format: its background, its grid and the colour of each series.
use ooxml::chart::{looks, preset, AxisLine, Chart};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NAMES: [&str; 3] = ["serieA", "serieB", "serieC"];

/// A chart as it is inserted, and the workbook with its data.
fn plain() -> (Chart, Vec<u8>) {
    let g = preset::sample(preset::COLUMNS, &NAMES, &["a", "b", "c", "d"], &Default::default());
    let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    (g, b)
}
/// With a look and a palette: what it has to have then.
fn dress(g: &mut Chart, k: usize) -> Vec<(&'static str, u32)> {
    let accents = g.colors.clone();
    let (s, p) = (looks::style(k % looks::STYLES.len(), &accents), looks::palette(k, &accents));
    s.put(g);
    looks::paint(g, &p);
    let mut v: Vec<(&str, u32)> = p[..3].iter().map(|c| ("draw:fill-color", *c)).collect();
    for l in [s.area.fill, s.wall.fill] {
        v.extend(if let AxisLine::Color(c) = l { Some(("draw:fill-color", c)) } else { None });
    }
    v.extend(s.grid.into_iter().flatten().map(|c| ("svg:stroke-color", c)));
    v
}
type Made = (Vec<u8>, Vec<(&'static str, u32)>);

fn text(k: usize) -> Made {
    use document::edit::Editor;
    let (g, b) = plain();
    let mut e = Editor::blank();
    let s = e.start();
    e.insert_chart((s, s), &g, b).unwrap();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let id = (0..100_000).find(|id| e.is_chart(*id)).unwrap();
    let mut g = e.chart(id).unwrap().0;
    let v = dress(&mut g, k);
    let s = e.start();
    e.set_chart((s, s), id, &g, None).unwrap();
    (e.bytes().unwrap(), v)
}
fn slides(k: usize) -> Made {
    use presentation::edit::Editor;
    use render::Fonts;
    let (g, b) = plain();
    let f = &mut Fonts::default();
    let mut e = Editor::blank();
    e.insert_chart(0, &g, b, f).unwrap();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let id = (0..1000).find(|id| e.is_chart(0, *id)).unwrap();
    let mut g = e.chart(0, id, f).unwrap().0;
    let v = dress(&mut g, k);
    e.set_chart(0, id, &g, None, f).unwrap();
    (e.bytes().unwrap(), v)
}
fn sheet(k: usize) -> Made {
    use spreadsheet::{edit::Editor, Content, Range, Workbook};
    let open = |b: Vec<u8>| {
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        (Editor::from_package(ooxml::Package::from_bytes(b).unwrap()).unwrap(), l)
    };
    let mut l = Workbook::from_package(&mut spreadsheet::blank::template("Hoja1"), &mut |_| {}).unwrap();
    let mut e = Editor::from_package(spreadsheet::blank::template("Hoja1")).unwrap();
    let rows = [["z", "serieA", "serieB", "serieC"], ["a", "1", "4", "2"], ["b", "3", "5", "4"], ["c", "2", "6", "5"], ["d", "4", "3", "6"]];
    e.write(&mut l, 0, (0u32..).zip(rows).flat_map(|(f, r)| (0u32..).zip(r).map(move |(c, t)| (f, c, t.to_string()))).collect()).unwrap();
    e.insert_chart(&mut l, 0, Range::read("A1:D5").unwrap(), preset::COLUMNS).unwrap();
    let (mut e, mut l) = open(e.bytes(&l).unwrap());
    let Content::Chart(g) = &l.sheets[0].objects[0].content else { panic!("no chart") };
    let mut g = (**g).clone();
    let v = dress(&mut g, k);
    e.set_chart(&mut l, 0, 0, &g).unwrap();
    (e.bytes(&l).unwrap(), v)
}

/// Needs LibreOffice: `cargo test -p interop --test chart_looks -- --ignored`. With `INTEROP_KEEP=folder` the files stay there.
#[test]
#[ignore]
fn libreoffice_sees_each_look() {
    if Command::new("soffice").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let temp = testdir::TempDir::new("chart-looks");
    let keep = std::env::var_os("INTEROP_KEEP").map(|d| PathBuf::from(d).join("chart-looks"));
    let dir = keep.as_deref().unwrap_or(&temp);
    std::fs::create_dir_all(dir).unwrap();
    let mut bad = vec![];
    let programs: [(&str, fn(usize) -> Made, [&str; 2], &str); 3] = [("text", text, ["docx", "odt"], "fodt"), ("sheet", sheet, ["xlsx", "ods"], "fods"), ("slides", slides, ["pptx", "odp"], "fodp")];
    for (name, make, formats, flat) in programs {
        let mut files: Vec<(PathBuf, Vec<(&str, u32)>)> = vec![];
        for k in 0..looks::PALETTES.len() {
            let (b, v) = make(k);
            let own = dir.join(format!("{name}-{k}.{}", formats[0]));
            std::fs::write(&own, b).unwrap();
            let other = dir.join(format!("{name}-{k}-again.{}", formats[1]));
            rustyoffice::convert(&own, &other, false).unwrap();
            files.extend([(own, v.clone()), (other, v)]);
        }
        let out = dir.join("out");
        let st = Command::new("timeout")
            .args(["-k", "5", "300", "soffice", &format!("-env:UserInstallation=file://{}", dir.join("profile").display()), "--headless", "--norestore", "--convert-to", flat, "--outdir"])
            .arg(&out)
            .args(files.iter().map(|f| &f.0))
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success());
        for (f, v) in &files {
            bad.extend(lacks(&out.join(f.file_stem().unwrap()).with_extension(flat), v).into_iter().map(|e| format!("{}: {e}", f.file_name().unwrap().to_string_lossy())));
        }
    }
    assert!(bad.is_empty(), "{} colours that LibreOffice does not see:\n{}", bad.len(), bad.join("\n"));
}
fn lacks(flat: &Path, v: &[(&str, u32)]) -> Vec<String> {
    let s = std::fs::read_to_string(flat).unwrap_or_default().to_lowercase();
    let Some(i) = s.find("<chart:chart ") else { return vec!["there is no chart".into()] };
    // Its styles go before it, in its own document.
    let from = s[..i].rfind("<office:document").unwrap_or(0);
    // A white background is what a chart has there if nothing else is said, and so it is not written.
    let own = s[i..].split("chart:style-name=\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or_default();
    let look = s[from..].split(&format!("<style:style style:name=\"{own}\"")).nth(1).and_then(|x| x.split("</style:style>").next());
    let white = look.is_some_and(|x| !x.contains("draw:fill=\"none\"") && !x.contains("draw:fill-color="));
    v.iter().filter(|(k, c)| !(white && *k == "draw:fill-color" && *c == 0xFFFFFF)).map(|(k, c)| format!("{k}=\"#{c:06x}\"")).filter(|n| !s[from..].contains(&**n)).collect()
}
