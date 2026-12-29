//! What went wrong after several edits, one by one: accepting all is having edited without tracking,
//! rejecting all is the document of before, and deciding on the changes little by little is the same.
use super::tracked_wide_tests::*;
use super::*;

/// The place before the first letter of a text, or after its last one.
pub(super) fn place(e: &Editor, t: &str, after: bool) -> TextPos {
    let found = e.ids.iter().find_map(|p| e.logical(*p).find(t).map(|i| TextPos { p: *p, i: (i + if after { t.len() } else { 0 }) as u32 }));
    found.unwrap_or_else(|| panic!("no {t:?} in {:?}", text(e)))
}
fn text(e: &Editor) -> Vec<String> {
    seen_as(e, Level::Text, true)
}
fn all(e: &mut Editor, accept: bool) -> Vec<String> {
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, accept).unwrap();
    text(e)
}
/// Does it with and without tracking, and gives what is left accepting.
fn same(body: &str, make: impl Fn(&mut Editor)) -> Vec<String> {
    let bytes = bytes_of(body);
    let done = |tracks: bool| {
        let mut e = open(&bytes);
        e.doc.track_changes = tracks;
        make(&mut e);
        e
    };
    assert_eq!(all(&mut done(true), false), all(&mut open(&bytes), false), "rejecting");
    let accepted = all(&mut done(true), true);
    assert_eq!(accepted, all(&mut done(false), true), "accepting");
    accepted
}
fn caret(p: TextPos) -> Selection {
    (p, p)
}
fn two(a: &str, b: &str) -> String {
    format!("{}{}", cell("", &p(&r(a))), cell("", &p(&r(b))))
}
fn delete(e: &mut Editor, t: &str) {
    let s = (place(e, t, false), place(e, t, true));
    e.write(s, "", &[]).unwrap();
}
/// Deletes from after a text to the beginning of another: the end of the paragraph.
fn join(e: &mut Editor, a: &str, b: &str) {
    let s = (place(e, a, true), place(e, b, false));
    e.write(s, "", &[]).unwrap();
}

#[test]
fn a_column_break_inside_what_was_just_typed_stays() {
    let v = same(&p(&r("a")), |e| {
        let s = keys(e, caret(place(e, "a", true)), "xy").unwrap();
        e.write(caret(TextPos { i: s.1.i - 1, ..s.1 }), "\u{b}", &[]).unwrap();
    });
    assert_eq!(v.concat().matches("type=column").count(), 1, "{v:?}");
}
#[test]
fn captions_somebody_inserted_have_their_numbers() {
    let v = same(&format!("{}{}", p(&r("a")), p(&r("b"))), |e| {
        e.insert_caption(caret(place(e, "b", true)), "Figura", "second").unwrap();
        e.insert_caption(caret(place(e, "a", true)), "Figura", "first").unwrap();
    });
    assert!(v.contains(&"P Figura 1: first".into()) && v.contains(&"P Figura 2: second".into()), "{v:?}");
}
#[test]
fn what_is_typed_in_a_deleted_row_or_column_is_not_lost() {
    for column in [false, true] {
        let mut e = open(&bytes_of(&format!("{}{}", table(2, &[two("a", "b"), two("c", "d")]), p(&r("z")))));
        e.doc.track_changes = true;
        e.table(place(&e, "c", false), column, true).unwrap();
        let c = place(&e, "c", true);
        let s = keys(&mut e, caret(c), "new").unwrap();
        assert!(e.exists(s.1));
        let v = all(&mut e, true);
        assert!(v.contains(&"P new".into()), "{v:?}");
        // Also over a selection that ends out of it.
        let mut e = open(&bytes_of(&format!("{}{}", table(2, &[two("a", "b"), two("c", "d")]), p(&r("z")))));
        e.doc.track_changes = true;
        e.table(place(&e, "a", false), column, true).unwrap();
        let s = (place(&e, "a", false), place(&e, "d", true));
        e.write(s, "new", &[]).unwrap();
        let v = all(&mut e, true);
        assert!(v.concat().contains("new"), "{v:?}");
    }
}
#[test]
fn joined_paragraphs_move_as_one() {
    let body = [p(&r("one")), p(&r("two")), p(&r("three"))].concat();
    let v = same(&body, |e| {
        join(e, "one", "two");
        e.move_paragraphs(caret(place(e, "three", false)), true).unwrap();
    });
    assert_eq!(v, ["P three", "P onetwo", ""]);
    let v = same(&body, |e| {
        join(e, "one", "two");
        e.move_paragraphs(caret(place(e, "one", false)), false).unwrap();
    });
    assert_eq!(v, ["P three", "P onetwo", ""]);
}
#[test]
fn joined_paragraphs_are_copied_as_one() {
    let v = same(&[p(&r("one")), p(&r("two")), p(&r("z"))].concat(), |e| {
        join(e, "one", "two");
        let c = e.copy((place(e, "one", false), place(e, "two", true))).unwrap();
        e.paste(caret(place(e, "z", true)), &c).unwrap();
    });
    assert_eq!(v, ["P onetwo", "P zonetwo", ""]);
}
#[test]
fn tabs_that_are_inserted_divide_a_text_in_cells_and_deleted_ones_do_not() {
    let v = same(&[p(&r("ab")), p(&r("z"))].concat(), |e| {
        e.write(caret(place(e, "a", true)), "\t", &[]).unwrap();
        e.text_to_table((place(e, "a", false), place(e, "b", true)), "\t", false).unwrap();
    });
    assert_eq!(v.iter().filter(|x| *x == "cell ").count(), 2, "{v:?}");
    let v = same(&[p(&format!("{}<w:r><w:tab/></w:r>{}", r("a"), r("b"))), p(&r("z"))].concat(), |e| {
        delete(e, "\t");
        e.text_to_table((place(e, "a", false), place(e, "b", true)), "\t", false).unwrap();
    });
    assert_eq!(v.iter().filter(|x| *x == "cell ").count(), 1, "{v:?}");
}
#[test]
fn a_table_after_only_deleted_text_leaves_no_empty_line_above() {
    let v = same(&[p(&r("ab")), p(&r("z"))].concat(), |e| {
        delete(e, "a");
        e.insert_table(caret(place(e, "b", false)), 1, 1).unwrap();
    });
    assert_eq!(v[0], "[", "{v:?}");
}
#[test]
fn paragraphs_are_sorted_without_what_is_deleted() {
    let v = same(&[p(&r("xc")), p(&r("b")), p(&r("d"))].concat(), |e| {
        delete(e, "x");
        let s = (place(e, "c", true), place(e, "d", true));
        e.sort_paragraphs(s, &SortBy { keys: vec![(None, true)], ..Default::default() }).unwrap();
    });
    assert_eq!(v, ["P d", "P c", "P b", ""]);
}
#[test]
fn a_caption_after_a_section_break_of_the_same_author_goes_with_it() {
    same(&[p(&r("ab")), p(&r("z"))].concat(), |e| {
        e.section_break(caret(place(e, "a", true))).unwrap();
        e.insert_caption(caret(place(e, "a", true)), "Figura", "x").unwrap();
    });
}

/// Decides on all, going from one to the next.
fn one_by_one(e: &mut Editor, accept: bool, d: i32) -> Vec<String> {
    let mut s = caret(e.start());
    for _ in 0..100 {
        let Some(x) = e.next_change(s.1, d) else { break };
        s = e.decide(x, accept).unwrap();
    }
    assert!(e.list_changes().is_empty() && e.next_change(e.start(), 1).is_none());
    text(e)
}
/// What has no place in the text is also a change: nobody could decide on it alone.
#[test]
fn a_deleted_break_note_or_page_number_can_be_decided_alone() {
    let del = |x: &str| by("del", "Ana", x);
    let bodies = [
        p(&format!("{}{}{}", r("a"), del("<w:r><w:br/></w:r>"), r("b"))),
        p(&format!("{}{}{}", r("a"), del("<w:r><w:br w:type=\"page\"/></w:r>"), r("b"))),
        p(&format!("{}{}{}", r("a"), del(NOTE), r("b"))),
        p(&format!("{}{}", r("a"), del(&field("PAGE", &r("1"))))),
        p(&format!("{}<w:fldSimple w:instr=\" PAGE \">{}</w:fldSimple>", r("a"), del(&r("1")))),
        p(&format!("{}<w:fldSimple w:instr=\" PAGE \">{}</w:fldSimple>", r("a"), by("ins", "Ana", &r("1")))),
        p(&format!("{}{}", r("a"), by("ins", "Ana", &format!("<w:fldSimple w:instr=\" PAGE \">{}</w:fldSimple>", r("1"))))),
    ];
    for body in bodies {
        let bytes = bytes_of(&body);
        for (accept, d) in [(true, 1), (true, -1), (false, 1), (false, -1)] {
            let mut e = open(&bytes);
            assert_eq!(e.list_changes().len(), 1, "{body}");
            assert_eq!(e.list_changes()[0].author, "Ana");
            assert_eq!(one_by_one(&mut e, accept, d), all(&mut open(&bytes), accept), "{accept} {body}");
        }
    }
}
/// What somebody deletes of what another one inserted, with its paragraph or its row, is a change of
/// its own: accepting that it was inserted does not take it away.
#[test]
fn what_another_one_changed_inside_an_insertion_is_apart() {
    let (ins, del) = ("<w:rPr><w:ins w:id=\"7\" w:author=\"Ana\"/></w:rPr>", |t: &str| by("del", "Luis", &r(t)));
    let inside = pp(ins, &by("ins", "Ana", &format!("{}{}", r("keep "), del("this"))));
    let row = format!("<w:tr><w:trPr><w:ins w:id=\"8\" w:author=\"Ana\"/></w:trPr>{}</w:tr>", cell("", &inside));
    for body in [format!("{inside}{}", p(&r("z"))), format!("{}{}", table(1, &[cell("", &p(&r("a"))), row]), p(&r("z")))] {
        let mut e = open(&bytes_of(&body));
        let v = e.list_changes();
        assert_eq!(v.iter().map(|c| c.author.as_str()).filter(|a| *a == "Luis").count(), 1, "{v:?}");
        let s = caret(e.start());
        let ana: Vec<_> = v.iter().filter(|c| c.author == "Ana").cloned().collect();
        e.resolve_changes(s, &ana, true).unwrap();
        assert!(text(&e).concat().contains("keep <del>~this~"), "{:?}", text(&e));
        let luis = e.list_changes();
        assert!(luis.len() == 1 && luis[0].author == "Luis", "{luis:?}");
        e.resolve_changes(s, &luis, false).unwrap();
        assert!(text(&e).concat().contains("keep this"), "{:?}", text(&e));
    }
}
#[test]
fn rejecting_that_an_inserted_row_was_deleted_leaves_it_inserted() {
    let row = format!("<w:tr><w:trPr><w:ins w:id=\"8\" w:author=\"Ana\"/><w:del w:id=\"9\" w:author=\"Luis\"/></w:trPr>{}</w:tr>", cell("", &p(&by("ins", "Ana", &by("del", "Luis", &r("new"))))));
    let mut e = open(&bytes_of(&format!("{}{}", table(1, &[cell("", &p(&r("a"))), row]), p(&r("z")))));
    let v = e.list_changes();
    assert_eq!((v.len(), v[0].author.as_str(), v[0].kind), (1, "Luis", ChangeKind::Deleted), "{v:?}");
    let s = caret(e.start());
    e.resolve_changes(s, &v, false).unwrap();
    assert!(text(&e).contains(&"P <ins>new".into()), "{:?}", text(&e));
    assert_eq!(e.list_changes()[0].author, "Ana");
}
#[test]
fn a_pasted_table_rejected_change_by_change_leaves_the_paragraph_whole() {
    for d in [1, -1] {
        let bytes = bytes_of(&[p(&r("ab")), p(&r("z"))].concat());
        let mut e = open(&bytes);
        e.doc.track_changes = true;
        let s = caret(place(&e, "a", true));
        e.paste_html(s, "<table><tr><td>t</td><td>u</td></tr></table>").unwrap();
        assert_eq!(one_by_one(&mut e, false, d), ["P ab", "P z", ""], "{d}");
    }
}
/// The last row that goes takes the table with it, and there is no table to say how it looks.
#[test]
fn accepting_all_those_of_a_list_with_a_table_that_goes() {
    let mut e = open(&bytes_of(&format!("{}{}", table(1, &[cell("", &p(&r("a")))]), p(&r("z")))));
    e.doc.track_changes = true;
    let a = place(&e, "a", false);
    e.set_cell_margins(caret(a), [1., 2., 3., 4.], true).unwrap();
    e.table(place(&e, "a", false), false, true).unwrap();
    let v = e.list_changes();
    let s = caret(e.start());
    e.resolve_changes(s, &v, true).unwrap();
    assert_eq!(text(&e), ["P z", ""]);
}
/// Without tracking: a text box in one of the cells.
#[test]
fn deleting_from_a_cell_to_another_with_a_text_box() {
    let boxed = |t: &str| p(&format!("{}{}", r(t), text_box(&p(&r("xy")))));
    for (a, b) in [(boxed("b"), p(&r("c"))), (p(&r("b")), boxed("c"))] {
        for tracks in [false, true] {
            let mut e = open(&bytes_of(&format!("{}{}", table(2, &[format!("{}{}", cell("", &a), cell("", &b))]), p(&r("z")))));
            e.doc.track_changes = tracks;
            let s = (place(&e, "b", false), place(&e, "c", true));
            e.write(s, "", &[]).unwrap();
            let v = all(&mut e, true);
            assert!(!v.concat().contains(['b', 'y']) && v.contains(&"P z".into()), "{v:?}");
        }
    }
    // After the box: it is not in the selection.
    for tracks in [false, true] {
        let mut e = open(&bytes_of(&format!("{}{}", boxed("b"), table(1, &[cell("", &p(&r("c")))]))));
        e.doc.track_changes = tracks;
        let end = TextPos { p: e.ids[0], i: e.len(e.ids[0]) };
        let s = (end, place(&e, "c", false));
        e.write(s, "", &[]).unwrap();
        let v = all(&mut e, true);
        assert!(v[0].contains("xy"), "{v:?}");
    }
}

/// It went to the beginning, which in a long document is far from where one was.
#[test]
fn the_cursor_stays_where_it_was_when_deciding_on_everything() {
    let body = [p(&r("one")), p(&r("two three four")), p(&r("five")), p(&r("six"))].concat();
    for (at, accepted, rejected) in [("four", ("two NEW fo", "ur"), ("two three fo", "ur")), ("six", ("fiveADDsi", "x"), ("si", "x")), ("three", ("two NEW", " four"), ("two t", "hree four"))] {
        for accept in [true, false] {
            let mut e = open(&bytes_of(&body));
            e.doc.track_changes = true;
            delete(&mut e, "three");
            let s = caret(place(&e, "three", true));
            e.write(s, "NEW", &[]).unwrap();
            join(&mut e, "five", "six");
            let s = caret(place(&e, "five", true));
            e.write(s, "ADD", &[]).unwrap();
            let c = place(&e, at, false);
            let s = e.resolve_all_changes(caret(TextPos { i: c.i + if at == "three" { 1 } else { 2 }, ..c }), accept).unwrap().0;
            let t = e.logical(s.p);
            let (a, b) = t.split_at(s.i as usize);
            let want = if accept { accepted } else { rejected };
            assert!(a == want.0 || at == "three" && accept && a == "two ", "{at} {accept}: {a:?} {b:?}");
        }
    }
}
/// The text just written after a number that is worked out again does not go into it.
#[test]
fn what_replaces_own_text_after_a_field_is_not_lost() {
    let v = same(&p(&r("ab")), |e| {
        e.insert_caption(caret(place(e, "b", true)), "Figura", "pie").unwrap();
        let s = (place(e, ": pie", false), place(e, ": pie", true));
        keys(e, s, " new").unwrap();
        // The numbers are put again.
        let s = caret(place(e, "a", true));
        e.insert_caption(s, "Figura", "first").unwrap();
    });
    assert!(v.contains(&"P Figura 2 new".into()), "{v:?}");
}
/// A table of the same author in a row that another one inserted is a change apart.
#[test]
fn an_own_table_in_a_row_of_another_one_is_in_the_list() {
    let row = |c: &str| format!("<w:tr><w:trPr><w:ins w:id=\"8\" w:author=\"Ana\"/></w:trPr>{c}</w:tr>");
    let bytes = bytes_of(&format!("{}{}", table(1, &[cell("", &p(&r("a"))), row(&cell("", &pp("", &by("ins", "Ana", &r("b")))))]), p(&r("z"))));
    let before = text(&open(&bytes));
    let mut e = open(&bytes);
    e.doc.track_changes = true;
    let s = caret(place(&e, "b", true));
    e.insert_table(s, 1, 2).unwrap();
    for d in [1, -1] {
        assert!(e.next_change(e.start(), d).is_some());
    }
    let v: Vec<_> = e.list_changes().into_iter().filter(|c| c.author != "Ana").collect();
    assert!(!v.is_empty());
    let s = caret(e.start());
    e.resolve_changes(s, &v, false).unwrap();
    assert_eq!(text(&e).into_iter().filter(|x| x != "P ").collect::<Vec<_>>(), before.into_iter().filter(|x| x != "P ").collect::<Vec<_>>());
    assert_eq!(e.list_changes()[0].author, "Ana");
}
/// Its end was struck out, and nothing was joined to it for the table that followed.
#[test]
fn deleting_an_own_table_does_not_join_what_was_around_it() {
    for all_of_it in [false, true] {
        let v = same(&[p(&r("abc")), p(&r("de")), p(&r("f"))].concat(), |e| {
            let s = (place(e, "bc", false), place(e, "de", true));
            e.paste_html(s, "<table><tr><td>t</td><td>u</td></tr></table>").unwrap();
            if all_of_it {
                e.remove_table(place(e, "t", false)).unwrap();
            } else {
                let s = e.spread((place(e, "t", false), place(e, "f", false)));
                e.write(s, "", &[]).unwrap();
            }
        });
        assert_eq!((v[0].as_str(), v.iter().any(|x| x == "P f")), ("P a", true), "{v:?}");
    }
}
#[test]
fn what_is_struck_out_in_a_word_does_not_divide_it() {
    let v = same(&p(&r("one abx ycd two")), |e| {
        delete(e, "x y");
        e.letter_case(caret(place(e, "one a", true)), Some(LetterCase::Upper)).unwrap();
    });
    assert_eq!(v[0], "P one ABCD two");
}
#[test]
fn a_section_break_in_an_empty_item_of_a_list_can_be_rejected() {
    let item = |x: &str| pp("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>", x);
    let v = same(&[item(&r("a")), item(""), p(&r("z"))].concat(), |e| {
        let s = caret(TextPos { p: e.ids[1], i: 0 });
        let n = e.done.len();
        e.section_break(s).unwrap();
        assert_eq!(e.done.len(), n + 1);
    });
    assert_eq!(v[0], "P a", "{v:?}");
}
/// Of what is deleted, all is seen: also what has no letters. But it takes no place in the text.
#[test]
fn what_is_deleted_without_being_text_is_drawn() {
    let del = |x: &str| by("del", "Ana", x);
    for (x, live) in [("<w:r><w:br/></w:r>", false), (NOTE, false), (&field("PAGE", &r("1")), true), (&field("DATE", &r("1/1/26")), true)] {
        let e = open(&bytes_of(&p(&format!("{}{}{}", r("a"), del(x), r("b")))));
        let q = e.paragraph(e.ids[0]).unwrap();
        assert_eq!((q.logical().as_str(), q.chunks.len()), ("ab", 3), "{x}");
        let RunContent::Gone(g) = &q.chunks[1].content else { panic!("{:?}", q.chunks[1]) };
        assert_eq!(!matches!(&**g, RunContent::Text(_)), live, "{x}");
        assert!(q.chunks[1].prop.change.is_some());
        assert_eq!(q.whole_letters(2), 2);
    }
}

/// A bookmark and a comment on a text that goes into a table, or elsewhere, go with it: with the
/// changes tracked too, also if it is saved before deciding, and moved more than once.
#[test]
fn bookmarks_go_with_what_is_moved() {
    const TEXT: &str = "<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:bookmarkStart w:id=\"5\" w:name=\"Sitio\"/><w:commentRangeStart w:id=\"0\"/><w:r><w:t>two</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:bookmarkEnd w:id=\"5\"/></w:p><w:p><w:r><w:t>three</w:t></w:r></w:p><w:p/>";
    type Make = fn(&mut Editor) -> R<Selection>;
    fn on(e: &Editor) -> Selection {
        let live = |p: &&u32| e.shown_text(**p) == "two";
        let p = *e.ids.iter().find(live).unwrap();
        (TextPos { p, i: 0 }, TextPos { p, i: e.len(p) })
    }
    let edits: [Make; 5] = [
        |e| e.text_to_table(on(e), "\t", false),
        |e| e.move_paragraphs(on(e), true),
        |e| {
            e.move_paragraphs(on(e), true)?;
            e.move_paragraphs(on(e), false)?;
            e.move_paragraphs(on(e), false)
        },
        |e| e.move_text(on(e), e.final_(), false),
        |e| {
            e.move_paragraphs(on(e), true)?;
            // Somebody else moves it again.
            e.author = "Luis".into();
            e.move_paragraphs(on(e), false)
        },
    ];
    let names = |e: &Editor| {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("bookmarkStart") { v.extend(x.attr("name")) });
        v
    };
    let signs = |e: &Editor| marks_in(&seen_as(e, Level::Marks, false)).iter().filter(|s| s.starts_with("sign")).count();
    for (k, make) in edits.iter().enumerate() {
        for tracks in [false, true] {
            let mut e = open(&bytes_of(TEXT));
            e.doc.track_changes = tracks;
            make(&mut e).unwrap();
            // A name is only once.
            let mut now = names(&e);
            now.sort();
            now.dedup();
            assert_eq!(now.len(), names(&e).len(), "{k} {now:?}");
            assert_eq!(e.bookmarks().iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["Sitio"], "{k}");
            let saved = e.bytes().unwrap();
            for mut e in [e, open(&saved)] {
                for accept in [true, false] {
                    let steps = e.undo_step_count();
                    let s = (e.start(), e.start());
                    e.resolve_all_changes(s, accept).unwrap();
                    assert_eq!(names(&e), ["Sitio"], "{k} {tracks} {accept}");
                    assert_eq!(signs(&e), 1, "{k} {tracks} {accept}");
                    let at = e.go_to_bookmark("Sitio").unwrap();
                    assert_eq!(e.logical(at.p), "two");
                    if e.undo_step_count() > steps {
                        e.undo(false);
                    }
                }
            }
        }
    }
}

/// Cut from one paragraph to the end of another, without the mark of the last one: its bookmark goes
/// with its text, and does not stay on the empty paragraph.
#[test]
fn the_bookmark_of_the_last_paragraph_cut_goes_with_its_text() {
    let of = |id: u32, name: &str, t: &str| format!("<w:p><w:bookmarkStart w:id=\"{id}\" w:name=\"{name}\"/><w:r><w:t>{t}</w:t></w:r><w:bookmarkEnd w:id=\"{id}\"/></w:p>");
    let text = format!("<w:p><w:r><w:t>zero</w:t></w:r></w:p>{}{}<w:p><w:r><w:t>three</w:t></w:r></w:p>", of(5, "First", "one"), of(6, "Second", "two"));
    for tracks in [false, true] {
        let mut e = open(&bytes_of(&text));
        e.doc.track_changes = tracks;
        let (a, b, z) = (e.ids[1], e.ids[2], e.ids[3]);
        let s = (TextPos { p: a, i: 0 }, TextPos { p: b, i: e.len(b) });
        let c = e.copy(s).unwrap();
        e.delete(s).unwrap();
        e.paste((TextPos { p: z, i: 0 }, TextPos { p: z, i: 0 }), &c).unwrap();
        let s = (e.start(), e.start());
        e.resolve_all_changes(s, true).unwrap();
        let saved = e.bytes().unwrap();
        for e in [e, open(&saved)] {
            assert_eq!(e.bookmarks().len(), 2, "{tracks}");
            for (name, t) in [("First", "one"), ("Second", "two")] {
                assert!(e.logical(e.go_to_bookmark(name).unwrap().p).starts_with(t), "{tracks} {name}");
            }
        }
    }
}

/// The same when what they are on becomes a link, and when they end in a paragraph that goes away.
#[test]
fn comments_and_bookmarks_go_on_in_links_and_before_what_goes() {
    const TEXT: &str = "<w:p><w:r><w:t>one</w:t></w:r><w:bookmarkStart w:id=\"5\" w:name=\"Sitio\"/><w:commentRangeStart w:id=\"0\"/><w:r><w:t>two</w:t></w:r></w:p><w:p><w:r><w:t>three</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:bookmarkEnd w:id=\"5\"/><w:r><w:t>four</w:t></w:r></w:p>";
    let one = TEXT.replace("</w:t></w:r></w:p><w:p><w:r><w:t>three", "three");
    type Make = fn(&mut Editor) -> R<Selection>;
    let edits: [(&str, Make); 2] = [
        (&one, |e| {
            let p = e.start().p;
            e.set_link((TextPos { p, i: 0 }, TextPos { p, i: e.len(p) }), "https://example.org", "")
        }),
        (TEXT, |e| {
            let p = e.final_().p;
            e.move_paragraphs((TextPos { p, i: 0 }, TextPos { p, i: 0 }), true)
        }),
    ];
    for (k, (text, make)) in edits.iter().enumerate() {
        for accept in [true, false] {
            let mut e = open(&bytes_of(text));
            e.doc.track_changes = true;
            make(&mut e).unwrap();
            let s = (e.start(), e.start());
            e.resolve_all_changes(s, accept).unwrap();
            let v = marks_in(&seen_as(&e, Level::Marks, false));
            for what in ["bookmarkStart", "bookmarkEnd", "commentRangeStart", "commentRangeEnd", "sign"] {
                assert_eq!(v.iter().filter(|s| s.starts_with(what)).count(), 1, "{k} {accept} {what}: {v:?}");
            }
        }
    }
}

/// What another person had struck out is not in what is moved. Without tracking it is, and erasing
/// goes through it letter by letter: after moving, the same keys do not erase the same. The good one
/// is that of the document where it was accepted before.
#[test]
fn erasing_what_was_moved_does_not_go_through_what_others_deleted() {
    let gone = "<w:del w:id=\"9\" w:author=\"Ana\"><w:r><w:delText>de</w:delText></w:r></w:del>";
    let body = |gone: &str| format!("<w:p><w:r><w:t>abc</w:t></w:r>{gone}<w:r><w:t>f</w:t></w:r></w:p><w:p><w:r><w:t>x</w:t></w:r></w:p>");
    let done = |gone: &str, tracks: bool| {
        let mut e = open(&bytes_of(&body(gone)));
        e.doc.track_changes = tracks;
        let s = e.start();
        let s = e.move_paragraphs((s, s), false).unwrap().1;
        let end = TextPos { i: e.len(s.p), ..s };
        let mut s = (end, end);
        for _ in 0..3 {
            s = e.delete_forward(s.1, -1, false).unwrap();
        }
        all(&mut e, true)
    };
    assert_eq!(done(gone, true), ["P x", "P a", ""]);
    assert_eq!(done("", false), done(gone, true));
    assert_eq!(done(gone, false), ["P x", "P abc", ""]);
}

/// What is typed or pasted in place of a text with a bookmark and a comment is under them, and what
/// is cut takes them where it is pasted: the first time, if it is more than one.
#[test]
fn comments_and_bookmarks_stay_on_what_replaces_their_text() {
    const TEXT: &str = "<w:p><w:r><w:t>one </w:t></w:r><w:bookmarkStart w:id=\"5\" w:name=\"Sitio\"/><w:commentRangeStart w:id=\"0\"/><w:r><w:t>two</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:bookmarkEnd w:id=\"5\"/><w:r><w:t> three</w:t></w:r></w:p><w:p><w:r><w:t>last</w:t></w:r></w:p>";
    fn on(e: &Editor, a: u32, b: u32) -> Selection {
        let p = e.start().p;
        (TextPos { p, i: a }, TextPos { p, i: b })
    }
    fn cut(e: &mut Editor, times: u32) -> R<Selection> {
        let s = on(e, 3, 8);
        let c = e.copy(s).unwrap();
        let mut s = e.delete(s)?;
        for _ in 0..times {
            let end = e.final_();
            s = e.paste((end, end), &c)?;
        }
        Ok(s)
    }
    type Make = fn(&mut Editor) -> R<Selection>;
    // What is in the bookmark at the end, and how many comments.
    let edits: [(Make, &str, usize); 7] = [
        (|e| e.write(on(e, 4, 7), "new", &[]), "new", 1),
        (|e| e.paste_text(on(e, 4, 7), "new"), "new", 1),
        (|e| {
            let p = e.final_().p;
            let c = e.copy((TextPos { p, i: 0 }, TextPos { p, i: 3 })).unwrap();
            e.paste(on(e, 4, 7), &c)
        }, "las", 1),
        // With itself.
        (|e| {
            let c = e.copy(on(e, 0, 10)).unwrap();
            e.paste(on(e, 2, 9), &c)
        }, "two", 1),
        (|e| cut(e, 1), "two", 1),
        (|e| cut(e, 2), "two", 2),
        // A copy is only text.
        (|e| {
            let c = e.copy(on(e, 3, 8)).unwrap();
            let end = e.final_();
            e.paste((end, end), &c)
        }, "two", 2),
    ];
    for (k, (make, inside, comments)) in edits.iter().enumerate() {
        let mut e = open(&bytes_of(TEXT));
        e.doc.track_changes = true;
        make(&mut e).unwrap();
        let saved = e.bytes().unwrap();
        for mut e in [e, open(&saved)] {
            for accept in [true, false] {
                let s = (e.start(), e.start());
                e.resolve_all_changes(s, accept).unwrap();
                let all = seen_as(&e, Level::Marks, false).concat();
                let (inside, comments) = if accept { (*inside, *comments) } else { ("two", 1) };
                assert_eq!(all.matches("<bookmarkStart").count(), 1, "{k} {accept} {all}");
                let within = all.split("<bookmarkStart Sitio>").nth(1).and_then(|s| s.split("<bookmarkEnd Sitio>").next()).unwrap_or_else(|| panic!("{k} {accept} {all}"));
                let bare: String = within.split('<').map(|s| s.split_once('>').map_or(s, |x| x.1)).collect();
                assert_eq!(bare, inside, "{k} {accept} {all}");
                assert_eq!(all.matches("<sign").count(), comments, "{k} {accept} {all}");
                e.undo(false);
            }
        }
    }
}
