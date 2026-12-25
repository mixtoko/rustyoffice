//! Changing a chart that exists. What the file says is compared with what is wanted and only what
//! differs is written, so whatever is not understood stays as it was.
use super::write as w;
use super::*;
use crate::tree::{insert, Child, Elem, Tree};
use crate::Error;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SPACE: &[&str] = &["date1904", "lang", "roundedCorners", "AlternateContent", "style", "clrMapOvr", "pivotSource", "protection", "chart", "spPr", "txPr", "externalData", "printSettings", "userShapes", "extLst"];
const CHART: &[&str] = &["title", "autoTitleDeleted", "pivotFmts", "view3D", "floor", "sideWall", "backWall", "plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"];
const VIEW: &[&str] = &["rotX", "hPercent", "rotY", "depthPercent", "rAngAx", "perspective", "extLst"];
const TITLE: &[&str] = &["tx", "layout", "overlay", "spPr", "txPr", "extLst"];
const LEGEND: &[&str] = &["legendPos", "legendEntry", "layout", "overlay", "spPr", "txPr", "extLst"];
const LABELS: &[&str] = &["idx", "dLbl", "delete", "layout", "tx", "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName", "showPercent", "showBubbleSize", "separator", "showLeaderLines", "leaderLines", "extLst"];
const AXIS: &[&str] = &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "crossBetween", "auto", "lblAlgn", "lblOffset", "tickLblSkip", "tickMarkSkip", "noMultiLvlLbl", "baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit", "dispUnits", "extLst"];
const SERIES: &[&str] = &["idx", "order", "tx", "spPr", "invertIfNegative", "pictureOptions", "marker", "explosion", "dPt", "dLbls", "trendline", "errBars", "cat", "xVal", "val", "yVal", "shape", "smooth", "bubbleSize", "bubble3D", "extLst"];
const POINT: &[&str] = &["idx", "invertIfNegative", "marker", "bubble3D", "explosion", "spPr", "pictureOptions", "extLst"];
const MARKER: &[&str] = &["symbol", "size", "spPr", "extLst"];
const LINE: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const SHAPE: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];

/// Makes fragments with the prefix and the namespaces of a part.
pub(super) struct Maker<'a> {
    a: &'a mut Tree,
    chart: String,
    /// The drawing namespace has its usual prefix at the root.
    dml: bool,
}
impl Maker<'_> {
    pub(super) fn make(&mut self, s: &str) -> Elem {
        let end = s.find(['>', '/', ' ']).unwrap_or(s.len());
        let own = |uri: &str, p: &str, s: &str| if s.contains(&format!("<{p}:")) { format!(" xmlns:{p}=\"{uri}\"") } else { String::new() };
        let spaces = own(w::NAMESPACE, "c", s) + &own(w::DML, "a", s);
        let mut e = self.a.from_text(&format!("{}{spaces}{}", &s[..end], &s[end..]));
        e.remove_attr("xmlns:c");
        if self.dml {
            e.remove_attr("xmlns:a");
        }
        if self.chart != "c" {
            let p = &self.chart;
            e.walk_mut(&mut |x| {
                if let Some(n) = x.name.strip_prefix("c:") {
                    x.name = if p.is_empty() { n.into() } else { format!("{p}:{n}").into() };
                }
            });
        }
        e
    }
    /// Puts `s` instead of the children with its name, or removes them.
    pub(super) fn put(&mut self, e: &mut Elem, name: &str, s: Option<&str>, order: &[&str]) {
        e.remove(name);
        if let Some(s) = s {
            let x = self.make(s);
            insert(e, x, order);
        }
    }
    /// `<c:name val="v"/>`, keeping the element if it is there.
    fn val(&mut self, e: &mut Elem, name: &str, v: Option<&str>, order: &[&str]) {
        match (e.child_mut(name), v) {
            (Some(x), Some(v)) => x.set_attr("val", v),
            (_, v) => self.put(e, name, v.map(|v| format!("<c:{name} val=\"{}\"/>", crate::tree::escape(v))).as_deref(), order),
        }
    }
}

/// The chart part with what `new` says. Nothing is touched if it already says that.
pub fn update(part: &[u8], new: &Chart, theme: &Theme) -> Result<Vec<u8>, Error> {
    let mut a = Tree::read(part)?;
    if a.root.child("chartData").is_some() {
        return super::modern::update(part, new, theme);
    }
    let old = read(&a.root.to_node(), theme);
    let mut settled = None;
    if new.groups.iter().any(|q| matches!(q.kind, Kind::Surface { .. })) {
        w::surfaces(settled.insert(new.clone()));
    }
    let new = settled.as_ref().unwrap_or(new);
    if old == *new {
        return Ok(part.to_vec());
    }
    let mut root = std::mem::replace(&mut a.root, Elem::new(0, ""));
    let chart = root.prefix().to_string();
    let dml = root.namespace(w::DML).as_deref() == Some("a");
    let mut m = Maker { a: &mut a, chart, dml };
    if root.child("chart").is_none() {
        return Err(Error::Corrupt("no es un gráfico".into()));
    }
    font::put(&mut m, &mut root, &new.font, theme, SPACE);
    relook(&mut m, &mut root, &old.area, &new.area, SPACE);
    let c = root.child_mut("chart").ok_or_else(|| Error::Corrupt("no es un gráfico".into()))?;
    if (&old.title, &old.title_ref, old.no_title) != (&new.title, &new.title_ref, new.no_title) {
        retitle(&mut m, c, new.title.as_deref(), new.title_ref.as_deref(), CHART);
        m.val(c, "autoTitleDeleted", Some(if new.title.is_none() && new.no_title { "1" } else { "0" }), CHART);
    }
    if old.legend != new.legend {
        match (c.child_mut("legend"), new.legend) {
            // It keeps its looks; where it was put by hand no longer holds.
            (Some(l), Some(p)) => {
                l.remove("layout");
                m.val(l, "legendPos", Some(w::legend_pos(p)), LEGEND);
            }
            (_, p) => m.put(c, "legend", p.map(|p| w::legend(p, &new.legend_font)).as_deref(), CHART),
        }
    }
    for (k, f, order) in [("title", &new.title_font, TITLE), ("legend", &new.legend_font, LEGEND)] {
        if let Some(e) = c.child_mut(k) {
            font::put(&mut m, e, f, theme, order);
        }
    }
    if old.blanks != new.blanks {
        m.val(c, "dispBlanksAs", Some(w::blanks(new.blanks)), CHART);
    }
    if old.hidden_cells != new.hidden_cells {
        m.val(c, "plotVisOnly", Some(if new.hidden_cells { "0" } else { "1" }), CHART);
    }
    if c.child("plotArea").is_none() {
        let e = m.make("<c:plotArea/>");
        insert(c, e, CHART);
    }
    let (was, now) = (w::view(&old), w::view(new));
    if was != now {
        // What is said of the other angles, and of the depth, stays.
        match (c.child_mut("view3D"), &now) {
            (Some(v), Some(s)) if was.is_some() => {
                let new = m.make(s);
                let before = m.make(was.as_deref().unwrap_or_default());
                for k in ["rotX", "hPercent", "rotY", "depthPercent", "rAngAx", "perspective"] {
                    let (a, b) = (before.child(k).and_then(|x| x.attr("val")), new.child(k).and_then(|x| x.attr("val")));
                    if a != b {
                        m.val(v, k, b.as_deref(), VIEW);
                    }
                }
            }
            _ => m.put(c, "view3D", now.as_deref(), CHART),
        }
    }
    if let Some(area) = c.child_mut("plotArea") {
        plot(&mut m, area, &old, new, theme);
        relook(&mut m, area, &old.wall, &new.wall, &["extLst"]);
        retable(&mut m, area, &old.table, &new.table, theme);
    }
    if let Some(l) = c.child_mut("legend") {
        relist(&mut m, l, &old, new);
    }
    a.root = root;
    Ok(a.write())
}

/// The data under the chart. It goes after the axes.
fn retable(m: &mut Maker, area: &mut Elem, old: &Option<DataTable>, new: &Option<DataTable>, theme: &Theme) {
    const TABLE: &[&str] = &["showHorzBorder", "showVertBorder", "showOutline", "showKeys", "spPr", "txPr", "extLst"];
    if old == new {
        return;
    }
    let (Some(t), Some(e)) = (new, area.child_mut("dTable")) else {
        area.remove("dTable");
        if let Some(t) = new {
            let e = m.make(&extras::table_part(t));
            let at = area.children.iter().position(|h| matches!(h, Child::E(x) if x.is("spPr") || x.is("extLst"))).unwrap_or(area.children.len());
            area.children.insert(at, Child::E(e));
        }
        return;
    };
    for (k, v) in [("showHorzBorder", t.horizontal), ("showVertBorder", t.vertical), ("showOutline", t.outline), ("showKeys", t.keys)] {
        m.val(e, k, Some(if v { "1" } else { "0" }), TABLE);
    }
    font::put(m, e, &t.font, theme, TABLE);
}
/// The background and the border of an area.
fn relook(m: &mut Maker, e: &mut Elem, old: &Look, new: &Look, order: &[&str]) {
    if old == new {
        return;
    }
    if e.child("spPr").is_none() {
        let sp = m.make("<c:spPr/>");
        // In the plot area it goes after everything but its extensions.
        match e.children.iter().position(|h| matches!(h, Child::E(x) if x.is("extLst"))).filter(|_| order.len() == 1) {
            Some(i) => e.children.insert(i, Child::E(sp)),
            None if order.len() == 1 => e.children.push(Child::E(sp)),
            None => insert(e, sp, order),
        }
    }
    let sp = have(m, e, "c:spPr", order);
    match new.fill {
        f if f == old.fill => {}
        AxisLine::Automatic => FILLS.iter().for_each(|f| {
            sp.remove(f);
        }),
        AxisLine::None => paint(m, sp, None, SHAPE),
        AxisLine::Color(c) => paint(m, sp, Some(c), SHAPE),
    }
    reline(m, sp, old.line, new.line);
}
/// The colour of the line of a shape. Its width, its dashes and its ends stay.
fn reline(m: &mut Maker, sp: &mut Elem, old: AxisLine, new: AxisLine) {
    if old == new {
        return;
    }
    if new == AxisLine::Automatic {
        if let Some(ln) = sp.child_mut("ln") {
            FILLS.iter().for_each(|f| {
                ln.remove(f);
            });
        }
        return;
    }
    let fresh = sp.child("ln").is_none();
    let ln = have(m, sp, "a:ln", SHAPE);
    if fresh {
        ln.set_attr("w", "9525");
    }
    paint(m, ln, if let AxisLine::Color(c) = new { Some(c) } else { None }, LINE);
}
/// Which series the legend leaves out. They are named by their position, which may be another one.
fn relist(m: &mut Maker, l: &mut Elem, old: &Chart, new: &Chart) {
    let all = |g: &Chart| g.series().map(|s| (s.origin, s.unlisted)).collect::<Vec<_>>();
    let (was, now) = (all(old), all(new));
    if old.lists_points() != new.lists_points() {
        // Its entries were of another thing.
        l.remove("legendEntry");
    } else if was == now || new.lists_points() {
        return;
    }
    let number = |e: &Elem| e.child("idx").and_then(|i| i.attr("val")).and_then(|v| v.trim().parse::<usize>().ok());
    let gone = |e: &Elem| e.child("delete").is_some_and(|d| d.attr("val").is_none_or(|v| v == "1" || v == "true"));
    let had: Vec<(usize, Elem)> = l.elems().filter(|e| e.is("legendEntry")).filter_map(|e| Some((number(e)?, e.clone()))).collect();
    l.remove("legendEntry");
    if new.lists_points() {
        return;
    }
    let trends = |g: &Chart| g.series().map(|s| s.trends.len()).sum::<usize>();
    // The trend lines go after the series.
    let after = had.iter().filter(|x| x.0 >= was.len() && trends(old) == trends(new)).map(|x| (x.0 - was.len() + now.len(), x.1.clone()));
    let own = now.iter().enumerate().filter_map(|(i, (origin, unlisted))| {
        // The letters of the ones that are seen stay.
        let e = origin.and_then(|k| had.iter().find(|x| x.0 == k)).map(|x| x.1.clone()).filter(|e| gone(e) == *unlisted);
        e.or_else(|| unlisted.then(|| m.make(&w::unlisted(i)))).map(|e| (i, e))
    });
    for (i, mut e) in own.collect::<Vec<_>>().into_iter().chain(after) {
        if let Some(x) = e.child_mut("idx") {
            x.set_attr("val", &i.to_string());
        }
        insert(l, e, LEGEND);
    }
}

/// Points the chart to its embedded workbook, by the id of the relationship.
pub(super) fn link(part: &[u8], id: &str) -> Result<Vec<u8>, Error> {
    let mut a = Tree::read(part)?;
    let chart = a.root.prefix().to_string();
    let rel = a.root.namespace(REL);
    let mut root = std::mem::replace(&mut a.root, Elem::new(0, ""));
    if let Some(d) = root.child_mut("chartData") {
        // Those of Office 2016 have it with their data.
        let p = rel.clone().unwrap_or("r".into());
        let e = match d.child_mut("externalData") {
            Some(e) => e,
            None => {
                let own = if chart.is_empty() { String::new() } else { format!("{chart}:") };
                let mut e = a.new(&format!("{own}externalData"));
                if rel.is_none() {
                    e.set_attr("xmlns:r", REL);
                }
                e.set_attr(&format!("{own}autoUpdate"), "0");
                d.children.insert(0, crate::tree::Child::E(e));
                d.child_mut("externalData").expect("just put")
            }
        };
        e.set_attr(&format!("{p}:id"), id);
    } else if let Some(e) = root.child_mut("externalData") {
        e.set_attr("r:id", id);
    } else {
        let p = rel.clone().unwrap_or("r".into());
        let mut m = Maker { a: &mut a, chart, dml: true };
        let own = if rel.is_none() { format!(" xmlns:r=\"{REL}\"") } else { String::new() };
        let e = m.make(&format!("<c:externalData {p}:id=\"{}\"{own}><c:autoUpdate val=\"0\"/></c:externalData>", crate::tree::escape(id)));
        insert(&mut root, e, SPACE);
    }
    a.root = root;
    Ok(a.write())
}

/// Changes the text of a title, with the letters of its first run.
fn retitle(m: &mut Maker, parent: &mut Elem, s: Option<&str>, cell: Option<&str>, order: &[&str]) {
    let Some(s) = s else {
        parent.remove("title");
        return;
    };
    let Some(t) = parent.child_mut("title") else {
        return m.put(parent, "title", Some(&w::title(s, cell, &Font::default())), order);
    };
    let mut tx = m.make(&w::title_text(s, cell, &Font::default()));
    if let (Some(o), Some(n)) = (t.child("tx").and_then(|x| x.child("rich")), tx.child_mut("rich")) {
        let first = o.elems().find(|e| e.is("p"));
        let look = first.and_then(|p| p.child("r")).and_then(|r| r.child("rPr"));
        let par = first.and_then(|p| p.child("pPr"));
        for k in ["bodyPr", "lstStyle"] {
            if let (Some(x), Some(y)) = (o.child(k), n.child_mut(k)) {
                *y = m.a.copy(x);
            }
        }
        for p in n.elems_mut().filter(|e| e.is("p")) {
            if let (Some(l), Some(r)) = (look, p.child_mut("r").and_then(|r| r.child_mut("rPr"))) {
                *r = m.a.copy(l);
            }
            if let Some(x) = par {
                p.children.insert(0, Child::E(m.a.copy(x)));
            }
        }
    }
    t.remove("tx");
    t.children.insert(0, Child::E(tx));
}

fn is_axis(e: &Elem) -> bool {
    matches!(e.local(), "catAx" | "dateAx" | "valAx" | "serAx")
}
/// Whether the reader knows that element of the plot area.
fn known(e: &Elem) -> bool {
    matches!(
        e.local(),
        "barChart" | "bar3DChart" | "lineChart" | "line3DChart" | "areaChart" | "area3DChart" | "pieChart" | "pie3DChart" | "ofPieChart" | "doughnutChart" | "scatterChart" | "bubbleChart" | "radarChart" | "stockChart" | "surfaceChart" | "surface3DChart"
    )
}
fn ids(e: &Elem) -> Vec<String> {
    e.elems().filter(|x| x.is("axId")).filter_map(|x| x.attr("val")).collect()
}

/// The children that are so, which it no longer has.
fn take_out(e: &mut Elem, f: impl Fn(&Elem) -> bool) -> Vec<Elem> {
    let mut v = vec![];
    e.children = std::mem::take(&mut e.children).into_iter().filter_map(|h| match h {
        Child::E(x) if f(&x) => {
            v.push(x);
            None
        }
        h => Some(h),
    }).collect();
    v
}

fn plot(m: &mut Maker, area: &mut Elem, old: &Chart, new: &Chart, theme: &Theme) {
    // They go to their new place: one with many points is not twice in memory.
    let at = area.children.iter().position(|h| matches!(h, Child::E(e) if known(e))).unwrap_or_else(|| area.children.iter().rposition(|h| matches!(h, Child::E(e) if e.is("layout"))).map_or(0, |i| i + 1));
    let mut groups = take_out(area, known);
    let mut sers: Vec<Elem> = groups.iter_mut().flat_map(|g| take_out(g, |e| e.is("ser"))).collect();
    let codes: Vec<Option<String>> = sers.iter().map(|e| Some(cache(e)?.child("formatCode")?.text())).collect();
    let mut uses = vec![0usize; sers.len()];
    new.series().filter_map(|s| s.origin).for_each(|k| if let Some(n) = uses.get_mut(k) { *n += 1 });
    // How each series was, with the group it was in.
    let olds: Vec<(&Group, &Series)> = old.groups.iter().take(groups.len()).flat_map(|q| q.series.iter().map(move |s| (q, s))).filter(|x| x.1.origin.is_some_and(|k| k < sers.len())).collect();
    let (before, after) = (w::frame(old), w::frame(new));
    // The axis of the series comes and goes on its own with the columns and the lines.
    let sheet = |g: &Chart| g.groups.iter().any(|q| matches!(q.kind, Kind::Surface { .. }));
    let keep = before.any == after.any && before.xy == after.xy && sheet(old) == sheet(new);
    // The numbers of the axes that stay.
    let pair = |second: bool| old.groups.iter().zip(&groups).find(|(q, _)| !q.kind.is_round() && q.secondary == second).map(|(_, e)| ids(e)).filter(|v| v.len() >= 2 && keep);
    let pairs = [pair(false), pair(true)];
    let mut fresh: Vec<Elem> = vec![];
    let mut taken = vec![false; groups.len()];
    let mut count = 0;
    for q in &new.groups {
        // The element of the file that was this group.
        let same = |i: usize| old.groups.get(i).is_some_and(|o| o.kind == q.kind && (o.split.is_some(), o.is_cake()) == (q.split.is_some(), q.is_cake()) && (!matches!(q.kind, Kind::Surface { .. }) || w::tag(o) == w::tag(q)) && o.secondary == q.secondary && o.series.is_empty() == q.series.is_empty());
        let mine = q.series.first().and_then(|s| s.origin).and_then(|k| old.groups.iter().position(|o| o.series.iter().any(|s| s.origin == Some(k))));
        let mine = mine.filter(|i| same(*i) && !taken[*i] && (q.kind != Kind::Stock || groups[*i].local() == w::tag(q)));
        let mut e = match mine {
            Some(i) => {
                taken[i] = true;
                let mut e = std::mem::replace(&mut groups[i], Elem::new(0, ""));
                regroup(m, &mut e, &old.groups[i], q);
                resolid(m, &mut e, &old.groups[i], q);
                e
            }
            None => {
                let v = pairs[q.secondary as usize].as_ref().map(|v| (v[0].clone(), v[1].clone()));
                let t = w::tag(q);
                m.make(&format!("<c:{t}>{}{}</c:{t}>", w::head(q), w::tail(q, v)))
            }
        };
        // The series go after what introduces them.
        let mut at = e.children.iter().rposition(|h| matches!(h, Child::E(x) if matches!(x.local(), "barDir" | "grouping" | "varyColors" | "scatterStyle" | "radarStyle" | "ofPieType" | "wireframe"))).map_or(0, |i| i + 1);
        let code = olds.iter().filter(|o| o.0.secondary == q.secondary).find_map(|o| codes[o.1.origin?].clone());
        for s in &q.series {
            let from = s.origin.and_then(|k| olds.iter().find(|o| o.1.origin == Some(k)).map(|o| (k, o)));
            let x = match from {
                Some((k, (oq, os))) => {
                    uses[k] -= 1;
                    let mut x = if uses[k] == 0 { std::mem::replace(&mut sers[k], Elem::new(0, "")) } else { sers[k].clone() };
                    reseries(m, &mut x, (oq, os), (q, s), theme);
                    for t in ["idx", "order"] {
                        // Repeated numbers would be the same series for Office.
                        if new.series().count() != sers.len() {
                            m.val(&mut x, t, Some(&count.to_string()), SERIES);
                        }
                    }
                    x
                }
                None => {
                    let mut s = s.clone();
                    if s.color.is_none() && !q.kind.is_round() {
                        s.color = Some(new.palette(count));
                    }
                    let mut x = m.make(&w::series(&s, count, q));
                    // Its numbers are written as those of the others, that the axis follows.
                    if let Some(code) = &code {
                        m.put(&mut x, if q.kind.is_xy() { "yVal" } else { "val" }, Some(&w::values(&s, q.kind, Some(code))), SERIES);
                    }
                    x
                }
            };
            e.children.insert(at, Child::E(x));
            at += 1;
            count += 1;
        }
        fresh.push(e);
    }
    let at = at.min(area.children.len());
    area.children.splice(at..at, fresh.into_iter().map(Child::E));
    axes(m, area, (old, before), (new, after), keep, &pairs, theme);
}

fn axes(m: &mut Maker, area: &mut Elem, (old, before): (&Chart, w::Frame), (new, after): (&Chart, w::Frame), keep: bool, pairs: &[Option<Vec<String>>; 2], theme: &Theme) {
    let place = |area: &mut Elem, v: Vec<Elem>| {
        let i = area.children.iter().rposition(|h| matches!(h, Child::E(e) if known(e) || is_axis(e))).map_or(0, |i| i + 1);
        area.children.splice(i..i, v.into_iter().map(Child::E));
    };
    let split = |m: &mut Maker, s: String| -> Vec<Elem> {
        if s.is_empty() {
            return vec![];
        }
        m.make(&format!("<c:x>{s}</c:x>")).children.into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }).collect()
    };
    let Some(main) = pairs[0].as_ref().filter(|_| keep) else {
        // Without numbers that join them, or with others: all of them are made again.
        if !keep || before != after || (&old.x, &old.y, &old.y2) != (&new.x, &new.y, &new.y2) {
            for (q, e) in new.groups.iter().zip(area.elems_mut().filter(|e| known(e)).collect::<Vec<_>>()) {
                if !q.kind.is_round() {
                    e.remove("axId");
                    let (x, y) = w::IDS[q.secondary as usize];
                    for i in [x, y].into_iter().chain(w::third(q)) {
                        let i = m.make(&format!("<c:axId val=\"{i}\"/>"));
                        insert(e, i, GROUP);
                    }
                }
            }
            area.children.retain(|h| !matches!(h, Child::E(e) if is_axis(e)));
            let v = split(m, w::axes(new));
            place(area, v);
        }
        return;
    };
    let used: Vec<String> = area.elems().filter(|e| known(e)).flat_map(ids).collect();
    // The second pair comes or goes.
    if !after.secondary {
        area.children.retain(|h| !matches!(h, Child::E(e) if is_axis(e) && e.child("axId").and_then(|i| i.attr("val")).is_some_and(|i| !used.contains(&i))));
    } else if pairs[1].is_none() {
        let v = split(m, w::second_axes(new, after, (w::IDS[1].0.to_string(), w::IDS[1].1.to_string())));
        place(area, v);
    }
    if before.deep && !after.deep {
        area.children.retain(|h| !matches!(h, Child::E(e) if e.is("serAx")));
    }
    let second = pairs[1].as_ref().filter(|_| after.secondary);
    let mut todo = vec![];
    // Which of the two is that of the values, seen as the reader sees it.
    let sort = |v: &[String], area: &Elem| {
        let of = |id: &String| area.elems().find(|e| is_axis(e) && e.child("axId").and_then(|i| i.attr("val")).as_ref() == Some(id));
        let flat = |id: &String| of(id).and_then(|e| e.child("axPos")).and_then(|p| p.attr("val")).is_some_and(|p| p == "b" || p == "t");
        let first_is_x = if before.xy { flat(&v[0]) || !flat(&v[1]) } else { of(&v[0]).is_some_and(|e| !e.is("valAx")) };
        if first_is_x { (v[0].clone(), v[1].clone()) } else { (v[1].clone(), v[0].clone()) }
    };
    let (x, y) = sort(main, area);
    if !before.deep && after.deep {
        area.children.retain(|h| !matches!(h, Child::E(e) if e.is("serAx")));
        let v = split(m, w::series_axis(&x));
        place(area, v);
    }
    todo.push((x, &old.x, new.x.clone(), false, false));
    todo.push((y, &old.y, new.y.clone(), true, false));
    if let Some(v) = second {
        let (x, y) = sort(v, area);
        // The hidden categories follow the visible ones.
        let (was, now) = (w::hidden(old), w::hidden(new));
        if let Some(e) = axis_mut(area, &x).filter(|e| was != now && !e.is("valAx")) {
            if before.dated != after.dated {
                date_axis(m, e, after.dated);
            }
            if was.reversed != now.reversed {
                orient(m, e, now.reversed);
            }
            for (k, a, b) in [("max", was.max, now.max), ("min", was.min, now.min)] {
                if let Some(s) = (a != b).then(|| scaling(m, e)).flatten() {
                    m.val(s, k, b.map(|v| v.to_string()).as_deref(), SCALING);
                }
            }
            if was.time.how != now.time.how {
                m.val(e, "auto", Some(if now.time.how == How::Automatic { "1" } else { "0" }), AXIS);
            }
            if was.time.base != now.time.base && e.is("dateAx") {
                m.val(e, "baseTimeUnit", now.time.base.map(Span::name), AXIS);
            }
        }
        todo.push((y, &old.y2, new.y2.clone(), true, true));
    }
    for (id, o, n, values, second) in todo {
        let Some(e) = axis_mut(area, &id) else { continue };
        if !values && before.dated != after.dated {
            date_axis(m, e, after.dated);
        }
        reaxis(m, e, o, &n, theme);
        if before.horizontal != after.horizontal {
            m.val(e, "axPos", Some(w::side(after, values, second)), AXIS);
        }
        if before.edge != after.edge && e.is("valAx") {
            m.val(e, "crossBetween", Some(if after.edge { "midCat" } else { "between" }), AXIS);
        }
    }
}
fn axis_mut<'a>(area: &'a mut Elem, id: &str) -> Option<&'a mut Elem> {
    area.elems_mut().find(|e| is_axis(e) && e.child("axId").and_then(|i| i.attr("val")).as_deref() == Some(id))
}
const SCALING: &[&str] = &["logBase", "orientation", "max", "min"];
fn scaling<'a>(m: &mut Maker, e: &'a mut Elem) -> Option<&'a mut Elem> {
    if e.child("scaling").is_none() {
        m.put(e, "scaling", Some("<c:scaling/>"), AXIS);
    }
    e.child_mut("scaling")
}
fn orient(m: &mut Maker, e: &mut Elem, reversed: bool) {
    if let Some(s) = scaling(m, e) {
        m.val(s, "orientation", Some(if reversed { "maxMin" } else { "minMax" }), SCALING);
    }
}

/// How the dates of an axis are counted.
fn retime(m: &mut Maker, e: &mut Elem, old: &Axis, new: &Axis) {
    if old.time.how != new.time.how {
        m.val(e, "auto", Some(if new.time.how == How::Automatic { "1" } else { "0" }), AXIS);
    }
    if !e.is("dateAx") {
        return;
    }
    if old.time.base != new.time.base {
        m.val(e, "baseTimeUnit", new.time.base.map(Span::name), AXIS);
    }
    for (k, n, a, b) in [("majorTimeUnit", new.step, old.time.step, new.time.step), ("minorTimeUnit", new.minor_step, old.time.minor, new.time.minor)] {
        if a != b || n.is_none() || e.child(k).is_none() {
            m.val(e, k, n.map(|_| b.unwrap_or(Span::Days).name()), AXIS);
        }
    }
    if old.minor_step != new.minor_step {
        m.val(e, "minorUnit", new.minor_step.map(|v| v.to_string()).as_deref(), AXIS);
    }
}
/// The axis of some categories becomes one of dates, or the other way round.
fn date_axis(m: &mut Maker, e: &mut Elem, dated: bool) {
    let (was, now, gone): (_, _, &[&str]) = if dated {
        ("catAx", "dateAx", &["lblAlgn", "tickLblSkip", "tickMarkSkip", "noMultiLvlLbl"])
    } else {
        ("dateAx", "catAx", &["baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit"])
    };
    if !e.is(was) {
        return;
    }
    gone.iter().for_each(|k| {
        e.remove(k);
    });
    e.name = e.name.replace(was, now).into();
    if e.child("auto").is_none() {
        m.val(e, "auto", Some("1"), AXIS);
    }
}
fn reaxis(m: &mut Maker, e: &mut Elem, old: &Axis, new: &Axis, theme: &Theme) {
    if old == new {
        return;
    }
    if old.reversed != new.reversed {
        orient(m, e, new.reversed);
    }
    for (k, a, b) in [("logBase", old.log, new.log), ("max", old.max, new.max), ("min", old.min, new.min)] {
        if a != b {
            if let Some(s) = scaling(m, e) {
                m.val(s, k, b.map(|v| v.to_string()).as_deref(), SCALING);
            }
        }
    }
    if e.is("dateAx") || e.is("catAx") {
        retime(m, e, old, new);
    }
    if old.step != new.step && !e.is("catAx") {
        m.val(e, "majorUnit", new.step.map(|v| v.to_string()).as_deref(), AXIS);
    }
    // One that is not finer than the big one says nothing.
    let minor = new.minor_step.filter(|m| new.step.is_none_or(|s| *m < s));
    if (old.step, old.minor_step) != (new.step, new.minor_step) && e.is("valAx") {
        m.val(e, "minorUnit", minor.map(|v| v.to_string()).as_deref(), AXIS);
    }
    for (k, a, b) in [("majorTickMark", old.marks, new.marks), ("minorTickMark", old.minor_marks, new.minor_marks)] {
        if a != b {
            m.val(e, k, Some(w::mark(b)), AXIS);
        }
    }
    if old.units != new.units && e.is("valAx") {
        match (&old.units, &new.units, e.child_mut("dispUnits")) {
            // Its text keeps its letters and its place.
            (Some(a), Some(b), Some(d)) if (a.shown, &a.text) == (b.shown, &b.text) => {
                let mut x = m.make(&extras::units_part(b));
                d.children.retain(|h| !matches!(h, Child::E(x) if x.is("builtInUnit") || x.is("custUnit")));
                d.children.insert(0, x.children.remove(0));
            }
            _ => m.put(e, "dispUnits", new.units.as_ref().map(extras::units_part).as_deref(), AXIS),
        }
    }
    if old.line != new.line {
        let sp = have(m, e, "c:spPr", AXIS);
        reline(m, sp, old.line, new.line);
    }
    if old.hidden != new.hidden {
        m.val(e, "delete", Some(if new.hidden { "1" } else { "0" }), AXIS);
    }
    if old.grid != new.grid {
        m.put(e, "majorGridlines", new.grid.then(|| w::grid("majorGridlines", new.grid_color.unwrap_or(0xD9D9D9))).as_deref(), AXIS);
    } else if let Some(g) = e.child_mut("majorGridlines").filter(|_| old.grid_color != new.grid_color) {
        // Its width and its dashes stay.
        let sp = have(m, g, "c:spPr", &["spPr"]);
        let ln = have(m, sp, "a:ln", SHAPE);
        paint(m, ln, Some(new.grid_color.unwrap_or(0xD9D9D9)), LINE);
    }
    if old.minor_grid != new.minor_grid {
        m.put(e, "minorGridlines", new.minor_grid.then(|| w::grid("minorGridlines", 0xF2F2F2)).as_deref(), AXIS);
    }
    if old.title != new.title {
        retitle(m, e, new.title.as_deref(), None, AXIS);
    }
    if let Some(t) = e.child_mut("title") {
        font::put(m, t, &new.title_font, theme, TITLE);
    }
    font::put(m, e, &new.font, theme, AXIS);
    if old.turn != new.turn {
        font::turn(m, e, new.turn, AXIS);
    }
    if (&old.format, old.linked) != (&new.format, new.linked) {
        m.put(e, "numFmt", Some(&w::format(new)), AXIS);
    }
    if old.ticks != new.ticks {
        m.val(e, "tickLblPos", Some(w::ticks(new.ticks)), AXIS);
    }
    if (old.at_end, old.cross) != (new.at_end, new.cross) {
        e.remove("crosses");
        m.put(e, "crossesAt", None, AXIS);
        let x = m.make(&w::crossing(new));
        insert(e, x, AXIS);
    }
}

const GROUP: &[&str] = &["barDir", "grouping", "scatterStyle", "radarStyle", "ofPieType", "wireframe", "varyColors", "ser", "dLbls", "bubble3D", "bubbleScale", "showNegBubbles", "sizeRepresents", "dropLines", "hiLowLines", "gapWidth", "gapDepth", "upDownBars", "overlap", "shape", "splitType", "splitPos", "custSplit", "secondPieSize", "serLines", "marker", "smooth", "firstSliceAng", "holeSize", "bandFmts", "axId", "extLst"];

fn regroup(m: &mut Maker, e: &mut Elem, old: &Group, new: &Group) {
    if old.bands != new.bands {
        let all = m.make(&format!("<c:x>{}</c:x>", w::tail(new, None)));
        e.remove("bandFmts");
        if let Some(b) = all.child("bandFmts") {
            insert(e, b.clone(), GROUP);
        }
    }
    // Its series already say theirs, and those of a new one could be others.
    if old.grouping != new.grouping {
        let plain = if (e.is("barChart") || e.is("bar3DChart")) && !new.solid.as_ref().is_some_and(|s| s.deep) { "clustered" } else { "standard" };
        let v = match new.grouping {
            Grouping::No => plain,
            Grouping::Yes => "stacked",
            Grouping::Pct => "percentStacked",
        };
        m.val(e, "grouping", Some(v), GROUP);
        if e.is("barChart") {
            m.val(e, "overlap", Some(if new.grouping == Grouping::No { "0" } else { "100" }), GROUP);
        }
    } else if old.overlap != new.overlap && e.is("barChart") {
        m.val(e, "overlap", Some(&new.overlap.to_string()), GROUP);
    }
    if (&old.split, old.gap) != (&new.split, new.gap) && e.is("ofPieChart") {
        if let Some(s) = &new.split {
            m.val(e, "ofPieType", Some(if s.bar { "bar" } else { "pie" }), GROUP);
            let lines = old.split.as_ref().is_some_and(|o| o.lines == s.lines);
            for x in m.make(&format!("<c:x>{}</c:x>", s.part(new.gap))).children {
                let Child::E(x) = x else { continue };
                if !(lines && x.is("serLines")) {
                    e.remove(&x.local().to_string());
                    insert(e, x, GROUP);
                }
            }
            for (k, gone) in [("splitPos", !matches!(s.apart, Apart::Last(_) | Apart::Percent(_) | Apart::Value(_))), ("custSplit", !matches!(s.apart, Apart::Points(_))), ("serLines", !s.lines)] {
                if gone {
                    e.remove(k);
                }
            }
        }
    }
    if old.gap != new.gap && matches!(new.kind, Kind::Bars { .. }) {
        m.val(e, "gapWidth", Some(&new.gap.to_string()), GROUP);
    }
    if old.vary != new.vary {
        m.val(e, "varyColors", Some(if new.vary { "1" } else { "0" }), GROUP);
    }
    if old.angle != new.angle && !e.is("ofPieChart") && !e.is("pie3DChart") {
        m.val(e, "firstSliceAng", Some(&(new.angle.rem_euclid(360.) as u32).to_string()), GROUP);
    }
    if old.hole != new.hole && e.is("doughnutChart") {
        m.val(e, "holeSize", Some(&new.hole.clamp(10, 90).to_string()), GROUP);
    }
    if old.markers != new.markers {
        match new.kind {
            Kind::Lines if new.solid.is_none() => m.val(e, "marker", Some(if new.markers { "1" } else { "0" }), GROUP),
            Kind::Radar { filled: false } => m.val(e, "radarStyle", Some(if new.markers { "marker" } else { "standard" }), GROUP),
            _ => {}
        }
    }
    if old.candles != new.candles && e.is("stockChart") {
        let all = m.make(&format!("<c:x>{}</c:x>", w::tail(new, None)));
        e.remove("upDownBars");
        if let Some(b) = all.child("upDownBars") {
            insert(e, b.clone(), GROUP);
        }
    }
    if (old.drops, old.spans, old.candles) != (new.drops, new.spans, new.candles) && matches!(e.local(), "lineChart" | "areaChart") {
        let all = m.make(&format!("<c:x>{}</c:x>", w::between(new)));
        for k in ["dropLines", "hiLowLines", "upDownBars"] {
            match (e.child(k).is_some(), all.child(k)) {
                (true, None) => {
                    e.remove(k);
                }
                (false, Some(x)) => insert(e, x.clone(), GROUP),
                _ => {}
            }
        }
    }
    if (old.counterclockwise, old.inwards, old.step) != (new.counterclockwise, new.inwards, new.step) {
        let s = w::marks(new);
        let ext = s.strip_prefix("<c:extLst>").and_then(|s| s.strip_suffix("</c:extLst>"));
        re_extend(m, e, (ODF_URI, "chart", ("xmlns:ro", ODF_URI)), ext, GROUP);
    }
}

/// A group gets its volume, loses it or has another one: the rest of it stays.
fn resolid(m: &mut Maker, e: &mut Elem, old: &Group, new: &Group) {
    if old.solid == new.solid {
        return;
    }
    let bars = matches!(new.kind, Kind::Bars { .. });
    let made = m.make(&format!("<c:x>{}{}</c:x>", w::head(new), w::tail(new, None)));
    let said = |k: &str| made.child(k).and_then(|x| x.attr("val"));
    if old.solid.is_some() != new.solid.is_some() {
        e.name = e.name.replace(w::tag(old), w::tag(new)).into();
        // What the other ones do not have, or do not have in the same way.
        for k in ["overlap", "marker", "upDownBars", "hiLowLines", "serLines", "gapDepth", "shape"] {
            e.remove(k);
            if let Some(x) = made.child(k) {
                insert(e, x.clone(), GROUP);
            }
        }
    }
    if let (Some(a), Some(b)) = (&old.solid, &new.solid) {
        if a.gap_depth != b.gap_depth {
            m.val(e, "gapDepth", Some(&b.gap_depth.to_string()), GROUP);
        }
        if a.body != b.body && bars {
            m.val(e, "shape", Some(b.body.name()), GROUP);
        }
    }
    if let Some(v) = said("grouping") {
        m.val(e, "grouping", Some(&v), GROUP);
    }
    if old.solid.is_some() != new.solid.is_some() || w::third(old) != w::third(new) {
        let all: Vec<Elem> = e.elems().filter(|x| x.is("axId")).cloned().collect();
        e.remove("axId");
        let third = w::third(new).map(|i| m.make(&format!("<c:axId val=\"{i}\"/>")));
        for x in all.into_iter().take(2).chain(third) {
            insert(e, x, GROUP);
        }
    }
}

/// Fills a shape, or its line, with one colour.
fn paint(m: &mut Maker, e: &mut Elem, c: Option<Color>, order: &[&str]) {
    FILLS.iter().for_each(|f| {
        e.remove(f);
    });
    let f = m.make(&c.map_or("<a:noFill/>".into(), w::fill));
    insert(e, f, order);
}
/// The child with that name, making it if needed.
fn have<'a>(m: &mut Maker, e: &'a mut Elem, tag: &str, order: &[&str]) -> &'a mut Elem {
    let name = tag.rsplit(':').next().unwrap_or(tag);
    if e.child(name).is_none() {
        let x = m.make(&format!("<{tag}/>"));
        insert(e, x, order);
    }
    let i = e.children.iter().position(|h| matches!(h, Child::E(x) if x.is(name))).unwrap_or(0);
    match &mut e.children[i] {
        Child::E(x) => x,
        Child::T(_) => unreachable!("it was just inserted"),
    }
}
/// Looks an element had, to give them to the one that replaces it.
fn looks(e: Option<&Elem>) -> String {
    let mut o = String::new();
    for x in e.into_iter().flat_map(Elem::elems).filter(|x| x.is("spPr") || x.is("txPr")) {
        x.write(&mut o);
    }
    o
}

/// What is kept of the numbers of a series.
fn cache(e: &Elem) -> Option<&Elem> {
    let r = e.child("val").or_else(|| e.child("yVal"))?.elems().next()?;
    r.child("numCache").or_else(|| r.is("numLit").then_some(r))
}

fn reseries(m: &mut Maker, e: &mut Elem, (oq, old): (&Group, &Series), (q, new): (&Group, &Series), theme: &Theme) {
    let (ka, kb) = (oq.kind, q.kind);
    let solid = (oq.solid.is_some(), q.solid.is_some());
    let without = solid.1.then(|| w::with_volume(new));
    let new = without.as_ref().unwrap_or(new);
    if solid.0 != solid.1 && ka == kb {
        // A ribbon is filled and a line is not; Office takes for broken what is not of one with volume.
        let gone: &[&str] = if solid.1 { &["marker", "smooth", "trendline", "errBars", "pictureOptions"] } else { &["shape"] };
        gone.iter().for_each(|k| {
            e.remove(k);
        });
        if kb == Kind::Lines {
            e.remove("spPr");
            let made = m.make(&w::series(new, 0, q));
            for k in ["spPr", "marker"] {
                if let Some(x) = made.child(k) {
                    insert(e, x.clone(), SERIES);
                }
            }
        }
        for l in e.elems_mut().filter(|x| solid.1 && x.is("dLbls")) {
            l.remove("dLblPos");
            l.elems_mut().filter(|p| p.is("dLbl")).for_each(|p| {
                p.remove("dLblPos");
            });
        }
    }
    if old.body != new.body && matches!(kb, Kind::Bars { .. }) {
        m.val(e, "shape", new.body.filter(|_| solid.1).map(Body::name), SERIES);
    }
    let moved = std::mem::discriminant(&ka) != std::mem::discriminant(&kb) || ka != kb;
    // What does not exist in the new kind would make the file invalid.
    if moved {
        let mut gone: Vec<&str> = vec![];
        if !w::has_marks(kb) {
            gone.push("marker");
        }
        if !w::has_smooth(kb) {
            gone.push("smooth");
        }
        if !w::has_trends(kb) {
            gone.extend(["trendline", "errBars"]);
        }
        if !kb.is_round() {
            gone.push("explosion");
        }
        if !matches!(kb, Kind::Bars { .. } | Kind::Bubbles) {
            gone.push("invertIfNegative");
        }
        gone.extend(["pictureOptions", "shape", "bubble3D", "bubbleSize", "extLst"]);
        if kb.is_xy() != ka.is_xy() {
            gone.extend(["cat", "xVal", "val", "yVal"]);
        }
        if ka.is_line() != kb.is_line() || ka.is_round() != kb.is_round() {
            gone.extend(["spPr", "dPt"]);
        }
        gone.iter().for_each(|n| {
            e.remove(n);
        });
    }
    if (&old.name, &old.refs[0]) != (&new.name, &new.refs[0]) {
        m.put(e, "tx", w::name_of(new).as_deref(), SERIES);
    }
    let format = cache(e).and_then(|c| c.child("formatCode")).map(Elem::text);
    let tags = if kb.is_xy() { ("xVal", "yVal") } else { ("cat", "val") };
    if (&old.categories, &old.levels, &old.xs, &old.refs[1], &old.dates) != (&new.categories, &new.levels, &new.xs, &new.refs[1], &new.dates) || e.child(tags.0).is_none() {
        m.put(e, tags.0, w::across(new, kb).as_deref(), SERIES);
    }
    if (&old.values, &old.refs[2]) != (&new.values, &new.refs[2]) || e.child(tags.1).is_none() {
        m.put(e, tags.1, Some(&w::values(new, kb, format.as_deref())), SERIES);
    }
    if kb == Kind::Bubbles && ((&old.sizes, &old.size_ref) != (&new.sizes, &new.size_ref) || old.values.len() != new.values.len() || e.child("bubbleSize").is_none()) {
        m.put(e, "bubbleSize", Some(&w::sizes(new)), SERIES);
    }
    let look = |s: &Series| (s.color, s.width, s.dashed, s.line, s.hollow);
    if look(old) != look(new) || e.child("spPr").is_none() && new.color.is_some() {
        if kb.is_line() && !solid.1 {
            let sp = have(m, e, "c:spPr", SERIES);
            let ln = have(m, sp, "a:ln", SHAPE);
            if old.color != new.color || old.line != new.line || ln.children.is_empty() {
                paint(m, ln, if new.line { Some(new.color.unwrap_or(0x4472C4)) } else { None }, LINE);
            }
            if old.width != new.width || ln.attr("w").is_none() {
                ln.set_attr("w", &((new.width.unwrap_or(2.25) * 12_700.) as u32).to_string());
            }
            if old.dashed != new.dashed {
                ln.remove("custDash");
                m.put(ln, "prstDash", new.dashed.then_some("<a:prstDash val=\"dash\"/>"), LINE);
            }
        } else if new.hollow || new.color.is_some() {
            let sp = have(m, e, "c:spPr", SERIES);
            paint(m, sp, new.color.filter(|_| !new.hollow), SHAPE);
        }
        // The marks, in the same colour.
        if let (Some(c), Some(sp)) = (new.color.filter(|c| old.color != Some(*c)), e.child_mut("marker").and_then(|k| k.child_mut("spPr"))) {
            paint(m, sp, Some(c), SHAPE);
        }
    }
    if w::has_marks(kb) && !solid.1 {
        let usual = |q: &Group, s: &Series| s.marker.unwrap_or(Marker { symbol: if q.markers { Symbol::Auto } else { Symbol::None }, ..Default::default() });
        let (a, b) = (usual(oq, old), usual(q, new));
        if a.symbol != b.symbol || a.size != b.size || a.color != b.color || moved && e.child("marker").is_none() && !q.markers {
            if new.marker.is_none() && q.markers && new.color.is_none() {
                e.remove("marker");
            } else if e.child("marker").is_none() || b.symbol == Symbol::None || b.color != a.color {
                m.put(e, "marker", Some(&w::marker(&b, new.color)), SERIES);
            } else if let Some(k) = e.child_mut("marker") {
                m.val(k, "symbol", Some(w::symbol(b.symbol)), MARKER);
                m.val(k, "size", b.size.map(|s| (s as u32).to_string()).as_deref(), MARKER);
            }
        }
    }
    // Marks that nobody spelled out would not follow the colour, and without a line it would be lost.
    if w::has_marks(kb) && !solid.1 && q.markers && look(old) != look(new) && e.child("marker").is_none() {
        if let Some(c) = new.color {
            m.put(e, "marker", Some(&w::marker(&Marker::default(), Some(c))), SERIES);
        }
    }
    if w::has_smooth(kb) && !solid.1 && (old.smooth != new.smooth || moved) {
        m.val(e, "smooth", Some(if new.smooth { "1" } else { "0" }), SERIES);
    }
    if kb.is_round() && old.explosion != new.explosion {
        m.val(e, "explosion", (new.explosion > 0).then(|| new.explosion.to_string()).as_deref(), SERIES);
    }
    if moved && e.child("dPt").is_none() {
        for i in w::own_points(new).into_iter().rev() {
            let x = m.make(&w::point(i, new, kb));
            let at = e.children.iter().rposition(|h| matches!(h, Child::E(x) if matches!(x.local(), "idx" | "order" | "tx" | "spPr" | "invertIfNegative" | "marker" | "explosion"))).map_or(0, |i| i + 1);
            e.children.insert(at, Child::E(x));
        }
    } else {
        points(m, e, old, new, kb);
    }
    if plain(old) != plain(new) || new.labels.font != old.labels.font && e.child("dLbls").is_none() || oq.grouping != q.grouping || moved {
        let had = looks(e.child("dLbls"));
        let s = w::labels(new, kb, q.grouping, &had);
        // Without them, but in a group where all have them.
        let s = s.or_else(|| old.labels.any().then(|| "<c:dLbls><c:delete val=\"1\"/></c:dLbls>".into()));
        let kept = if moved || oq.grouping != q.grouping { vec![] } else { same_labels(e, old, new) };
        relabel(m, e, s);
        for p in e.child_mut("dLbls").into_iter().flat_map(Elem::elems_mut).filter(|p| p.is("dLbl")) {
            if let Ok(k) = kept.binary_search_by_key(&number_of(p), |x| Some(x.0)) {
                *p = kept[k].1.clone();
            }
        }
    }
    // Their letters on their own: the rest of what they had stays.
    if let Some(d) = e.child_mut("dLbls").filter(|d| d.child("delete").is_none()) {
        font::put(m, d, &new.labels.font, theme, LABELS);
        for p in d.elems_mut().filter(|p| p.is("dLbl")) {
            let i = number_of(p);
            match new.point_labels.iter().find(|l| Some(l.0) == i) {
                Some((_, Some(l))) => font::put(m, p, &l.font, theme, LABELS),
                None if new.labels.cells => font::put(m, p, &new.labels.font, theme, LABELS),
                _ => {}
            }
        }
    }
    if w::has_trends(kb) && !solid.1 {
        let lines = |s: &Series| s.trends.iter().filter(|t| t.kind != TrendKind::Mean).cloned().collect::<Vec<_>>();
        let (was, now) = (lines(old), lines(new));
        if was != now {
            replace(m, e, "trendline", now.iter().map(|t| (w::trend(t, new.color), was.iter().position(|o| o == t))).collect());
        }
        if old.errors != new.errors || moved && ka.is_xy() != kb.is_xy() {
            error_bars(m, e, if ka.is_xy() == kb.is_xy() { &old.errors } else { &[] }, &new.errors, kb);
        }
    }
    let (was, now) = (extras::series_exts(old), extras::series_exts(new));
    for (uri, child, space) in [(extras::CELLS_URI, "datalabelsRange", ("xmlns:c15", extras::C15)), (ODF_URI, "mean", ("xmlns:ro", ODF_URI))] {
        let of = |v: &[(&str, String)]| v.iter().find(|x| x.0 == uri).map(|x| x.1.clone());
        let now = of(&now);
        if moved || of(&was) != now {
            re_extend(m, e, (uri, child, space), now.as_deref(), SERIES);
        }
    }
}
/// The number of a point, or of its label.
fn number_of(p: &Elem) -> Option<usize> {
    p.child("idx")?.attr("val")?.trim().parse().ok()
}
/// The labels of single points that go on saying the same, by their number.
fn same_labels(e: &Elem, old: &Series, new: &Series) -> Vec<(usize, Elem)> {
    let bare = |l: &Labels| Labels { font: Font::default(), ..l.clone() };
    let own = |s: &Series| s.point_labels.iter().map(|p| (p.0, p.1.as_ref().map(bare))).collect::<std::collections::HashMap<_, _>>();
    let (a, b, all_a, all_b) = (own(old), own(new), Some(bare(&old.labels)), Some(bare(&new.labels)));
    let all = e.child("dLbls").into_iter().flat_map(Elem::elems).filter(|p| p.is("dLbl"));
    let same = |i: usize| a.get(&i).unwrap_or(&all_a) == b.get(&i).unwrap_or(&all_b);
    let mut v: Vec<(usize, Elem)> = all.filter_map(|p| Some((number_of(p)?, p))).filter(|x| same(x.0)).map(|x| (x.0, x.1.clone())).collect();
    v.light_sort_by_key(|x| x.0);
    v
}
/// Leaves the extension `uri` with what `new` (a whole `c:ext`) says in `child`, or without it. What
/// else is in it stays, like the other extensions.
fn re_extend(m: &mut Maker, e: &mut Elem, (uri, child, space): (&str, &str, (&str, &str)), new: Option<&str>, order: &[&str]) {
    let new = new.map(|s| m.make(s));
    let is_it = |h: &Child| matches!(h, Child::E(x) if x.is("ext") && x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(uri)));
    let place = e.child("extLst").and_then(|l| l.children.iter().position(is_it));
    match (place, new) {
        (None, None) => return,
        (None, Some(x)) => have(m, e, "c:extLst", order).children.push(Child::E(x)),
        (Some(k), new) => {
            let l = have(m, e, "c:extLst", order);
            let Child::E(x) = &mut l.children[k] else { return };
            let at = x.children.iter().position(|h| matches!(h, Child::E(x) if x.is(child))).unwrap_or(0);
            x.remove(child);
            if let Some(mut c) = new.and_then(|n| n.child(child).cloned()) {
                c.set_attr(space.0, space.1);
                x.children.insert(at.min(x.children.len()), Child::E(c));
            }
            if x.elems().next().is_none() {
                l.children.remove(k);
            }
        }
    }
    if e.child("extLst").is_some_and(|l| l.elems().next().is_none()) {
        e.remove("extLst");
    }
}
/// The labels without their letters.
fn plain(s: &Series) -> (Labels, Vec<(usize, Option<Labels>)>) {
    let bare = |l: &Labels| Labels { font: Font::default(), ..l.clone() };
    (bare(&s.labels), s.point_labels.iter().map(|(i, l)| (*i, l.as_ref().map(bare))).collect())
}
fn relabel(m: &mut Maker, e: &mut Elem, s: Option<String>) {
    let had = e.child("dLbls").and_then(|d| d.child("extLst")).map(|l| l.elems().filter(|x| x.is("ext")).cloned().collect::<Vec<_>>()).unwrap_or_default();
    e.remove("dLbls");
    let Some(s) = s else { return };
    let mut x = m.make(&s);
    // What Office added later, and is not known: that of the leader lines, for example.
    let had = if x.child("delete").is_some() { vec![] } else { had };
    for mut old in had {
        old.children.retain(|h| matches!(h, Child::E(y) if !y.is("showDataLabelsRange") && !y.is("dlblFieldTable")));
        if old.children.is_empty() {
            continue;
        }
        let l = have(m, &mut x, "c:extLst", LABELS);
        let uri = old.attr("uri").unwrap_or_default();
        let place = l.elems().position(|n| n.is("ext") && n.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(&uri)));
        let Some(n) = place.and_then(|k| l.elems_mut().nth(k)) else {
            l.children.push(Child::E(old));
            continue;
        };
        for (k, v) in old.attributes().iter().filter(|(k, _)| k.starts_with("xmlns:")) {
            if n.attr(k).is_none() {
                n.set_attr(k, v);
            }
        }
        let (first, last): (Vec<Child>, Vec<Child>) = old.children.into_iter().partition(|h| matches!(h, Child::E(y) if y.is("spPr") || y.is("layout")));
        n.children.splice(0..0, first);
        n.children.extend(last);
    }
    insert(e, x, SERIES);
}
const ERRORS: &[&str] = &["errDir", "errBarType", "errValType", "noEndCap", "plus", "minus", "val", "spPr", "extLst"];
/// Those with the same size only change what is new: the sizes may come from cells.
fn error_bars(m: &mut Maker, e: &mut Elem, old: &[ErrorBars], new: &[ErrorBars], kind: Kind) {
    let had: Vec<Elem> = e.elems().filter(|x| x.is("errBars")).cloned().collect();
    e.remove("errBars");
    for x in new {
        let same = old.iter().position(|o| (o.horizontal, &o.size) == (x.horizontal, &x.size));
        let b = match same.and_then(|k| Some((had.get(k)?.clone(), &old[k]))) {
            Some((mut b, o)) => {
                if (o.plus, o.minus) != (x.plus, x.minus) {
                    m.val(&mut b, "errBarType", Some(w::error_sides(x)), ERRORS);
                }
                if o.cap != x.cap {
                    m.val(&mut b, "noEndCap", Some(if x.cap { "0" } else { "1" }), ERRORS);
                }
                if o.color != x.color {
                    let sp = have(m, &mut b, "c:spPr", ERRORS);
                    let ln = have(m, sp, "a:ln", SHAPE);
                    paint(m, ln, Some(x.color.unwrap_or(w::ERROR_COLOR)), LINE);
                }
                b
            }
            None => m.make(&w::errors(x, kind)),
        };
        insert(e, b, SERIES);
    }
}
/// All the children with that name: those that stay, as they were.
fn replace(m: &mut Maker, e: &mut Elem, tag: &str, v: Vec<(String, Option<usize>)>) {
    let had: Vec<Elem> = e.elems().filter(|x| x.is(tag)).cloned().collect();
    e.remove(tag);
    for (s, k) in v {
        let x = match k.and_then(|k| had.get(k)) {
            Some(x) => x.clone(),
            None => m.make(&s),
        };
        insert(e, x, SERIES);
    }
}
/// Colours and distances of single points.
fn points(m: &mut Maker, e: &mut Elem, old: &Series, new: &Series, kind: Kind) {
    if (&old.point_colors, &old.point_explosion) == (&new.point_colors, &new.point_explosion) {
        return;
    }
    let mut all = w::own_points(old);
    all.extend(w::own_points(new));
    all.light_sort();
    all.dedup();
    fn of<T: Copy>(v: &[(usize, T)], i: usize) -> Option<T> {
        v.iter().find(|p| p.0 == i).map(|p| p.1)
    }
    let is_it = |h: &Child, i: usize| matches!(h, Child::E(x) if x.is("dPt") && x.child("idx").and_then(|k| k.attr("val")).and_then(|v| v.trim().parse().ok()) == Some(i));
    for i in all {
        let (ca, cb) = (of(&old.point_colors, i), of(&new.point_colors, i));
        let (xa, xb) = (of(&old.point_explosion, i), of(&new.point_explosion, i));
        if ca == cb && xa == xb {
            continue;
        }
        let at = e.children.iter().position(|h| is_it(h, i));
        let Some(Child::E(p)) = at.and_then(|k| e.children.get_mut(k)) else {
            let x = m.make(&w::point(i, new, kind));
            // In order among the others.
            let after = |h: &Child| matches!(h, Child::E(x) if x.is("dPt") && x.child("idx").and_then(|k| k.attr("val")).and_then(|v| v.trim().parse::<usize>().ok()).is_some_and(|k| k > i));
            match e.children.iter().position(after) {
                Some(k) => e.children.insert(k, Child::E(x)),
                None => insert(e, x, SERIES),
            }
            continue;
        };
        if xa != xb {
            m.val(p, "explosion", xb.map(|v| v.to_string()).as_deref(), POINT);
        }
        match (ca != cb, cb) {
            (true, Some(c)) => {
                let sp = have(m, p, "c:spPr", POINT);
                if kind.is_line() {
                    let ln = have(m, sp, "a:ln", SHAPE);
                    paint(m, ln, Some(c), LINE);
                } else {
                    paint(m, sp, Some(c), SHAPE);
                }
            }
            (true, None) => {
                p.remove("spPr");
            }
            _ => {}
        }
    }
}
