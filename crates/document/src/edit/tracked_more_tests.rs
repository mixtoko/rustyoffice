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
