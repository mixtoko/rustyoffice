//! Where the text of each preset goes, for comparing with another program. Each line that comes in is
//! `name|width|height|adj1=5,adj2=6`; the same goes out, with the left, top, right and bottom.
use std::io::BufRead;

fn main() {
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        let v: Vec<&str> = l.split('|').collect();
        let [name, w, h, values] = v[..] else { continue };
        let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) else { continue };
        let adjust = |k: &str| values.split(',').filter_map(|a| a.split_once('=')).find(|a| a.0 == k).and_then(|a| a.1.parse::<f32>().ok());
        let [a, b, c, d] = render::presets::text_box(name, &adjust, w, h);
        println!("{l}|{a} {b} {c} {d}");
    }
}
