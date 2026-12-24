//! What is inserted whole (forms, indexes) and cells that are merged, with the changes tracked.
use super::forms::{FormKind, FormValue};
use super::tracked_wide_tests::{bytes_of, cell, keys, open, p, pp, r, table};
use super::tracked_more_tests::place;
use super::*;

/// All there is but what never is the same: the document as it is written.
fn seen(e: &Editor) -> String {
    let mut root = e.tree.root.clone();
    root.walk_mut(&mut |x| {
        x.children.retain(|h| !matches!(h, Child::E(y) if matches!(y.local(), "bookmarkStart" | "bookmarkEnd")));
        for n in ["rPr", "pPr", "trPr"] {
            if x.child(n).is_some_and(|q| q.children.is_empty()) {
                x.remove(n);
            }
        }
        // Runs alike that are together are one.
        let mut v: Vec<Child> = vec![];
        for h in std::mem::take(&mut x.children) {
            if let (Some(Child::E(a)), Child::E(b)) = (v.last_mut(), &h) {
                let of = |r: &Elem| (r.child("rPr").map(|q| format!("{:?}", q.to_node())), r.elems().filter(|t| !t.is("rPr")).all(|t| t.is("t")));
                if a.is("r") && b.is("r") && of(a) == of(b) && of(a).1 {
                    let t = a.elems().chain(b.elems()).filter(|t| t.is("t")).map(|t| t.text()).collect::<String>();
                    if let Some(k) = a.child_mut("t") {
                        k.set_text(&t);
                    }
                    continue;
                }
            }
            v.push(h);
        }
        x.children = v;
        x.remove("id");
        for a in ["w:id", "xml:space", "mc:Ignorable", "xmlns:w14", "xmlns:mc"] {
            x.remove_attr(a);
        }
    });
    let mut s = String::new();
    root.write(&mut s);
    // The names of the bookmarks of an index are numbered from what there is.
    while let Some(i) = s.find("_Toc1") {
        s.replace_range(i..i + 13, "toc");
    }
    // What is left without anything.
    for _ in 0..2 {
        for n in ["rPr", "pPr", "trPr"] {
            s = s.replace(&format!("<w:{n}/>"), "").replace(&format!("<w:{n}></w:{n}>"), "");
        }
        s = s.replace("<w:p></w:p>", "<w:p/>");
    }
    s
}
pub(super) type Edit<'a> = &'a dyn Fn(&mut Editor);
/// Accepting all is as without tracking, and rejecting all as it was; also one by one, and undone.
pub(super) fn same(body: &str, make: Edit) {
    let bytes = bytes_of(body);
    let done = |tracks: bool| {
        let mut e = open(&bytes);
        e.doc.track_changes = tracks;
        make(&mut e);
        assert!(!e.unrecorded);
        e
    };
    let was = seen(&open(&bytes));
    let plain = seen(&done(false));
    assert_ne!(was, plain);
    for accept in [true, false] {
        let want = if accept { &plain } else { &was };
        let mut e = done(true);
        let s = (e.start(), e.start());
        let now = seen(&e);
        e.resolve_all_changes(s, accept).unwrap();
        assert_eq!(&seen(&e), want, "all, {accept}");
        e.undo(false).unwrap();
        assert_eq!(seen(&e), now, "undone");
        for back in [false, true] {
            let mut e = done(true);
            for _ in 0..200 {
                let v = e.list_changes();
                let Some(c) = (if back { v.last() } else { v.first() }) else { break };
                e.resolve_changes((e.start(), e.start()), std::slice::from_ref(c), accept).unwrap();
            }
            assert_eq!(&seen(&e), want, "one by one, {accept} {back}");
        }
    }
}
fn caret(p: TextPos) -> Selection {
    (p, p)
}
fn type_in(e: &mut Editor, hint: &str, t: &str) -> Selection {
    let s = caret(place(e, hint, false));
    keys(e, s, t).unwrap()
}
fn hint(pr: &str, run: &str) -> String {
    format!("<w:sdt><w:sdtPr>{pr}<w:showingPlcHdr/><w:text/></w:sdtPr><w:sdtContent><w:r>{run}<w:t>Click here</w:t></w:r></w:sdtContent></w:sdt>")
}
/// As this program leaves it, and as Word does with the name of its style in another language.
fn hints() -> [String; 3] {
    let word = |s: &str| hint("<w:placeholder><w:docPart w:val=\"X\"/></w:placeholder>", &format!("<w:rPr><w:rStyle w:val=\"{s}\"/></w:rPr>"));
    [hint("", "<w:rPr><w:color w:val=\"808080\"/></w:rPr>"), word("PlaceholderText"), word("Textodelmarcador")]
}

#[test]
fn typing_in_a_field_with_its_hint() {
    for h in hints() {
        let body = p(&format!("{}{h}{}", r("a"), r("b")));
        same(&body, &|e| {
            type_in(e, "Click", "xyz");
        });
        // What is typed goes on in it, and once empty it has its hint again.
        let mut e = open(&bytes_of(&body));
        e.doc.track_changes = true;
        let s = type_in(&mut e, "Click", "xyz");
        let f = e.form_at(s.1).unwrap();
        assert!(!f.hint);
        e.write((f.start, f.end), "", &[]).unwrap();
        assert_eq!(seen(&e), seen(&open(&bytes_of(&body))));
        assert!(e.list_changes().is_empty());
    }
}
#[test]
fn emptying_and_changing_a_field() {
    let field = p(&format!("{}<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>{}", r("a"), r("value"), r("b")));
    same(&field, &|e| {
        let s = (place(e, "value", false), place(e, "value", true));
        e.write(s, "", &[]).unwrap();
    });
    same(&field, &|e| {
        let s = (place(e, "value", false), place(e, "value", true));
        e.write(s, "x", &[]).unwrap();
    });
}
#[test]
fn boxes_and_lists() {
    let check = "<w:sdt><w:sdtPr><w14:checkbox xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w14:checked w14:val=\"0\"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>☐</w:t></w:r></w:sdtContent></w:sdt>";
    let body = p(&format!("{}{check}{}", r("a"), r("b")));
    let tick = |e: &mut Editor, b: bool| {
        let f = e.all_forms()[0].0.clone();
        e.set_form(&f, FormValue::Check(b)).unwrap();
    };
    same(&body, &|e| tick(e, true));
    let mut e = open(&bytes_of(&body));
    e.doc.track_changes = true;
    tick(&mut e, true);
    tick(&mut e, false);
    assert_eq!(seen(&e), seen(&open(&bytes_of(&body))));

    let list = "<w:sdt><w:sdtPr><w:showingPlcHdr/><w:dropDownList><w:listItem w:displayText=\"One\" w:value=\"1\"/><w:listItem w:displayText=\"Two\" w:value=\"2\"/></w:dropDownList></w:sdtPr><w:sdtContent><w:r><w:rPr><w:color w:val=\"808080\"/></w:rPr><w:t>Choose</w:t></w:r></w:sdtContent></w:sdt>";
    same(&p(&format!("{}{list}{}", r("a"), r("b"))), &|e| {
        let f = e.all_forms()[0].0.clone();
        e.set_form(&f, FormValue::Item(1)).unwrap();
        let f = e.all_forms()[0].0.clone();
        e.set_form(&f, FormValue::Item(0)).unwrap();
    });
}
/// It was written as if it had always been there.
#[test]
fn typing_beside_a_box() {
    let check = "<w:sdt><w:sdtPr><w14:checkbox xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w14:checked w14:val=\"0\"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>☐</w:t></w:r></w:sdtContent></w:sdt>";
    for (body, after) in [(p(&format!("{}{check}", r("a"))), true), (p(&format!("{check}{}", r("a"))), true), (p(check), false)] {
        same(&body, &|e| {
            let s = caret(place(e, "☐", after));
            keys(e, s, "xy").unwrap();
        });
        same(&body, &|e| {
            let s = caret(place(e, "☐", after));
            if after {
                e.insert_date(s, "d/M/yy", "es-ES", true).unwrap();
            } else {
                e.write(s, "z", &[]).unwrap();
            }
        });
    }
}
#[test]
fn inserting_fields() {
    let kinds = [FormKind::Text, FormKind::Rich, FormKind::Check(false), FormKind::List { items: vec!["One".into()], free: false }, FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() }];
    for kind in kinds {
        for at in ["one", "o"] {
            same(&p(&r("one")), &|e| {
                let s = caret(place(e, at, true));
                e.insert_form(s, "Name", &kind).unwrap();
            });
        }
    }
    same(&p(&r("one")), &|e| {
        let s = caret(place(e, "one", true));
        let s = e.insert_form(s, "Name", &FormKind::Text).unwrap();
        keys(e, caret(s.0), "xy").unwrap();
    });
}
#[test]
fn inserting_indexes() {
    let head = |t: &str| pp("<w:outlineLvl w:val=\"0\"/>", &r(t));
    for body in [[p(&r("one")), head("Title"), p(&r("two"))].concat(), [p(&r("one")), p(""), head("Title"), p(&r("two"))].concat()] {
        let page = |_: u32| Some(1);
        let makes: [Edit; 6] = [
            &|e| _ = e.insert_toc(caret(TextPos { p: e.ids[1], i: 0 }), &page).unwrap(),
            &|e| _ = e.insert_table_of_figures(caret(TextPos { p: e.ids[1], i: 0 }), "Figura", "Figures", &page).unwrap(),
            &|e| _ = e.insert_bibliography(caret(TextPos { p: e.ids[1], i: 0 }), "Sources").unwrap(),
            &|e| _ = e.insert_alphabetical_index(caret(TextPos { p: e.ids[1], i: 0 }), "Index", true, &page).unwrap(),
            &|e| _ = e.insert_alphabetical_index(caret(TextPos { p: e.ids[1], i: 0 }), "", true, &page).unwrap(),
            // Brought up to date before deciding on it.
            &|e| {
                e.insert_toc(caret(TextPos { p: e.ids[1], i: 0 }), &page).unwrap();
                let s = caret(place(e, "two", false));
                e.insert_toc(s, &|_| Some(3)).unwrap();
            },
        ];
        for make in &makes {
            same(&body, *make);
        }
    }
    same(&p(&r("one")), &|e| {
        let s = caret(place(e, "one", true));
        e.insert_index_entry(s, "one", "").unwrap();
    });
}
fn grid() -> String {
    let c = |t: &str| cell("", &p(&r(t)));
    let row = |a: &str, b: &str, d: &str| [c(a), c(b), c(d)].concat();
    [p(&r("ZZ")), table(3, &[row("a", "b", "c"), row("d", "e", "f"), row("g", "h", "i"), row("j", "k", "l")]), p(&r("ZY"))].concat()
}
#[test]
fn merging_and_splitting_cells() {
    let between = |e: &Editor, a: &str, b: &str| (place(e, a, false), place(e, b, true));
    for (a, b) in [("a", "b"), ("d", "g"), ("a", "e"), ("j", "l"), ("e", "l")] {
        same(&grid(), &|e| {
            let s = between(e, a, b);
            e.merge_cells(s).unwrap();
        });
    }
    let c = |pr: &str, t: &str| cell(pr, &p(&r(t)));
    let merged = [p(&r("ZZ")), table(3, &[
        [c("<w:gridSpan w:val=\"2\"/>", "w"), c("", "c")].concat(),
        [c("<w:vMerge w:val=\"restart\"/>", "v"), c("", "e"), c("", "f")].concat(),
        [cell("<w:vMerge/>", &p("")), c("", "h"), c("", "i")].concat(),
    ]), p(&r("ZY"))].concat();
    for t in ["w", "v"] {
        same(&merged, &|e| _ = e.split_cell(place(e, t, false)).unwrap());
    }
    // The cells below go on being of the same one.
    same(&merged, &|e| {
        let s = between(e, "e", "f");
        e.merge_cells(s).unwrap();
    });
    // The cursor is in the cell that stays.
    let mut e = open(&bytes_of(&grid()));
    e.doc.track_changes = true;
    let s = between(&e, "a", "b");
    let s = e.merge_cells(s).unwrap();
    keys(&mut e, s, "X").unwrap();
    e.resolve_all_changes(s, true).unwrap();
    assert!(seen(&e).contains(">Xa<"), "{}", seen(&e));
}
#[test]
fn splitting_and_joining_tables() {
    for t in ["d", "j"] {
        same(&grid(), &|e| {
            let s = caret(place(e, t, false));
            e.split_table(s).unwrap();
        });
    }
    let one = |t: &str| table(1, &[cell("", &p(&r(t)))]);
    same(&[p(&r("ZZ")), one("a"), p(""), p(""), one("b"), p(&r("ZY"))].concat(), &|e| {
        let s = caret(place(e, "a", false));
        e.join_tables(s).unwrap();
    });
    // And back.
    let mut e = open(&bytes_of(&grid()));
    e.doc.track_changes = true;
    let s = caret(place(&e, "d", false));
    e.split_table(s).unwrap();
    let s = caret(place(&e, "a", false));
    e.join_tables(s).unwrap();
    e.resolve_all_changes(s, true).unwrap();
    assert_eq!(seen(&e), seen(&open(&bytes_of(&grid()))));
}
#[test]
fn a_field_that_is_deleted_again_leaves_nothing() {
    let bytes = bytes_of(&p(&r("one two")));
    let mut e = open(&bytes);
    e.doc.track_changes = true;
    let s = caret(place(&e, "one", true));
    let s = e.insert_form(s, "f", &FormKind::Text).unwrap();
    e.write((s.0, TextPos { i: s.1.i + 1, ..s.1 }), "", &[]).unwrap();
    e.resolve_all_changes(caret(e.start()), false).unwrap();
    assert_eq!(seen(&e), seen(&open(&bytes)));
}
/// What was struck out was still listed.
#[test]
fn an_index_does_not_list_what_is_deleted() {
    let head = |t: &str| pp("<w:outlineLvl w:val=\"0\"/>", &r(t));
    same(&[p(&r("one")), head("Good title"), head("Gone"), p(&r("two"))].concat(), &|e| {
        for t in ["Good ", "Gone"] {
            let s = (place(e, t, false), place(e, t, true));
            e.write(s, "", &[]).unwrap();
        }
        let s = caret(place(e, "one", false));
        e.insert_toc(s, &|_| Some(1)).unwrap();
    });
}
/// Its page number was lost when rejecting.
#[test]
fn a_page_number_before_a_table_just_pasted() {
    use super::tracked_wide_tests::field;
    same(&[p(&r("abc")), p(&field("PAGE", &r("1"))), p(&r("d"))].concat(), &|e| {
        let end = TextPos { p: e.ids[1], i: e.len(e.ids[1]) };
        e.paste_html(caret(end), "<table><tr><td>t</td><td>u</td></tr></table>").unwrap();
        let s = e.spread((place(e, "abc", false), place(e, "t", true)));
        e.write(s, "x", &[]).unwrap();
    });
}
