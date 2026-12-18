use super::tests::Bench;
use super::*;

fn equations(b: &mut Bench) -> Vec<String> {
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let p = std::env::temp_dir().join(format!("oficina-ec-{}-{:p}.docx", std::process::id(), &bytes));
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
