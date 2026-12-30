use super::tests::Bench;
use super::*;

fn equations(b: &mut Bench) -> Vec<String> {
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let tmp = testdir::TempDir::new("equations");
    let p = tmp.join("equations.docx");
    std::fs::write(&p, bytes).unwrap();
    let d = document::Document::open(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    let mut v = vec![];
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let document::RunContent::Equation(e) = &t.content {
                    v.push(document::equations::syntax::write(&e.root));
                }
            }
        });
    }
    v
}

#[test]
fn insert_change_and_undo_an_equation() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in "Sea ".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    // Insert: palette fraction, then text in its numerator.
    b.app.make(Action::Equation);
    assert!(b.app.equation.is_some());
    b.app.make(Action::EquationPiece(0));
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    b.paint();
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.equation.is_none());
    assert_eq!(equations(&mut b), vec!["x over {}"]);
    // Select it and change it: what the panel shows is its syntax.
    b.app.key(Key::Left, Mods { shift: true, ..Mods::default() }, None);
    b.app.make(Action::Equation);
    assert_eq!(b.app.equation.as_ref().unwrap().field.text, "x over {}");
    b.app.paste("sqrt{2}");
    b.app.make(Action::CloseEquation(true));
    assert_eq!(equations(&mut b), vec!["sqrt{2}"]);
    // Cancel leaves it, undo brings back the first one.
    b.app.make(Action::Equation);
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.equation.is_none());
    b.app.make(Action::Undo);
    assert_eq!(equations(&mut b), vec!["x over {}"]);
}

/// The line went on before an equation or a picture that ends it, and what was typed went there.
#[test]
fn the_end_of_a_line_is_after_its_equation() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    let press = |b: &mut Bench, s: &str| s.chars().for_each(|c| drop(b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()))));
    press(&mut b, "Sea ");
    b.app.make(Action::Equation);
    b.app.paste("x");
    b.app.make(Action::CloseEquation(true));
    b.paint();
    b.app.key(Key::Home, Mods::default(), None);
    b.app.key(Key::End, Mods::default(), None);
    press(&mut b, "!");
    assert_eq!(equations(&mut b), vec!["x"]);
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let mut texts = vec![];
    document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| texts.push(p.logical()));
    let t = &texts[0];
    assert!(t.starts_with("Sea ") && t.ends_with('!') && t.chars().count() == 6, "{t:?}");
}

/// What is typed by halves, or nothing, does not close anything: it is saved and undone as any other change.
#[test]
fn equations_written_by_halves() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.make(Action::Equation);
    b.app.paste("x");
    b.app.make(Action::CloseEquation(true));
    b.app.key(Key::Left, Mods { shift: true, ..Mods::default() }, None);
    let was = b.app.tabs[b.app.current].bytes().unwrap();
    let long = ["{".repeat(20_000), "x^{".repeat(5_000), "sqrt ".repeat(5_000)];
    for s in ["", "{", "}", "over over", "sqrt{", "left ( x", "x over", "\"", "año & <b>"].into_iter().chain(long.iter().map(|s| s.as_str())) {
        b.app.make(Action::Equation);
        assert!(b.app.equation.is_some(), "{s:.20}");
        b.app.equation.as_mut().unwrap().field.all();
        b.app.key(Key::Delete, Mods::default(), None);
        b.app.paste(s);
        b.paint();
        b.app.make(Action::CloseEquation(true));
        b.paint();
        assert!(equations(&mut b).len() <= 1, "{s:.20}");
        let now = b.app.tabs[b.app.current].bytes().unwrap();
        if now != was {
            b.app.make(Action::Undo);
            b.paint();
        }
        assert!(b.app.tabs[b.app.current].bytes().unwrap() == was, "{s:.20}");
        b.app.key(Key::Home, Mods::default(), None);
        b.app.key(Key::Right, Mods { shift: true, ..Mods::default() }, None);
    }
    // Accepted as it is, and left: nothing to undo.
    let steps = |b: &mut Bench| b.app.appearance().map(|a| a.can);
    let before = steps(&mut b);
    for accept in [true, false] {
        b.app.make(Action::Equation);
        assert!(b.app.equation.is_some());
        b.app.make(Action::CloseEquation(accept));
        b.paint();
        assert!(b.app.tabs[b.app.current].bytes().unwrap() == was && steps(&mut b) == before);
    }
}
