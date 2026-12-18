use super::*;
use documento::typography::{DropCap, LineNumbers};
use documento::*;

fn par_in(t: &str, idioma: u16) -> Parrafo {
    let prop = Arc::new(PropC { fuente: "Carlito".into(), tam: 12., idioma, ..Default::default() });
    let mut p = Parrafo { fin: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.trozos.push(Trozo { prop, cont: Cont::Texto(t.into()) });
    }
    p
}
fn doc(b: Vec<Bloque>) -> Documento {
    Documento { secciones: vec![Seccion { ancho: 300., alto: 400., margen: [20.; 4], bloques: b, ..Default::default() }], tab_defecto: 36., ..Default::default() }
}
fn lay(d: &Documento) -> Vec<Pagina> {
    maquetar(d, &mut Fuentes::default())
}
fn hyphens(p: &[Pagina]) -> usize {
    p.iter().flat_map(|p| &p.ordenes).filter(|o| matches!(o, dibujo::Orden::Texto { forma, .. } if &*forma.texto == "-")).count()
}
fn words(p: &[Pagina]) -> String {
    p.iter().map(|p| p.texto()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn install_patterns() -> u16 {
    let h = ortografia::hyphen::Hyphenator::parse(b"UTF-8\n1ta\n1pa\n1ma\n1ra\n1ca\n".to_vec()).unwrap();
    ortografia::hyphen::install("qx-QX", h);
    documento::idioma::numero("qx-QX")
}

#[test]
fn hyphenation_splits_long_words_only_when_on() {
    let lang = install_patterns();
    let text = "acaparamaratapatacara ".repeat(30);
    let mut q = par_in(&text, lang);
    q.prop.alin = Alin::Justificado;
    let mut d = doc(vec![Bloque::Parrafo(q.clone())]);
    assert_eq!(hyphens(&lay(&d)), 0);
    d.hyphenation = true;
    let p = lay(&d);
    assert!(hyphens(&p) > 3, "{}", hyphens(&p));
    // The text of the page is still the document's: the hyphens are only drawn.
    assert_eq!(words(&p), text.trim());
    // Lines end close to the margin and never beyond it.
    for t in p.iter().flat_map(|p| &p.textos) {
        assert!(t.x + t.w <= 280.5, "{} {}", t.x, t.w);
    }
    // The paragraph can refuse it.
    let mut r = q.clone();
    r.prop.no_hyphenation = true;
    d.secciones[0].bloques = vec![Bloque::Parrafo(r)];
    assert_eq!(hyphens(&lay(&d)), 0);
}

#[test]
fn drop_cap_pushes_the_first_lines() {
    let mut frame = par_in("L", 0);
    frame.id = 7;
    frame.prop.drop_cap = Some(DropCap { lines: 3, distance: 4., margin: false });
    let body = par_in(&"orem ipsum dolor sit amet consectetur ".repeat(12), 0);
    let d = doc(vec![Bloque::Parrafo(frame), Bloque::Parrafo(body)]);
    let p = lay(&d);
    let big = p[0].ordenes.iter().find_map(|o| match o {
        dibujo::Orden::Texto { tam, forma, x, .. } if &*forma.texto == "L" => Some((*tam, *x)),
        _ => None,
    });
    let (tam, x) = big.expect("the letter is drawn");
    assert!(tam > 30., "{tam}");
    assert!((x - 20.).abs() < 0.5);
    let mut ys: Vec<f32> = p[0].textos.iter().filter(|t| t.sale.p != 7).map(|t| t.y).collect();
    ys.dedup();
    let left = |y: f32| p[0].textos.iter().filter(|t| t.y == y && t.sale.p != 7).map(|t| t.x).fold(f32::MAX, f32::min);
    for y in &ys[..3] {
        assert!(left(*y) > 40., "{}", left(*y));
    }
    assert!((left(ys[3]) - 20.).abs() < 0.5);
    // The letter can be clicked: it is the text of its own paragraph.
    assert!(p[0].textos.iter().any(|t| t.sale.p == 7 && &*t.forma.texto == "L"));
    assert_eq!(words(&p).chars().next(), Some('L'));
}

#[test]
fn line_numbers_in_the_margin() {
    let mut d = doc(vec![Bloque::Parrafo(par_in(&"palabra ".repeat(80), 0))]);
    d.secciones[0].line_numbers = Some(LineNumbers { count_by: 2, ..Default::default() });
    let p = lay(&d);
    let nums: Vec<String> = p[0].ordenes.iter().filter_map(|o| match o {
        dibujo::Orden::Texto { forma, x, .. } if *x < 20. => Some(forma.texto.to_string()),
        _ => None,
    }).collect();
    assert!(nums.len() >= 3);
    assert_eq!(&nums[..3], ["2", "4", "6"]);
    // Not part of the text.
    assert!(!words(&p).contains('2'));
}

#[test]
fn unequal_columns_have_their_widths() {
    let mut d = doc(vec![Bloque::Parrafo(par_in(&"palabra ".repeat(400), 0))]);
    let s = &mut d.secciones[0];
    s.columnas = 2;
    s.column_widths = vec![(60., 20.), (180., 0.)];
    let p = lay(&d);
    let xs: Vec<f32> = p[0].textos.iter().map(|t| t.x).collect();
    let second = xs.iter().copied().filter(|x| *x > 85.).fold(f32::MAX, f32::min);
    assert!((second - 100.).abs() < 0.5, "{second}");
    assert!(p[0].textos.iter().filter(|t| t.x < 90.).all(|t| t.x + t.w <= 80.5));
}

#[test]
fn live_fields_show_the_document_data() {
    let mut q = par_in("De ", 0);
    q.trozos.push(Trozo { prop: q.fin.clone(), cont: Cont::Field(Arc::new(fields::Field { kind: fields::LiveField::Title, cached: "viejo".into(), case: None })) });
    let mut d = doc(vec![Bloque::Parrafo(q)]);
    d.field_data.title = "Informe anual".into();
    assert_eq!(words(&lay(&d)), "De Informe anual");
}
