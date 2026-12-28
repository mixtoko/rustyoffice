//! Fields with the slide's title, the file and its author: what the presentation is told about
//! them, and how a footer's fields look while they are typed (`&[Archivo]`).
use super::*;
use presentation::TOKENS;

/// What each of `TOKENS` is called in the footer dialog.
pub(super) const NAMES: [&str; 3] = ["Título", "Archivo", "Autor"];

/// Tells the presentation of a tab where it is and who wrote it.
pub(in crate::ui) fn tell(p: &mut Tab) {
    let author = match &p.props {
        Some(x) => Some(x.0.author.clone()),
        None => p.path.as_os_str().is_empty().then(crate::settings::user_name),
    };
    let View::Slides(v) = &mut p.view else { return };
    let Some(e) = v.editor.as_mut() else { return };
    let path = crate::mcp::shown(&p.path).to_string_lossy();
    // One never saved goes by the name of its tab.
    e.set_path(Some(if path.is_empty() { &p.title } else { &path }));
    if let Some(a) = author {
        e.set_author(&a);
    }
}

/// A footer as it is typed, and back.
pub(super) fn shown(s: &str) -> String {
    TOKENS.iter().zip(NAMES).fold(s.to_string(), |s, (t, n)| s.replace(&format!("&[{}]", t.0), &token(n)))
}
pub(super) fn typed(s: &str) -> String {
    TOKENS.iter().zip(NAMES).fold(s.to_string(), |s, (t, n)| s.replace(&token(n), &format!("&[{}]", t.0)))
}
pub(super) fn token(name: &str) -> String {
    format!("&[{}]", crate::lang::tr(name))
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_footer_with_the_name_of_the_file() {
        assert_eq!(typed(&shown("&[title], &[file] & &[author] &[x]")), "&[title], &[file] & &[author] &[x]");
        let d = testdir::TempDir::new("slide-names");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        b.app.open_footer();
        b.app.dialog_action(crate::ui::dialog::Act::Toggle(super::super::footer::PIE));
        b.app.dialog_action(crate::ui::dialog::Act::Button(super::super::footer::INSERT + 1));
        b.app.dialog_action(crate::ui::dialog::Act::Button(super::super::footer::THIS_ONE));
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        let text = |b: &mut Bench| b.app.with_slides(|v, f| v.editor.as_mut().unwrap().draw(0, f)).unwrap().0.text();
        let title = b.app.tabs[b.app.current].title.clone();
        assert!(text(&mut b).contains(title.split(' ').next().unwrap()), "{}", text(&mut b));
        for name in ["talk.pptx", "other.odp"] {
            let path = d.join(name);
            let id = b.app.tabs[b.app.current].id;
            b.app.save_to(id, path.clone());
            b.paint();
            assert!(text(&mut b).contains(name));
            let (mut q, _) = crate::formats::package(&path).unwrap();
            let p = presentation::read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap();
            assert!(p.pages[0].text().contains(name), "{}", p.pages[0].text());
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
