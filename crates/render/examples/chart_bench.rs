//! Time to draw the usual charts: cargo run --release -p render --example chart_bench
use render::{charts, Fonts};
use std::fmt::Write;
use std::time::Instant;

fn part(kind: &str, series: usize, points: usize) -> String {
    let mut s = String::new();
    for i in 0..series {
        let _ = write!(s, "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/><c:tx><c:v>Series {i}</c:v></c:tx>");
        let nums = |tag: &str, f: &dyn Fn(usize) -> f64| {
            let p: String = (0..points).map(|k| format!("<c:pt idx=\"{k}\"><c:v>{}</c:v></c:pt>", f(k))).collect();
            format!("<c:{tag}><c:numLit><c:ptCount val=\"{points}\"/>{p}</c:numLit></c:{tag}>")
        };
        let value = |k: usize| ((k * 7 + i * 13) % 50) as f64 + 1.;
        if kind == "scatterChart" {
            s += &(nums("xVal", &|k| k as f64) + &nums("yVal", &value));
        } else {
            let p: String = (0..points).map(|k| format!("<c:pt idx=\"{k}\"><c:v>Name {k}</c:v></c:pt>")).collect();
            let _ = write!(s, "<c:cat><c:strLit><c:ptCount val=\"{points}\"/>{p}</c:strLit></c:cat>");
            s += &nums("val", &value);
        }
        s += "</c:ser>";
    }
    let axes = if kind == "scatterChart" { "<c:valAx/><c:valAx/>" } else if kind == "pieChart" { "" } else { "<c:catAx/><c:valAx/>" };
    let marker = if kind == "lineChart" { "<c:marker val=\"0\"/>" } else { "" };
    format!("<c:chartSpace><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Title</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:{kind}>{s}{marker}</c:{kind}>{axes}</c:plotArea><c:legend/></c:chart></c:chartSpace>")
}

fn main() {
    let mut f = Fonts::default();
    for (kind, series, points) in [("barChart", 3, 12), ("lineChart", 3, 12), ("areaChart", 3, 12), ("pieChart", 1, 8), ("scatterChart", 2, 50), ("barChart", 4, 2000), ("lineChart", 4, 5000)] {
        let x = part(kind, series, points);
        let n = ooxml::xml::Node::read(x.as_bytes()).unwrap();
        let g = ooxml::chart::read(&n, &Default::default());
        charts::draw_new(&g, 0., 0., 480., 290., &mut f);
        let mut best = f64::MAX;
        // Short and many: the best of them is not disturbed by the rest of the machine.
        let (rounds, times) = if points > 1000 { (4, 400) } else { (40, 2000) };
        for _ in 0..times {
            let t = Instant::now();
            for _ in 0..rounds {
                std::hint::black_box(charts::draw_new(&g, 0., 0., 480., 290., &mut f));
            }
            best = best.min(t.elapsed().as_secs_f64() * 1e6 / rounds as f64);
        }
        let kept = {
            let t = Instant::now();
            for _ in 0..rounds {
                std::hint::black_box(charts::draw(&g, 0., 0., 480., 290., &mut f));
            }
            t.elapsed().as_secs_f64() * 1e6 / rounds as f64
        };
        println!("{kind:14} {series}x{points:<5} {best:9.2} us, kept {kept:9.2} us");
    }
}
