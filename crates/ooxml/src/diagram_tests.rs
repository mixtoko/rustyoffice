use super::*;
use crate::tree::Tree;

/// Half the size for each letter, and a bit more if they are bold.
fn measure(s: &str, bold: bool) -> f32 {
    s.chars().count() as f32 * if bold { 0.55 } else { 0.5 }
}
fn diagram(kind: Kind, s: &str) -> Diagram {
    Diagram { kind, items: from_lines(s) }
}
fn parsed(s: &str) -> Tree {
    let names = ["p", "a", "xdr", "wps", "wpg", "w"].map(|p| format!("xmlns:{p}=\"urn:{p}\"")).join(" ");
    let t = Tree::read(format!("<x {names}>{s}</x>").as_bytes()).unwrap();
    assert!(t.is_well_formed());
    t
}
const SIZE: (f32, f32) = (600., 320.);

#[test]
fn a_written_list() {
    let items = from_lines("One\n\tTwo\n        Three\n\n                    Too deep\nFour\n   Almost");
    let levels: Vec<u8> = items.iter().map(|i| i.level).collect();
    assert_eq!(levels, [0, 1, 2, 3, 0, 0]);
    assert_eq!(from_lines(&to_lines(&items)), items);
    // The first one has nothing over it.
    assert_eq!(from_lines("        x")[0].level, 0);
    assert!(from_lines(" \n\t\n").is_empty());
}
#[test]
fn nothing_leaves_its_box_nor_covers_another() {
    let few = "Plan\n    Think of it\n    Ask\nDo it\n    Slowly\n        And well\nLook at it\nMend it";
    let alone: String = (0..13).map(|k| format!("Step {k}\n")).collect();
    let many: String = (0..MAX_ITEMS).map(|k| format!("{}Text number {k}\n", STEP.repeat(k * 7 % 4))).collect();
    let long = "A very long text that says many things and goes on ".repeat(9);
    let texts = ["Alone", "One\nTwo", few, &alone, &many, &long, &vec![long.as_str(); 20].join("\n")];
    for kind in Kind::ALL {
        for text in texts {
            for size in [SIZE, (200., 500.), (900., 120.)] {
                let d = diagram(kind, text);
                d.check().unwrap();
                let l = d.lay_out(size, 28., &mut measure);
                assert!(l.letter() > 0. || size != SIZE, "{kind:?} {size:?} {} {}", d.items.len(), l.letter());
                let boxes: Vec<[f32; 4]> = l.plan.parts.iter().map(|p| p.bbox).collect();
                for (k, b) in boxes.iter().enumerate() {
                    assert!(b[0] >= -0.1 && b[1] >= -0.1 && b[0] + b[2] <= size.0 + 0.1 && b[1] + b[3] <= size.1 + 0.1 && b[2] > 0. && b[3] > 0., "{kind:?} {b:?} {size:?} {text}");
                    if kind == Kind::Pyramid {
                        continue;
                    }
                    let said = |k: usize| !l.plan.parts[k].items.is_empty();
                    for c in boxes[..k].iter().enumerate().filter(|c| said(c.0) && said(k)).map(|c| c.1) {
                        let apart = b[0] >= c[0] + c[2] - 0.01 || c[0] >= b[0] + b[2] - 0.01 || b[1] >= c[1] + c[3] - 0.01 || c[1] >= b[1] + b[3] - 0.01;
                        assert!(apart, "{kind:?} {b:?} {c:?} {size:?} {} items", d.items.len());
                    }
                }
                let mut seen: Vec<usize> = l.plan.parts.iter().flat_map(|p| p.items.clone()).collect();
                seen.sort();
                assert_eq!(seen, (0..d.items.len()).collect::<Vec<_>>(), "each text once");
            }
        }
    }
}
#[test]
fn there_and_back_in_every_place() {
    let text = "Plan & <think>\n    Ask \"why\"\n        Deeper\nDo it\nEnd";
    for kind in Kind::ALL {
        let d = diagram(kind, text);
        for place in [Place::Slide { p: "p", a: "a" }, Place::Sheet, Place::Text] {
            for literal in [false, true] {
                let l = d.lay_out(SIZE, 28., &mut measure);
                let (xml, after) = l.xml(place, (10., 20.), 7, "It", &Theme::default(), literal);
                assert_eq!(xml.contains("schemeClr"), !literal);
                let t = parsed(&xml);
                let mut group = None;
                let mut ids = vec![];
                t.root.walk(&mut |e| {
                    if e.is("grpSp") || e.is("wgp") {
                        group = Some(e);
                    }
                    if e.is("cNvPr") {
                        ids.push(e.attr("id").unwrap().parse::<u32>().unwrap());
                    }
                });
                assert_eq!(read(group.unwrap()).as_ref(), Some(&d), "{xml}");
                ids.sort();
                assert_eq!(ids, (7..after).collect::<Vec<_>>());
                // The lines end in shapes of the group.
                t.root.walk(&mut |e| if e.is("stCxn") || e.is("endCxn") {
                    assert!(ids.contains(&e.attr("id").unwrap().parse().unwrap()));
                });
            }
        }
    }
}
#[test]
fn what_was_changed_by_hand() {
    let d = diagram(Kind::Process, "One\n    Under\nTwo\nThree");
    let xml = d.lay_out(SIZE, 28., &mut measure).xml(Place::Sheet, (0., 0.), 1, "It", &Theme::default(), false).0;
    let group = |s: &str| read(parsed(s).root.elems().next().unwrap());
    let other = group(&xml.replace(">Two<", ">Another text<")).unwrap();
    assert_eq!(other.items[2].text, "Another text");
    let emptied = group(&xml.replace(">One<", "><")).unwrap();
    assert_eq!(to_lines(&emptied.items), "Under\nTwo\nThree");
    // A shape of somebody else would be lost.
    assert_eq!(group(&xml.replace("Diagram process 3 0", "My box")), None);
    assert_eq!(group(&xml.replace("Diagram process 3 0", "Diagram process 3 ")), None);
    assert_eq!(group(&xml.replace("Diagram process", "Rectangle")), None);
}
#[test]
fn how_they_are_laid_out() {
    let plan = |kind, s: &str| {
        let d = diagram(kind, s);
        let l = d.lay_out(SIZE, 28., &mut measure);
        (l.plan.parts.iter().map(|p| p.bbox).collect::<Vec<_>>(), l.plan.links.iter().map(|l| (l.from, l.to)).collect::<Vec<_>>())
    };
    // A row of steps, from side to side.
    let (b, l) = plan(Kind::Process, "One\nTwo\nThree\nFour");
    assert!(b.windows(2).all(|w| w[0][1] == w[1][1] && w[0][0] < w[1][0]), "{b:?}");
    assert_eq!(l, [((0, 3), (1, 1)), ((1, 3), (2, 1)), ((2, 3), (3, 1))]);
    // The one at the top is over the middle of the others.
    let (b, l) = plan(Kind::Hierarchy, "Boss\n    One\n        A\n    Two\n        B\n    Three\n        C");
    let middle = |k: usize| b[k][0] + b[k][2] / 2.;
    assert!((middle(0) - middle(3)).abs() < 0.1 && (middle(0) - SIZE.0 / 2.).abs() < 0.1, "{b:?}");
    assert_eq!(l.iter().map(|l| l.0 .0).collect::<Vec<_>>(), [0, 1, 0, 3, 0, 5]);
    // The first one of a cycle is at the top, and the last goes back to it.
    let (b, l) = plan(Kind::Cycle, "One\nTwo\nThree\nFour\nFive");
    assert!(b[0][1] < 0.1 && b[1][0] > b[0][0] && b[4][0] < b[0][0]);
    assert_eq!((l.len(), l[4].1 .0), (5, 0));
    let (b, _) = plan(Kind::Pyramid, "One\nTwo\nThree");
    assert!(b[0][2] < b[1][2] && b[1][2] < b[2][2]);
    // The arrow, then each mark with its text: above, below and above.
    let (b, l) = plan(Kind::Timeline, "One\nTwo\nThree");
    assert!(b[2][1] < b[0][1] && b[4][1] > b[0][1] && b[6][1] < b[0][1] && b[1][0] < b[3][0] && b[3][0] < b[5][0], "{b:?}");
    assert!(l.contains(&((4, 0), (3, 2))), "{l:?}");
    let (b, _) = plan(Kind::Matrix, "One\nTwo\nThree\nFour");
    assert!(b[0][1] == b[1][1] && b[2][1] == b[3][1] && b[0][0] == b[2][0] && b[0][1] < b[2][1]);
    // Two circles share a part, and no text is in it.
    let (b, _) = plan(Kind::Venn, "One\nTwo");
    assert!(b[1][0] < b[0][0] + b[0][2] && b[2][0] + b[2][2] <= b[1][0] && b[3][0] >= b[0][0] + b[0][2], "{b:?}");
    let (b, _) = plan(Kind::Funnel, "One\nTwo\nThree");
    assert!(b[0][2] > b[2][2] && b[2][2] > b[4][2]);
}
#[test]
fn the_same_letters_everywhere() {
    let long = "This one says a good deal more than the others do, and so it needs smaller letters to be read whole";
    for kind in Kind::ALL {
        let of = |s: &str| diagram(kind, s).lay_out(SIZE, 28., &mut measure).letter();
        assert!(of(&format!("One\nTwo\n{long}\nFour")) <= of("One\nTwo\nThree\nFour"), "{kind:?}");
        let d = diagram(kind, &format!("One\nTwo\n{long}"));
        let xml = d.lay_out(SIZE, 28., &mut measure).xml(Place::Sheet, (0., 0.), 1, "It", &Theme::default(), false).0;
        let mut sizes: Vec<&str> = xml.split(" sz=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        sizes.dedup();
        assert_eq!(sizes.len(), 1, "{sizes:?}");
    }
}
#[test]
fn letters_are_read_on_any_colour() {
    let mut t = Theme::default();
    let color = |t: &Theme| diagram(Kind::Process, "One").lay_out(SIZE, 28., &mut measure).xml(Place::Sheet, (0., 0.), 1, "It", t, false).0;
    assert!(color(&t).contains("<a:rPr") && color(&t).contains("\"lt1\""));
    t.colors[ACCENT] = 0xFFF2A0;
    assert!(color(&t).contains("\"dk1\"") && !color(&t).contains("\"lt1\""));
}
#[test]
fn too_much() {
    assert!(diagram(Kind::List, "").check().is_err());
    assert!(diagram(Kind::List, &"x\n".repeat(MAX_ITEMS + 1)).check().is_err());
    assert!(diagram(Kind::List, &"x".repeat(MAX_TEXT + 1)).check().is_err());
    let d = diagram(Kind::List, &vec!["x".repeat(MAX_TEXT); 5].join("\n"));
    assert_eq!(d.said().chars().count(), MAX_SAID);
    let clock = testdir::CpuTimer::start();
    let most = diagram(Kind::Hierarchy, &"a few words in each one of them\n".repeat(MAX_ITEMS));
    for kind in Kind::ALL {
        Diagram { kind, ..most.clone() }.lay_out(SIZE, 40., &mut measure);
    }
    assert!(clock.elapsed().as_millis() < 500, "{:?}", clock.elapsed());
}
/// They are said alone, in a dialog.
#[test]
fn why_not_is_a_sentence() {
    let item = |n: usize| Item { text: "a".repeat(n), ..Default::default() };
    for items in [vec![], vec![item(1); MAX_ITEMS + 1], vec![item(MAX_TEXT + 1)]] {
        let why = Diagram { items, ..Default::default() }.check().unwrap_err();
        assert!(why.starts_with(char::is_uppercase), "{why}");
    }
}
