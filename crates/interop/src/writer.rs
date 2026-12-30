//! Text documents: everything RustyWriter can put in one.
use crate::{Sample, PNG, SVG};
use document::edit::forms::{FormKind, FormValue};
use document::edit::*;
use document::*;

use ooxml::font_features::Group;
type R = Result<(), String>;
type Feature = (&'static str, &'static [(&'static str, usize)], &'static [&'static str], fn(&mut Editor) -> R);

/// A new paragraph at the end of the document with this text; the cursor stays after it.
fn line(e: &mut Editor, t: &str) -> Result<Selection, String> {
    let last = e.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).last();
    let p = last.ok_or("no paragraph")?;
    let s = TextPos { p, i: e.len(p) };
    let s = e.split((s, s))?;
    // Without the format of the paragraph before.
    let s = e.paragraphs_with(s, &ParaFormat::Style("Normal".into()))?;
    e.write(s, t, &[])
}
/// Empty lines, so that what floats has its place and is not over the next thing.
fn room(e: &mut Editor) -> R {
    (0..6).try_for_each(|_| line(e, "").map(drop))
}
/// Makes a heading of the paragraph, with the style the program offers (it is created the first time).
fn heading(e: &mut Editor, s: Selection, level: usize) -> Result<Selection, String> {
    let k = e.styles().into_iter().filter(|x| x.0.to_lowercase().contains("heading")).nth(level - 1).ok_or("no heading style")?.0;
    e.paragraphs_with(s, &ParaFormat::Style(k))
}
/// Selects the last `n` characters before the cursor.
fn back(s: Selection, n: u32) -> Selection {
    (TextPos { p: s.1.p, i: s.1.i - n }, s.1)
}
fn drawings(e: &Editor) -> Vec<u32> {
    let mut v = vec![];
    all_paragraphs(&e.doc, &mut |q| {
        let mut i = 0;
        for t in &q.chunks {
            if let RunContent::Object(_) = &t.content {
                v.extend(e.object_at(TextPos { p: q.id, i }));
            }
            i += t.content.len() as u32;
        }
    });
    v
}
fn shape(kind: ShapeKind, text: &str, y: f32) -> NewShape {
    NewShape { kind, fill: Some(0xFFCC00), shape_outline: Some((1., 0x003366)), text: text.into(), width: 120., height: 60., x: Some(200.), y }
}
fn last_drawing(e: &Editor, before: &[u32]) -> Result<u32, String> {
    drawings(e).into_iter().find(|i| !before.contains(i)).ok_or_else(|| "no drawing".into())
}
fn table(e: &mut Editor, rows: usize, cols: usize) -> Result<Selection, String> {
    let s = line(e, "")?;
    let s = e.insert_table(s, rows, cols)?;
    let mut at = s;
    for k in 0..rows * cols {
        at = e.write(at, &format!("celda{k}"), &[])?;
        if k + 1 < rows * cols {
            at = e.adjacent_cell(at.1, 1)?;
            at = (at.1, at.1);
        }
    }
    Ok(s)
}

const FEATURES: &[Feature] = &[
    ("letters", &[("fo:font-weight=\"bold\"", 1), ("fo:font-style=\"italic\"", 1), ("style:text-underline-style=\"wave\"", 1), ("line-through", 1), ("fo:font-variant=\"small-caps\"", 1), ("text:display=\"none\"", 1), ("super", 1)], &["negrita", "versalitas", "oculto", "subíndice"], |e| {
        let mut s = line(e, "Letras ")?;
        for (t, f) in [
            ("negrita", vec![CharFormat::Bold(true)]),
            ("cursiva", vec![CharFormat::Italic(true)]),
            ("subrayado", vec![CharFormat::Underline(true)]),
            ("ondas", vec![CharFormat::UnderlineKind(Some(Underline::Wave), Some(0xFF0000))]),
            ("tachado", vec![CharFormat::Strike(true)]),
            ("doble", vec![CharFormat::DoubleStrike(true)]),
            ("mayúsculas", vec![CharFormat::Caps(true)]),
            ("versalitas", vec![CharFormat::SmallCaps(true)]),
            ("superíndice", vec![CharFormat::Position(1)]),
            ("subíndice", vec![CharFormat::Position(-1)]),
            ("alzado", vec![CharFormat::Raise(4.)]),
            ("ancho", vec![CharFormat::Spacing(3.)]),
            ("color", vec![CharFormat::Color(Some(0xCC0000)), CharFormat::Background(Some(0xFFFF00)), CharFormat::Size(18.), CharFormat::Font("Liberation Sans".into())]),
            ("english", vec![CharFormat::Language("en-GB".into())]),
        ] {
            s = e.write(s, t, &f)?;
            s = e.write(s, " ", &[CharFormat::Clear])?;
        }
        let s = line(e, "A la vista y oculto")?;
        e.format_value(back(s, 6), &[CharFormat::Hidden(true)]).map(drop)
    }),
    ("odd-text", &[], &["Uno<dos>&\"tres\"", "👩‍👩‍👧", "שלום"], |e| {
        // Control characters can come in a paste; XML does not allow them.
        let s = line(e, "Uno<dos>&\"tres\" 'x' ]]> 👩‍👩‍👧 שלום\tfin")?;
        e.paste_text(s, "pegado\u{1}\u{b}\u{c}\u{1f}\u{fffe}\u{0}aquí\r\notra   línea").map(drop)
    }),
    ("letters-beyond", &[("Carlito:", 1), ("loext:opacity=\"60%\"", 1), ("style:text-rotation-angle=\"90\"", 1), ("style:text-rotation-angle=\"270\"", 1)], &["1234", "transparentes", "arriba", "abajo"], |e| {
        let mut s = line(e, "")?;
        for (t, f) in [
            ("1234 fi", vec![CharFormat::Font("Carlito".into()), CharFormat::Features(Group::Figures, "onum".into()), CharFormat::Features(Group::Other, "smcp".into())]),
            ("transparentes", vec![CharFormat::Color(Some(0xCC0000)), CharFormat::Opacity(60, None), CharFormat::Underline(true)]),
            ("arriba", vec![CharFormat::Turn(90, false)]),
            ("abajo", vec![CharFormat::Turn(270, true)]),
        ] {
            s = e.write(s, t, &f)?;
            s = e.write(s, " ", &[CharFormat::Clear])?;
        }
        Ok(())
    }),
    ("line-grid", &[("style:layout-grid-mode=\"line\"", 1), ("style:snap-to-layout-grid=\"false\"", 1)], &["rejilla"], |e| {
        let s = line(e, "En la rejilla")?;
        let was = PageSetup::from_section(&e.doc.sections[0]);
        e.page_format(s, &PageSetup { grid: 20., ..was })?;
        let s = line(e, "Fuera de ella")?;
        e.paragraph_format(s, &ParaChange { no_grid: Some(true), ..Default::default() }, None).map(drop)
    }),
    ("last-line", &[("fo:text-align-last=\"justify\"", 1), ("fo:text-align-last=\"center\"", 1)], &["hasta el final", "en el centro"], |e| {
        for (t, a) in [("hasta el final", Align::JustifiedAll), ("en el centro", Align::JustifiedCenter)] {
            let s = line(e, &format!("{}{t}", "Un párrafo de más de una línea, con palabras de sobra para llenarla de lado a lado, ".repeat(2)))?;
            e.paragraphs_with(s, &ParaFormat::Align(a))?;
        }
        Ok(())
    }),
    ("paragraph", &[("fo:text-align=\"center\"", 1), ("fo:break-before=\"page\"", 1), ("fo:keep-with-next=\"always\"", 1), ("style:tab-stop ", 1)], &["centrado", "marco"], |e| {
        let s = line(e, "centrado")?;
        e.paragraphs_with(s, &ParaFormat::Align(Align::Center))?;
        let s = line(e, "marco\tcon tabulador")?;
        let side = Some(Side { thickness: 1.5, color: 0x00AA00, style: BorderStyle::Dashed, space: 3. });
        let c = ParaChange {
            left: Some(20.),
            right: Some(10.),
            first_line: Some(-10.),
            before: Some(6.),
            after: Some(12.),
            line_spacing: Some(LineRule::Exact(18.)),
            contextual: Some(true),
            keep_next: Some(true),
            keep_lines: Some(true),
            page_break_before: Some(true),
            widow_control: Some(false),
            no_hyphenation: Some(true),
            outline: Some(Some(1)),
            borders: Some([side; 4]),
            background: Some(Some(0xEEEEFF)),
            tabs: Some(vec![TabStop { pos: 200., kind: Align::Right, decimal: false, leader: Some('.') }, TabStop { pos: 300., kind: Align::Left, decimal: true, leader: None }]),
            rtl: Some(false),
            ..Default::default()
        };
        e.paragraph_format(s, &c, None)?;
        let s = line(e, "من اليمين")?;
        e.paragraph_format(s, &ParaChange { rtl: Some(true), ..Default::default() }, None).map(drop)
    }),
    ("styles", &[("<text:h ", 2), ("Resaltado", 1)], &["Capítulo uno", "destacada"], |e| {
        let s = line(e, "Capítulo uno")?;
        heading(e, s, 1)?;
        let s = line(e, "Apartado")?;
        heading(e, s, 2)?;
        let s = line(e, "Una palabra destacada")?;
        e.new_style(back(s, 9), "Resaltado & <propio>", true)?;
        let s = line(e, "Con estilo de párrafo")?;
        e.new_style(s, "Mi rótulo", false).map(drop)
    }),
    ("lists", &[("<text:list ", 2), ("<text:list-item", 4)], &["primero", "sublista", "viñeta"], |e| {
        let s = line(e, "primero")?;
        let mut s = e.paragraphs_with(s, &ParaFormat::List(Some(true)))?;
        for t in ["segundo", "sublista"] {
            s = e.split((s.1, s.1))?;
            s = e.write(s, t, &[])?;
        }
        e.paragraphs_with(s, &ParaFormat::Level(1))?;
        let s = line(e, "viñeta")?;
        e.paragraphs_with(s, &ParaFormat::List(Some(false)))?;
        let s = line(e, "otra numeración")?;
        e.set_list(s, &number_library()[3]).map(drop)
    }),
    ("chapters", &[("<text:outline-level-style ", 1), ("<text:h ", 1)], &["Capítulo numerado"], |e| {
        let s = line(e, "Capítulo numerado")?;
        let s = heading(e, s, 1)?;
        e.set_chapters(s, Some(&chapter_library("Capítulo")[0])).map(drop)
    }),
    ("table", &[("<table:table ", 1), ("table:number-columns-spanned=\"2\"", 1), ("<table:table-header-rows", 1)], &["celda5"], |e| {
        let s = table(e, 4, 3)?;
        let end = e.adjacent_cell(s.1, 1)?;
        e.merge_cells((s.0, end.1))?;
        let props = CellProps { shading: Some(Some(0xDDEEFF)), vertical: Some(Vertical::Center), header: Some(true), cant_split: Some(true), borders: None };
        e.cell_props(s, &props)?;
        e.cell_borders(s, Sides { top: true, bottom: true, left: true, right: true, rows: true, columns: true }, Some(CellLine { kind: LineKind::Double, width: 1.5, color: 0xAA0000 }))?;
        e.set_table_props(s, &TableProps { width: Some(300.), share: None, align: Align::Center, indent: 0., header: 1, rows_split: false, whole: false, with_next: false, float: None })?;
        e.set_rows_height(s, false, Some((30., true)))?;
        Ok(())
    }),
    ("table-with-its-own-place", &[("<table:table ", 1), ("<draw:frame ", 1), ("style:wrap=\"parallel\"", 1)], &["celda3", "alrededor"], |e| {
        let s = table(e, 2, 2)?;
        let place = typography::TableFloat { h: (RelativeTo::Margin, Place::Offset(120.)), v: (RelativeTo::Text, Place::Offset(20.)), distance: [0., 7., 0., 7.], overlap: true };
        let was = e.table_props(s.1.p).ok_or("no hay tabla")?;
        e.set_table_props(s, &TableProps { width: Some(150.), share: None, float: Some(place), ..was })?;
        line(e, &"El texto va alrededor de la tabla. ".repeat(12)).map(drop)
    }),
    ("tables", &[("<table:table ", 3), ("table:number-rows-spanned=\"3\"", 1), ("table:number-columns-spanned=\"4\"", 1)], &["celda19", "Tabla", "Primera tabla", "dentro3"], |e| {
        // A title over the whole width, a group down several rows and a table inside of a cell.
        let s = line(e, "")?;
        e.insert_caption(s, "Tabla", "Primera tabla")?;
        let s = table(e, 5, 4)?;
        let cell = |e: &mut Editor, k: usize| (0..k).try_fold(s.1, |at, _| e.adjacent_cell(at, 1).map(|x| x.0));
        let (first, last) = (cell(e, 4)?, cell(e, 12)?);
        let (top, side) = (cell(e, 0)?, cell(e, 3)?);
        let inside = cell(e, 10)?;
        e.merge_cells((first, last))?;
        e.merge_cells((top, side))?;
        let mut at = e.insert_table((inside, inside), 2, 2)?;
        for k in 0..4 {
            at = e.write(at, &format!("dentro{k}"), &[])?;
            if k < 3 {
                at = e.adjacent_cell(at.1, 1)?;
                at = (at.1, at.1);
            }
        }
        let s = table(e, 2, 2)?;
        e.table(s.1, false, false)?;
        let s = line(e, "")?;
        e.insert_caption(s, "Tabla", "Segunda tabla")?;
        Ok(())
    }),
    ("table-formula", &[("<table:table ", 1)], &["12"], |e| {
        let s = line(e, "")?;
        let s = e.insert_table(s, 3, 1)?;
        let s = e.write(s, "5", &[])?;
        let s = e.adjacent_cell(s.1, 1)?;
        let s = e.write((s.1, s.1), "7", &[])?;
        let s = e.adjacent_cell(s.1, 1)?;
        e.insert_table_formula((s.1, s.1), "=SUM(ABOVE)", Some("#,##0"))?;
        Ok(())
    }),
    ("table-styles", &[("<table:table ", 6)], &["celda3"], |e| {
        for name in ["Grid Table 4 Accent 1", "Grid Table 1 Light", "List Table 1 Light Accent 2", "Grid Table 5 Dark Accent 3", "Table Grid", "Plain Table 2"] {
            let s = table(e, 3, 3)?;
            e.set_table_look(s, &TableLook { style: format!("+{name}"), parts: [true, true, true, false, true, false] }, true)?;
            e.table((s.1).to_owned(), false, false)?;
        }
        Ok(())
    }),
    ("picture", &[("<draw:image", 2)], &["pie"], |e| {
        let s = line(e, "Imagen ")?;
        let s = e.insert_image(s, PNG.to_vec(), "png", 100, 60)?;
        let s = e.insert_picture(s, PNG.to_vec(), Some(SVG.to_vec()), "png", 80, 40)?;
        e.write(s, " pie", &[]).map(drop)
    }),
    ("picture-looks", &[("<draw:image", 3), ("<svg:title>Un gato</svg:title>|<svg:desc>Un gato</svg:desc>", 1)], &["alrededor"], |e| {
        for how in [Wrapper::Square, Wrapper::Behind, Wrapper::TopAndBottom] {
            let s = line(e, "alrededor ")?;
            let before = drawings(e);
            let s = e.insert_image(s, PNG.to_vec(), "png", 90, 90)?;
            let id = last_drawing(e, &before)?;
            let s = e.wrap(s, id, how)?;
            let s = e.set_alt_text(s, id, "Un gato")?;
            let s = e.object_border(s, id, Some((2., 0x00AA00)))?;
            let s = e.flip_object(s, id, false)?;
            e.crop_object(s, id, [0.1, 0., 0.2, 0.])?;
            room(e)?;
        }
        Ok(())
    }),
    ("shapes", &[("Dentro de la forma", 1), ("<draw:custom-shape ", 5), ("<draw:line |<draw:connector |mso-spt32|ooxml-line", 1)], &["Dentro de la forma", "cuadro"], |e| {
        let kinds = [ShapeKind::Rectangle, ShapeKind::Rounded, ShapeKind::Ellipse, ShapeKind::Arrow, ShapeKind::Preset("wedgeRoundRectCallout"), ShapeKind::Preset("flowChartDecision"), ShapeKind::Line, ShapeKind::TextBox];
        for (k, kind) in kinds.into_iter().enumerate() {
            let s = line(e, "Forma")?;
            let t = match kind {
                ShapeKind::Line => "",
                ShapeKind::TextBox => "cuadro de texto",
                _ => "Dentro de la forma",
            };
            let before = drawings(e);
            let s = e.insert_shape(s, &shape(kind, t, 20. + k as f32))?;
            if kind == ShapeKind::TextBox {
                // The one as high as its text has a sample of its own.
                let id = last_drawing(e, &before)?;
                e.object_grows(s, id, false)?;
            }
            room(e)?;
        }
        Ok(())
    }),
    ("text-box", &[("fo:min-height=", 1), ("cuadro que crece", 1)], &["cuadro que crece"], |e| {
        let s = line(e, "Cuadro")?;
        e.insert_shape(s, &shape(ShapeKind::TextBox, "cuadro que crece", 20.))?;
        room(e)
    }),
    ("object-tools", &[("<draw:image", 4), ("<draw:custom-shape ", 1)], &["movida"], |e| {
        let mut ids = vec![];
        for k in 0..4 {
            let s = line(e, "objeto ")?;
            let before = drawings(e);
            let s = e.insert_picture(s, PNG.to_vec(), Some(SVG.to_vec()), "png", 60, 40)?;
            ids.push((s, last_drawing(e, &before)?, k));
            room(e)?;
        }
        for (s, id, k) in ids {
            let s = e.wrap(s, id, [Wrapper::Narrow, Wrapper::InFront, Wrapper::Square, Wrapper::Inline][k])?;
            let s = e.object_size(s, id, 80., 70.)?;
            if k < 3 {
                let s = e.move_object(s, id, 150. + k as f32, s.0.p, 30.)?;
                let s = e.set_frame_position(s, id, &FramePosition { h: (RelativeTo::Page, Place::Offset(100.)), v: (RelativeTo::Margin, Place::Offset(200.)), side: WrapSide::Largest, distance: [9., 18., 0., 27.] })?;
                e.object_depth(s, id, Depth::Front)?;
            }
            let s = e.replace_picture(s, id, PNG.to_vec(), "png", (10, 10))?;
            // In the line and out of it again.
            let s = e.wrap(s, id, Wrapper::Inline)?;
            e.wrap(s, id, Wrapper::Square)?;
        }
        let s = line(e, "Forma")?;
        let before = drawings(e);
        let s = e.insert_shape(s, &shape(ShapeKind::Ellipse, "", 5.))?;
        let id = last_drawing(e, &before)?;
        let s = e.set_shape_text(s, id, "movida & <x>")?;
        let s = e.object_fill(s, id, None)?;
        let s = e.wrap(s, id, Wrapper::Inline)?;
        e.wrap(s, id, Wrapper::TopAndBottom).map(drop)
    }),
    ("group", &[("<draw:g", 1), ("agrupada", 2)], &["agrupada"], |e| {
        let s = line(e, "Grupo")?;
        let mut ids = vec![];
        for x in [100., 260.] {
            let before = drawings(e);
            e.insert_shape(s, &NewShape { x: Some(x), ..shape(ShapeKind::Ellipse, "agrupada", 10.) })?;
            ids.push(last_drawing(e, &before)?);
        }
        e.group_objects(s, &[(ids[0], [100., 110., 120., 60.]), (ids[1], [260., 110., 120., 60.])], s.0.p, 100.).map(drop)
    }),
    ("wordart", &[("fontwork|mso-spt|ooxml-text", 1), ("Rótulo", 1)], &["Rótulo"], |e| {
        let s = line(e, "")?;
        e.insert_fontwork(s, &NewFontwork { preset: "textWave1".into(), text: "Rótulo".into(), fill: (0x729FCF, 0x1C3A5E), outline: Some(0), shadow: true, size: 36., width: 200., height: 80., x: None, y: 0. }).map(drop)
    }),
    ("chart", &[("<chart:chart ", 2)], &["serieA"], |e| {
        for kind in [ooxml::chart::preset::COLUMNS, ooxml::chart::preset::PIE] {
            let s = line(e, "Gráfico ")?;
            let g = ooxml::chart::preset::sample(kind, &["serieA", "serieB", "serieC"], &["a", "b", "c", "d"], &Default::default());
            let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
            e.insert_chart(s, &g, b)?;
        }
        Ok(())
    }),
    ("equation", &[("<math |<math>|<math:math", 1)], &["Fórmula"], |e| {
        let s = line(e, "Fórmula ")?;
        let s = e.insert_equation(s, &equations::syntax::read("{a} over {b} + sqrt{x} = sum from{i=1} to{n} x_i^2"))?;
        e.write(s, " y sigue", &[]).map(drop)
    }),
    ("links", &[("xlink:href=\"https://example.org/?a=1&amp;b=2\"", 1), ("<text:bookmark", 1), ("xlink:href=\"#Marca", 1)], &["la web"], |e| {
        let s = line(e, "Ver ")?;
        let s = e.set_link(s, "https://example.org/?a=1&b=2", "la web")?;
        e.write((s.1, s.1), " y más", &[])?;
        // Not after a link: there, LibreOffice loses a bookmark at the end of the paragraph of a DOCX.
        let s = line(e, "Con marca")?;
        e.set_bookmark(s, "Marca_1")?;
        let s = line(e, "Ir a ")?;
        e.set_link(s, "#Marca_1", "la marca").map(drop)
    }),
    ("fields", &[("<text:page-number", 1), ("<text:page-count", 1), ("<text:date", 1), ("<text:title", 1), ("<text:file-name", 1), ("<text:time", 1), ("<text:author-name|<text:initial-creator|<text:creator", 1)], &["Campos"], |e| {
        let mut s = line(e, "Campos ")?;
        for k in [FieldKind::Date, FieldKind::Time, FieldKind::Page, FieldKind::Pages, FieldKind::Author, FieldKind::Title, FieldKind::Subject, FieldKind::FileName] {
            s = e.insert_field_of_kind(s, k, 1, 3)?;
            s = e.write((s.1, s.1), " | ", &[])?;
        }
        Ok(())
    }),
    ("notes", &[("text:note-class=\"footnote\"", 1), ("text:note-class=\"endnote\"", 1)], &["nota al pie", "nota final"], |e| {
        let s = line(e, "Con nota")?;
        let n = e.insert_note(s, false)?;
        e.write(n, "nota al pie", &[])?;
        let s = line(e, "Con otra")?;
        let n = e.insert_note(s, true)?;
        e.write(n, "nota final", &[])?;
        let s = line(e, "")?;
        e.set_note_numbering(s, false, &NoteNumbering { format: "lowerLetter".into(), start: 3, restart: NoteRestart::Page, place: NotePlace::Foot }).map(drop)
    }),
    ("comments", &[("<office:annotation ", 2)], &["Revisar", "De acuerdo"], |e| {
        let s = line(e, "Un texto comentado")?;
        let s = e.set_comment(back(s, 9), "Revisar\nesto & <aquello>")?;
        let k = e.doc.comments.len().max(1) - 1;
        e.reply(s, k, "De acuerdo").map(drop)
    }),
    ("changes", &[("<text:changed-region", 2), ("<text:insertion", 1), ("<text:deletion", 1)], &["insertado"], |e| {
        let s = line(e, "Texto que sobra y queda")?;
        e.doc.track_changes = true;
        let s = e.write(s, " insertado", &[])?;
        e.delete((TextPos { p: s.1.p, i: 6 }, TextPos { p: s.1.p, i: 16 }))?;
        e.doc.track_changes = false;
        Ok(())
    }),
    ("headers", &[("<style:header>|<style:header ", 1), ("<style:footer>|<style:footer ", 1), ("Cabecera", 1), ("<style:header-first", 1), ("<style:header-left", 1)], &["Cabecera", "Pie"], |e| {
        let s = line(e, "Página")?;
        let h = |a: &str| HeaderText { zones: [a.into(), String::new(), "\u{E000}".into()], more: false };
        e.set_header_text(s, false, &h("Cabecera <1> & más"))?;
        e.set_header_text(s, true, &h("Pie"))?;
        e.title_page(s, true)?;
        e.even_and_odd_headers(s, true).map(drop)
    }),
    ("header-picture", &[("<draw:image", 1)], &["Cabecera con logotipo"], |e| {
        let s = line(e, "Con logotipo")?;
        e.set_header_text(s, false, &HeaderText { zones: ["Cabecera con logotipo".into(), String::new(), String::new()], more: false })?;
        let mut p = 0;
        for z in e.doc.sections[0].headers.iter().flatten() {
            paragraphs(z, &mut |q| p = q.id);
        }
        let t = TextPos { p, i: 0 };
        let s = e.insert_picture((t, t), PNG.to_vec(), None, "png", 60, 40)?;
        e.set_link(s, "https://example.org/", "sitio").map(drop)
    }),
    ("sections", &[("fo:column-count=\"3\"", 1), ("landscape", 1)], &["columnas", "apaisado"], |e| {
        let s = line(e, "Antes")?;
        let s = e.section_break(s)?;
        let s = e.write(s, "En tres columnas", &[])?;
        let s = e.set_column_layout(s, &ColumnLayout { count: 3, gap: 14., line: true, widths: vec![] })?;
        let s = e.column_break(s)?;
        let s = e.write(s, "sigue", &[])?;
        let s = e.section_break(s)?;
        let s = e.section_columns(s, 1)?;
        let s = e.write(s, "Papel apaisado", &[])?;
        e.turned_page(s).map(drop)
    }),
    ("page", &[("fo:page-width=\"1", 1), ("style:num-format=\"i\"", 1), ("#deeaf6", 1)], &["Papel"], |e| {
        let s = line(e, "Papel")?;
        let d = PageSetup { grid: 0., width: 420., height: 595., margin: [50., 40., 50., 60.], gutter: 0., header_dist: 20., footer_dist: 20., page_num_format: "lowerRoman".into(), page_num_start: Some(4), vertical: Vertical::Top };
        e.page_format(s, &d)?;
        e.page_borders(s, Some(Side { thickness: 2., color: 0x0000AA, style: BorderStyle::Double, space: 10. }))?;
        e.page_color(s, Some(0xDEEAF6))?;
        e.set_line_numbers(s, Some(Default::default())).map(drop)
    }),
    ("picture-watermark", &[("<draw:image", 1)], &["Con dibujo"], |e| {
        let s = line(e, "Con dibujo detrás")?;
        e.set_picture_watermark(s, Some(PictureWatermark { bytes: PNG.to_vec(), ext: "png", width: 200, height: 200, washout: true })).map(drop)
    }),
    ("watermark", &[("BORRADOR", 1)], &["BORRADOR"], |e| {
        let s = line(e, "Con marca")?;
        e.watermark(s, Some(&Watermark { text: "BORRADOR".into(), font: "Liberation Sans".into(), color: 0xC00000, opacity: 0.5, diagonal: true })).map(drop)
    }),
    ("contents", &[("<text:table-of-content ", 1), ("<text:illustration-index |<text:table-of-content |<text:user-index ", 1), ("text:sequence ", 2)], &["Índice general", "Primera figura"], |e| {
        let s = line(e, "Un título")?;
        heading(e, s, 1)?;
        let s = line(e, "")?;
        e.insert_caption(s, "Ilustración", "Primera figura")?;
        let s = line(e, "")?;
        e.insert_caption(s, "Ilustración", "Segunda figura")?;
        let s = line(e, "")?;
        e.put_toc(s, &TocOptions { title: "Índice general".into(), ..Default::default() }, &|_| Some(2))?;
        let s = line(e, "")?;
        e.insert_table_of_figures(s, "Ilustración", "Índice de figuras", &|_| Some(1)).map(drop)
    }),
    ("index", &[("<text:alphabetical-index-mark", 2), ("<text:alphabetical-index ", 1)], &["Índice alfabético"], |e| {
        let s = line(e, "Las manzanas")?;
        let s = e.insert_index_entry(s, "Fruta", "manzana")?;
        e.insert_index_entry(s, "Árbol", "")?;
        let s = line(e, "")?;
        e.insert_alphabetical_index(s, "Índice alfabético", true, &|_| Some(2)).map(drop)
    }),
    ("references", &[("<text:bookmark-ref|<text:sequence-ref|<text:reference-ref", 2)], &["Véase", "Destino"], |e| {
        let s = line(e, "Destino")?;
        heading(e, s, 1)?;
        let s = line(e, "Véase ")?;
        let t = e.reference_targets().into_iter().rfind(|t| t.text == "Destino").ok_or("no target")?;
        let s = e.insert_cross_reference(s, &t, RefShow::Text, true, &|_| Some(1))?;
        let s = e.write((s.1, s.1), " en la página ", &[])?;
        e.insert_cross_reference(s, &t, RefShow::Page, true, &|_| Some(1)).map(drop)
    }),
    ("citations", &[("<text:bibliography-mark|Ruiz, 2001", 1)], &["Bibliografía", "Zeta"], |e| {
        let s = line(e, "Según ")?;
        let mut x = Source { tag: "Ruiz".into(), kind: "Book".into(), title: "Zeta & <co>".into(), year: "2001".into(), ..Default::default() };
        ooxml::bibliography::set_authors(&mut x, "Ruiz, Luis");
        e.set_source(s, &x)?;
        e.insert_citation(s, &Citation { items: vec![("Ruiz".into(), String::new())] })?;
        let s = line(e, "")?;
        e.insert_bibliography(s, "Bibliografía").map(drop)
    }),
    ("named-section", &[("<text:section ", 2), ("text:protected=\"true\"", 1)], &["protegido"], |e| {
        let s = line(e, "Texto protegido")?;
        e.insert_named_section(s, &NamedSection { name: "Legal & más".into(), hidden: false, protected: true, ..Default::default() })?;
        let s = line(e, "Texto escondido")?;
        e.insert_named_section(s, &NamedSection { name: "Oculta".into(), hidden: true, protected: false, ..Default::default() }).map(drop)
    }),
    ("forms", &[("<loext:content-control |<field:fieldmark|<form:", 4)], &["Ana", "Dos"], |e| {
        let list = |free| FormKind::List { items: vec!["Uno".into(), "Dos".into()], free };
        let date = FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() };
        for (n, k, v) in [
            ("texto", FormKind::Text, FormValue::Text("Ana".into())),
            ("casilla", FormKind::Check(false), FormValue::Check(true)),
            ("lista", list(false), FormValue::Item(1)),
            ("combo", list(true), FormValue::Item(0)),
            ("fecha", date, FormValue::Date(20_808)),
        ] {
            let s = line(e, "Campo ")?;
            let s = e.insert_form(s, n, &k)?;
            let f = e.form_at(s.0).ok_or("no form")?;
            e.set_form(&f, v)?;
        }
        Ok(())
    }),
    ("merge-fields", &[("Nombre", 1)], &["Estimado", "Nombre"], |e| {
        let s = line(e, "Estimado ")?;
        e.insert_merge_field(s, "Nombre").map(drop)
    }),
    ("drop-cap", &[("<style:drop-cap", 1)], &["rase una vez"], |e| {
        let s = line(e, "Érase una vez un párrafo largo")?;
        e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 4. })).map(drop)
    }),
    ("hyphens", &[("fo:hyphenate=\"true\"", 1)], &["Guiones"], |e| {
        let s = line(e, "Guiones automá\u{AD}ticos y\u{2011}duros")?;
        let s = e.set_hyphenation(s, true)?;
        e.set_hyphen_options(s, document::typography::HyphenOptions { zone: 20., limit: 2, no_caps: true }).map(drop)
    }),
    ("horizontal-line", &[], &["Raya"], |e| {
        let s = line(e, "Raya")?;
        e.insert_line(s).map(drop)
    }),
    ("envelope", &[("Destinatario", 1)], &["Destinatario", "Remite"], |e| {
        let s = line(e, "Carta")?;
        let v = document::mailings::Envelope { width: 623.6, height: 311.8, to: "Destinatario\nCalle 1".into(), from: "Remite\nCalle 2".into(), to_pos: (300., 150.), from_pos: (30., 30.) };
        e.insert_envelope(s, &v).map(drop)
    }),
    ("paste-html", &[("<table:table ", 1), ("<text:list ", 1)], &["pegado", "enlace"], |e| {
        let s = line(e, "")?;
        e.paste_html(s, "<h2>Título pegado</h2><p>Un <a href='https://example.org/?q=\"a\"&b'>enlace</a> y <b>negrita</b></p><ul><li>uno<li>dos</ul><table><tr><td colspan=2>x<tr><td>y<td>z</table>").map(drop)
    }),
    ("report", &[("<text:h ", 6), ("<text:list ", 2), ("table:number-columns-spanned=\"2\"", 1), ("<table:table-header-rows", 1)], &["Resumen", "Página", "Total"], |e| {
        // What a report of a few pages has: a table of contents, headings, long paragraphs, lists
        // that begin again, a table that goes on in another page and the page number in the footer.
        const TEXT: &str = "El informe reúne los datos de las cuatro zonas durante el año y los compara con los del anterior, para decidir dónde hace falta más gente y qué se puede dejar de hacer sin que nadie lo note. ";
        let s = line(e, "")?;
        // In the document with everything, those of the other samples stay.
        if e.doc.sections.iter().all(|x| x.headers.iter().flatten().next().is_none()) {
            e.set_header_text(s, false, &HeaderText { zones: ["Informe anual".into(), String::new(), "2026".into()], more: false })?;
            e.set_header_text(s, true, &HeaderText { zones: [String::new(), "Página \u{E000} de \u{E001}".into(), String::new()], more: false })?;
        }
        for (k, title) in ["Resumen", "Zonas", "Plan"].iter().enumerate() {
            let s = line(e, title)?;
            heading(e, s, 1)?;
            for _ in 0..2 {
                let s = line(e, &TEXT.repeat(3))?;
                e.paragraphs_with(s, &ParaFormat::Align(Align::Justified))?;
            }
            let s = line(e, &format!("Detalle de {}", title.to_lowercase()))?;
            heading(e, s, 2)?;
            let s = line(e, "Primero de su lista")?;
            let mut s = e.set_list(s, &number_library()[0])?;
            if k > 0 {
                s = e.restart_list(s, Some(1))?;
            }
            for (t, level) in [("Segundo", 0), ("Dentro del segundo", 1), ("Tercero", -1)] {
                s = e.split((s.1, s.1))?;
                s = e.write(s, t, &[])?;
                if level != 0 {
                    s = e.paragraphs_with(s, &ParaFormat::Level(level))?;
                }
            }
            let s = line(e, TEXT)?;
            let plain = ParaChange { background: Some(None), ..Default::default() };
            let c = ParaChange { before: Some(6.), after: Some(6.), left: Some(18.), right: Some(18.), first_line: Some(12.), line_spacing: Some(LineRule::Multiple(1.5)), background: Some(Some(0xEEEEEE)), ..Default::default() };
            e.paragraphs_with(s, &ParaFormat::Change(Box::new(c)))?;
            // What comes after goes on with it, if it is not taken off.
            let s = line(e, "")?;
            e.paragraphs_with(s, &ParaFormat::Change(Box::new(plain)))?;
        }
        let s = line(e, "")?;
        let s = e.insert_table(s, 40, 4)?;
        let first = s.1;
        let mut at = s;
        for k in 0..160 {
            let t = match (k / 4, k % 4) {
                (0, c) => ["Zona", "Pedidos", "Importe", "Notas"][c].to_string(),
                (39, 0) => "Total".into(),
                (39, 1) => String::new(),
                (f, 0) => format!("Zona {f}"),
                (f, 1) => (f * 7).to_string(),
                (f, 2) => format!("{},50 €", f * 31),
                (f, _) => if f % 5 == 0 { "una nota que no cabe en una sola línea de la celda".into() } else { "bien".into() },
            };
            at = e.write(at, &t, &[])?;
            if k == 39 * 4 + 1 {
                let a = e.adjacent_cell(at.1, -1)?;
                let last = a.0;
                e.merge_cells((last, at.1))?;
                at = (last, last);
            }
            if k < 159 {
                let n = e.adjacent_cell(at.1, 1)?;
                at = (n.1, n.1);
            }
        }
        let mut p = e.table_props(first.p).ok_or("no table")?;
        p.header = 1;
        e.set_table_props((first, first), &p)?;
        let s = e.start();
        let s = e.split((s, s))?;
        e.insert_toc(s, &|_| Some(1)).map(drop)
    }),
    ("letter", &[], &["Muy señores míos"], |e| {
        for (t, a) in [("Ana Pérez\tValencia, 3 de abril", None), ("Muy señores míos:", None), ("Les escribo por la factura de marzo, que ha llegado dos veces: una el día 2 y otra el 9. ¿Pueden anular la segunda?", Some(Align::Justified)), ("Atentamente,", Some(Align::Right))] {
            let s = line(e, t)?;
            let tabs = vec![TabStop { pos: 425., kind: Align::Right, decimal: false, leader: Some('.') }];
            let s = e.paragraphs_with(s, &ParaFormat::Change(Box::new(ParaChange { align: a, tabs: t.contains('\t').then_some(tabs), ..Default::default() })))?;
            if t.starts_with("Muy") {
                e.format_value(back(s, 8), &[CharFormat::Bold(true), CharFormat::Color(Some(0x1F4E79)), CharFormat::Size(14.), CharFormat::Background(Some(0xFFFF00))])?;
            }
        }
        Ok(())
    }),
    ("cover", &[], &["Informe de ventas", "Primer trimestre"], |e| {
        let s = e.start();
        let s = e.put_cover((s, s), 1, &["Informe de ventas", "Primer trimestre", "Ana Pérez", "3 de abril"].map(String::from))?;
        e.set_colors_and_fonts(s, "Propio", [0, 0xFFFFFF, 0x402000, 0xFFF4E0, 0xB04A00, 0x3A6EA5, 0x6A8E3A, 0xC09000, 0x7A4A8A, 0x409090, 0x0044AA, 0x703070], "Liberation Serif", "Liberation Sans").map(drop)
    }),
    ("diagrams", &[("<draw:g ", 5), ("<svg:desc", 5)], &["Dirección", "Ventas & más"], |e| {
        use ooxml::diagram::{from_lines, Diagram, Kind};
        for kind in Kind::ALL {
            let s = line(e, "Un diagrama:")?;
            let s = e.split(s)?;
            let (d, size) = (Diagram { kind, items: from_lines(crate::LIST) }, e.diagram_room(s));
            let drawn = d.lay_out(size, 14., &mut crate::width);
            e.put_diagram(s, None, &d, &drawn, size)?;
        }
        Ok(())
    }),
];

fn made(all: &[Feature]) -> Result<Vec<u8>, String> {
    let mut e = Editor::blank();
    let s = e.start();
    e.write((s, s), "Principio", &[])?;
    for (name, _, _, f) in all {
        f(&mut e).map_err(|x| format!("{name}: {x}"))?;
    }
    let s = line(&mut e, "Final")?;
    e.write(s, "del documento", &[])?;
    e.bytes()
}

/// One document per feature, and one with all of them.
pub fn samples() -> Vec<Sample> {
    crate::gather(FEATURES.iter().map(|f| (f.0, f.1, f.2)).collect(), &|k| match k {
        Some(k) => made(&FEATURES[k..=k]),
        None => made(FEATURES),
    })
}
/// Only the document of a feature: making them all takes seconds.
pub fn alone(name: &str) -> Option<Vec<u8>> {
    let k = FEATURES.iter().position(|f| f.0 == name)?;
    made(&FEATURES[k..=k]).ok()
}
