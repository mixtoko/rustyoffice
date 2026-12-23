use super::super::*;

/// One of each kind: tag, kind, authors, title, container, year, day, month, city, publisher,
/// volume, issue, pages, edition, address.
fn sources() -> Vec<Source> {
    let one = "Pérez, Ana María";
    let two = "Pérez, Ana María; Ruiz, Luis";
    let three = "Pérez, Ana María; Ruiz, Luis; Sanz, Eva";
    let four = "Pérez, Ana María; Ruiz, Luis; Sanz, Eva; Vidal, Joan";
    let all: [[&str; 15]; 14] = [
        ["book1", "Book", one, "Los mapas", "", "2020", "", "", "Madrid", "Alba", "", "", "", "", ""],
        ["book2", "Book", two, "Los mapas del norte", "", "2020", "", "", "Madrid", "Alba", "", "", "", "2", ""],
        ["book3", "Book", three, "Tres autores", "", "2019", "", "", "Madrid", "Alba", "", "", "", "", ""],
        ["book4", "Book", four, "Cuatro autores", "", "2018", "", "", "Madrid", "Alba", "", "", "", "", ""],
        ["corp", "Book", "Naciones Unidas", "Informe mundial", "", "2015", "", "", "Ginebra", "ONU", "", "", "", "", ""],
        ["anon", "Book", "", "Poema del Cid", "", "1980", "", "", "Burgos", "Sol", "", "", "", "", ""],
        ["nodate", "Book", one, "Sin fecha", "", "", "", "", "Madrid", "Alba", "", "", "", "", ""],
        ["art", "JournalArticle", two, "El mapa", "Revista de Mapas", "2021", "", "", "", "", "3", "2", "10-20", "", ""],
        ["artu", "JournalArticle", one, "Otro mapa", "Revista de Mapas", "2021", "", "", "", "", "3", "", "", "", "https://a.es/1"],
        ["news", "ArticleInAPeriodical", one, "La noticia", "El Diario", "2021", "5", "3", "", "", "", "", "7", "", ""],
        ["sect", "BookSection", one, "El capítulo", "Libro grande", "2017", "", "", "Madrid", "Alba", "", "", "30-45", "2", ""],
        ["conf", "ConferenceProceedings", one, "La ponencia", "Congreso de Mapas", "2016", "", "", "Lugo", "Uno", "", "", "3-9", "", ""],
        ["web", "InternetSite", one, "La página", "El sitio", "2022", "5", "marzo", "", "", "", "", "", "", "https://a.es/p"],
        ["rep", "Report", one, "El informe", "", "2014", "", "", "Madrid", "Instituto Geo", "", "", "", "", ""],
    ];
    all.iter()
        .map(|x| {
            let t = |i: usize| x[i].to_string();
            let mut s = Source { tag: t(0), kind: t(1), title: t(3), container: t(4), year: t(5), day: t(6), month: t(7), city: t(8), publisher: t(9), volume: t(10), issue: t(11), pages: t(12), edition: t(13), url: t(14), ..Default::default() };
            set_authors(&mut s, x[2]);
            s
        })
        .collect()
}
fn listed(style: Style, lang: &str) -> Vec<String> {
    let v = sources();
    let mut order: Vec<&Source> = v.iter().collect();
    order.sort_by_key(|s| sort_key(s, style));
    let order: Vec<String> = order.into_iter().map(|s| s.tag.clone()).collect();
    let all = Cited::new(&v, &order, style, lang);
    let mut before = None;
    let mut out = vec![];
    for t in &order {
        let s = all.find(t).unwrap();
        let e: String = entry(s, &all, before).into_iter().map(|x| if x.1 { format!("*{}*", x.0) } else { x.0 }).collect();
        let c = |p: &str| cite(&Citation { items: vec![(t.clone(), p.into())] }, &all);
        out.push(format!("{t} | {e} | {} {} {}", c(""), c("7"), c("7-9")));
        before = Some(s);
    }
    out
}

/// `styles_samples.txt` was compared line by line with what citeproc-js writes with the styles
/// `iso690-author-date-en` and `-fr`, `modern-language-association`, `chicago-author-date` and
/// `harvard-anglia-ruskin-university` of the Citation Style Language project. Not like them:
/// - titles in English keep their capitals, and months are not shortened in Harvard;
/// - the edition says so in ISO 690, and its citations put «y» in Spanish;
/// - MLA only names the first of three authors, also when that needs the title;
/// - the day goes before the month in Chicago if the language is not English.
#[test]
fn each_kind_in_each_style() {
    let mut now = String::new();
    for (s, name) in &STYLES[2..] {
        for l in ["es", "en"] {
            now += &format!("===== {name} {l}\n{}\n", listed(*s, l).join("\n"));
        }
    }
    for (a, b) in now.lines().zip(include_str!("styles_samples.txt").lines()) {
        assert_eq!(a, b);
    }
    assert_eq!(now.lines().count(), include_str!("styles_samples.txt").lines().count());
}
/// With things missing nothing is left hanging.
#[test]
fn sources_with_little_in_them() {
    let mut wrong = std::collections::BTreeMap::new();
    for (style, _) in STYLES {
        for (kind, ..) in KINDS {
            for lang in ["es", "en", "fr", "", "ñ"] {
                for k in 0..128u32 {
                    let t = |i: u32, x: &str| if k >> i & 1 == 1 { x.to_string() } else { String::new() };
                    let mut s = Source { tag: "x".into(), kind: kind.into(), title: "Uno".into(), container: t(0, "Dos"), year: t(1, "2020"), city: t(2, "Lugo"), publisher: t(3, "Alba"), volume: t(4, "3"), pages: t(4, "7"), edition: t(5, "Segunda"), month: t(5, "13"), url: t(6, "https://a.es"), ..Default::default() };
                    if k % 2 == 0 {
                        set_authors(&mut s, "Ruiz, Ana");
                    }
                    let (v, order) = ([s], ["x".to_string()]);
                    let all = Cited::new(&v, &order, style, lang);
                    let e: String = entry(&v[0], &all, None).into_iter().map(|x| x.0).collect();
                    assert!(e.contains("Uno") && !cite(&Citation { items: vec![("x".into(), "7".into())] }, &all).is_empty());
                    if !matches!(style, Style::Apa | Style::Ieee) {
                        for bad in ["..", ". .", ", ,", ",,", "  ", " .", ",.", ": ,", "()", "[]"] {
                            if e.contains(bad) {
                                wrong.insert(format!("{style:?} {kind} {bad:?}"), e.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_particle_after_the_initials_in_harvard() {
    let mut s = Source { tag: "q".into(), kind: "Book".into(), title: "El Quijote".into(), year: "1605".into(), ..Default::default() };
    for (name, shown) in [("Cervantes, Miguel de", "Cervantes, M. de, 1605"), ("Tolkien, John Ronald Reuel", "Tolkien, J.R.R., 1605")] {
        set_authors(&mut s, name);
        let (v, order) = ([s.clone()], ["q".to_string()]);
        let all = Cited::new(&v, &order, Style::Harvard, "es");
        let e: String = entry(&v[0], &all, None).into_iter().map(|x| x.0).collect();
        assert!(e.starts_with(shown), "{e}");
    }
}
