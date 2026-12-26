use super::*;

fn read(x: &str) -> Node {
    Node::read(x.as_bytes()).unwrap()
}
fn made(x: &str) -> String {
    let n = read(&format!("<p>{x}</p>"));
    let mut t = Types::default();
    t.learn(&n);
    let s = n.children.iter().rfind(|c| !c.is("shapetype")).unwrap();
    let o = properties(s, &mut t, (80., 40.));
    // Always XML that can be read.
    read(&format!("<spPr>{o}</spPr>"));
    o
}
fn traced(path: &str) -> String {
    let o = made(&format!("<v:shape coordsize=\"100,100\" path=\"{path}\"/>"));
    let n = read(&format!("<spPr>{o}</spPr>"));
    let mut v = String::new();
    for p in n.path(&["custGeom", "pathLst"]).map_or(&[][..], |p| &p.children) {
        v += if p.attr("fill") == Some("none") { "(" } else { "[" };
        for c in &p.children {
            v += &c.name[..1].to_uppercase();
            let at: Vec<String> = c.children.iter().map(|p| format!("{} {}", p.num::<f64>("x").unwrap() / FINE, p.num::<f64>("y").unwrap() / FINE)).collect();
            v += &at.join(",");
        }
        v += if p.attr("stroke") == Some("0") { ")" } else { "]" };
    }
    v
}

#[test]
fn outlines() {
    assert_eq!(traced("m0,0l100,50,0,100xe"), "[M0 0L100 50L0 100C]");
    // What is left out is zero, in all its ways.
    assert_eq!(traced("m,l,100r100,l100,xe"), "[M0 0L0 100L100 100L100 0C]");
    assert_eq!(traced("m10,10 l20,20 30,30 e"), "[M10 10L20 20L30 30]");
    assert_eq!(traced("m10,10r-5-5,5,5e"), "[M10 10L5 5L10 10]");
    // Stretches without fill or without line.
    assert_eq!(traced("m,l100,nsem,l,100nfe"), "[M0 0L100 0)(M0 0L0 100]");
    assert_eq!(traced("m0,0c0,10,10,20,20,20v0,10,10,20,20,20t1,1e"), "[M0 0C0 10,10 20,20 20C20 30,30 40,40 40M41 41]");
    // After closing, it goes on from where it began.
    assert_eq!(traced("m5,5l10,10xl20,20e"), "[M5 5L10 10CM5 5L20 20]");
    let quarter = traced("m0,50qy50,0e");
    assert!(quarter.starts_with("[M0 50C0 22.39,22.39 0,50 0"), "{quarter}");
    // All the way round, clockwise from the left; and half of it, the other way.
    let round = traced("wr0,0,100,100,0,50,0,50e");
    assert!(round.starts_with("[M0 50C") && round.matches('C').count() == 4 && round.ends_with(",0 50]"), "{round}");
    let half = traced("ar0,0,100,100,0,50,100,50e");
    assert!(half.matches('C').count() == 2 && half.contains(",50 100C") && half.ends_with(",100 50]"), "{half}");
    let circle = traced("al50,50,50,50,0,23592960e");
    assert!(circle.starts_with("[M100 50C") && circle.contains(",50 100C") && circle.ends_with(",100 50]"), "{circle}");
}
#[test]
fn types_with_formulas() {
    let kind = "<v:shapetype id=\"_x0000_t900\" coordsize=\"200,100\" adj=\"50,30\" path=\"m@0,l@2,@1e\" filled=\"f\"><v:stroke dashstyle=\"dash\"/><v:formulas><v:f eqn=\"val #0\"/><v:f eqn=\"sum height 0 #1\"/><v:f eqn=\"prod @0 3 2\"/><v:f eqn=\"product @0 3 2\"/></v:formulas></v:shapetype>";
    let o = made(&format!("{kind}<v:shape type=\"#_x0000_t900\" adj=\",20\" strokecolor=\"red\" strokeweight=\"2pt\"/>"));
    assert!(o.contains("<a:pt x=\"5000\" y=\"0\"/>") && o.contains("y=\"8000\"") && o.contains("w=\"20000\" h=\"10000\""), "{o}");
    assert!(o.contains("<a:noFill/><a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"FF0000\"/>") && o.contains("prst=\"dash\"") | o.contains("prstDash val=\"dash\""), "{o}");
}
#[test]
fn known_types() {
    for (x, want) in [("<v:shape type=\"#_x0000_t32\"/>", "prst=\"line\""), ("<v:shape type=\"#_x0000_t202\"/>", "prst=\"rect\""), ("<v:shape o:spt=\"13\"/>", "prst=\"rightArrow\""), ("<v:oval/>", "prst=\"ellipse\""), ("<v:roundrect arcsize=\"16384f\"/>", "fmla=\"val 25000\""), ("<v:shape type=\"#nothing\"/>", "prst=\"rect\"")] {
        assert!(made(x).contains(want), "{x}: {}", made(x));
    }
    assert!(made("<v:shape type=\"#_x0000_t32\"/>").contains("<a:noFill/>"));
}
#[test]
fn lines_fills_and_colors() {
    let o = made("<v:line from=\"100pt,0\" to=\"0,20pt\" strokecolor=\"blue\" strokeweight=\"1.5pt\"><v:stroke endarrow=\"block\" startarrow=\"oval\" startarrowwidth=\"wide\"/></v:line>");
    assert!(o.contains("<a:xfrm flipH=\"1\">") && o.contains("0000FF") && o.contains("<a:headEnd type=\"oval\" w=\"lg\" len=\"med\"/><a:tailEnd type=\"triangle\"") && o.contains("<a:noFill/>"), "{o}");
    assert_eq!(own_box(&read("<v:line from=\"100pt,1in\" to=\"40px,20pt\"/>"), false), Some([30., 20., 70., 52.]));
    assert_eq!(own_box(&read("<v:polyline points=\"0,0 10,20 30,-5\"/>"), true), Some([0., -5., 30., 25.]));
    assert_eq!(own_box(&read("<v:rect/>"), true), None);
    let o = made("<v:rect fillcolor=\"#f00\" stroked=\"f\" style=\"rotation:90;flip:x\"><v:fill type=\"gradient\" color2=\"fill darken(128)\" opacity=\".5\"/></v:rect>");
    assert!(o.contains("rot=\"5400000\" flipH=\"1\"") && o.contains("val=\"FF0000\"><a:alpha val=\"50000\"/>") && o.contains("800000") && o.ends_with("<a:ln><a:noFill/></a:ln>"), "{o}");
    for (v, want) in [("#4472c4 [3204]", Some(0x4472C4)), ("#0f8", Some(0x00FF88)), ("Red", Some(0xFF0000)), ("window", Some(0xFFFFFF)), ("#é2", None), ("", None), ("#12345", None)] {
        assert_eq!(color(v), want, "{v}");
    }
}
/// What is broken is no worse than what is not there, and nothing grows without end.
#[test]
fn broken_and_endless() {
    for p in ["", "l", "m", "xxxx", "c1,2,3", "wr,,,,,,,", "qb1", "m1e999,nanl@99999999999999999999,#9", "é,m1,1l2,2", "h", "ha", "n", "-", "@", "#-,"] {
        traced(p);
    }
    for x in ["<v:line/>", "<v:polyline points=\"1\"/>", "<v:polyline/>", "<v:curve from=\"x\" to=\"\"/>", "<v:arc startangle=\"nan\"/>", "<v:shape coordsize=\"0,-1\" path=\"m1,1l2,2e\"/>", "<v:rect strokeweight=\"-1\"/>"] {
        made(x);
    }
    let long = format!("m0,0l{}e", "1,1,".repeat(100_000));
    assert!(traced(&long).matches('L').count() <= MAX_POINTS);
    // A type with a long outline in many shapes: after a while, they are only their box.
    let n = read(&format!("<p><v:shapetype id=\"t\" path=\"{long}\"/><v:shape type=\"#t\"/></p>"));
    let mut t = Types::default();
    t.learn(&n);
    let all: usize = (0..2000).map(|_| properties(&n.children[1], &mut t, (9., 9.)).len()).sum();
    assert!(all < 100_000_000, "{all}");
}
