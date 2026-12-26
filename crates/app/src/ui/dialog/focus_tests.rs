//! Where the keyboard is when an order opens a dialog.
use super::*;
use crate::ui::tests::Bench;

/// A sheet with a table, a link, a chart and what else an order may need.
fn bench(chart: bool) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\nmar\t3\t3\n");
    b.paint();
    if chart {
        b.app.make(Action::Chart(0));
        b.paint();
    }
    b
}

/// In every dialog that an order of the menus opens, the keyboard is in one of its controls: neither lost
/// nor waiting for a click.
#[test]
fn every_dialog_opens_with_the_keyboard_in_it() {
    let mut seen = 0;
    let mut lost = vec![];
    for chart in [false, true] {
        for (name, _, a) in crate::ui::menus::named_orders(crate::ui::menus::Kind::Calc) {
            if !name.ends_with('…') {
                continue;
            }
            let mut b = bench(chart);
            b.app.make(a);
            b.paint();
            let Some(d) = &b.app.dialog else { continue };
            seen += 1;
            // With nothing but buttons, Enter and Esc are enough.
            if d.order.iter().any(|x| x.1 != Kind::Button) && !d.order.iter().any(|x| x.0 == d.focus) {
                lost.push(name);
            }
        }
    }
    assert!(seen > 60 && lost.is_empty(), "{seen} {lost:?}");
}
