use super::*;
use dibujo::Fuentes;

fn textos(e: &mut Editor, i: usize) -> String {
    let p = e.pagina(i, &mut Fuentes::default()).unwrap();
    p.textos.iter().map(|t| &*t.forma.texto).collect::<Vec<_>>().join("|")
}

#[test]
fn pie_fecha_y_numero_en_todas_menos_la_portada() {
    let mut e = Editor::en_blanco();
    e.nueva_diapositiva(Some(0), 1).unwrap();
    e.nueva_diapositiva(Some(1), 1).unwrap();
    assert!(e.es_portada(0) && !e.es_portada(1));
    let p = Pie { fecha: Some(FechaPie::Auto), numero: true, texto: Some("Curso <2026>".into()) };
    e.poner_pie(&[0, 1, 2], &p, true).unwrap();
    assert_eq!(e.pie(0), Pie::default(), "not on the title slide");
    assert_eq!(e.pie(1), p);
    let t = textos(&mut e, 2);
    assert!(t.contains("Curso <2026>") && t.contains(&fecha_de_hoy()), "{t}");
    assert!(t.split('|').any(|s| s == "3"), "slide number: {t}");
    // Saved as PowerPoint does, with the layout's idx.
    let b = e.bytes().unwrap();
    let mut q = Paquete::de_bytes(b).unwrap();
    let nombres: Vec<String> = q.nombres().filter(|n| n.starts_with("ppt/slides/slide")).map(String::from).collect();
    let xs: Vec<String> = nombres.iter().map(|n| String::from_utf8(q.parte(n).unwrap()).unwrap()).collect();
    assert_eq!(xs.iter().filter(|x| x.contains("type=\"ftr\"")).count(), 2);
    assert!(xs.iter().any(|x| x.contains("type=\"sldNum\" sz=\"half\" idx=\"12\"") && x.contains("type=\"slidenum\"") && x.contains("type=\"datetime1\"") && x.contains("Curso &lt;2026&gt;")));
    // Changed again: a fixed date and no number; undone in one step.
    let p2 = Pie { fecha: Some(FechaPie::Fija("1 de enero".into())), numero: false, texto: None };
    e.poner_pie(&[1, 2], &p2, false).unwrap();
    assert_eq!(e.pie(2), p2);
    assert!(textos(&mut e, 2).contains("1 de enero"));
    assert!(e.deshacer(false));
    assert_eq!(e.pie(2), p);
    assert!(e.deshacer(false));
    assert_eq!(e.pie(1), Pie::default());
}
