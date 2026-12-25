use super::*;
use words::UNITS;

fn chunks(s: &str) -> Vec<&str> {
    words(s).into_iter().map(|(a, b)| &s[a..b]).collect()
}

/// A temporary folder of its own for each test.
fn folder(n: &str) -> PathBuf {
    let d = testdir::shared_file(&format!("spell-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn splits_words_like_libreoffice() {
    assert_eq!(chunks("Hola, mundo: ¿qué tal?"), ["Hola", "mundo", "qué", "tal"]);
    // Acronyms, digits and single letters are not checked.
    assert_eq!(chunks("La ONU y la OTAN en 2024: A4, mp3, 3er, x"), ["La", "la", "en"]);
    // Neither are the ordinals.
    assert_eq!(chunks("el nº 5 y la Mª"), ["el", "la"]);
    // Nor the units of a number, that alone are as any other word.
    assert_eq!(chunks("caen 600 mm al año, a 90 km/h o 0,15 €/kWh; de 5-10 cm. Un mm 3 casas"), ["caen", "al", "año", "de", "Un", "mm", "casas"]);
    assert!(UNITS.is_sorted());
    // Addresses and e-mails are left out whole.
    assert_eq!(chunks("ve a https://ejemplo.com/xyzzy o www.qwe.es, o a pepe@qwe.com ya"), ["ve", "ya"]);
    // Apostrophes and hyphens inside the word; quotes and stray hyphens outside.
    assert_eq!(chunks("l'home d’aquí 'hola' físico-químico - fin-"), ["l'home", "d’aquí", "hola", "físico-químico", "fin"]);
    // Ranges are in bytes and respect accented letters.
    let s = "ñandú\u{a0}camión";
    assert_eq!(words(s), [(0, 7), (9, 16)]);
    assert_eq!(chunks("ca\u{ad}mión"), ["ca\u{ad}mión"]);
    assert!(words("").is_empty());
    assert!(words("   ---  ...").is_empty());
}

#[test]
fn abbreviations_are_not_mistakes() {
    let left = |s: &str, lang: &str| -> Vec<String> { words(s).into_iter().filter(|w| !abbreviated(s, *w, lang)).map(|(a, b)| s[a..b].to_string()).collect() };
    assert_eq!(left("Uds. y Vds., pág. 3 (feb.), etc.", "es"), Vec::<String>::new());
    // Without its full stop, or in another language, it is a word like any other.
    assert_eq!(left("Uds y feb, ene.", "en"), ["Uds", "feb", "ene"]);
    assert_eq!(left("usw. feb. uds.", "de-DE"), Vec::<String>::new());
    assert_eq!(left("la dott.ssa e il Sig.ri Rossi, prof. ssa", "it"), ["la", "il", "Rossi", "ssa"]);
    assert_eq!(left("casa.pero ñ.", "es"), ["casa", "pero"]);
    assert!(!abbreviated("á.", (1, 2), "es") && !abbreviated("a.", (0, 9), "es"));
}

#[test]
fn language_names() {
    assert_eq!(normalize("es-ES"), "es_ES");
    assert_eq!(normalize("ca_es"), "ca_ES");
    assert_eq!(normalize("EN"), "en");
    assert!(find("../../etc/passwd").is_none());
    assert!(find("").is_none());
}

const AFF: &str = "SET ISO8859-1\nTRY esianrtolcdugmphbyfvkwz\nREP 1\nREP k c\nSFX S Y 1\nSFX S ón ones ón\nKEEPCASE K\nFORBIDDENWORD F\n";

#[test]
fn system_and_latin1_dictionaries() {
    let d = folder("sistema");
    // An "xx_XX" dictionary in Latin-1, like the old myspell ones.
    let dict: Vec<u8> = "4\ncanción/S\ncasa\nNASA/K\nmalo/F\n".chars().map(|c| c as u32 as u8).collect();
    std::fs::write(d.join("xx_XX.aff"), AFF.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>()).unwrap();
    std::fs::write(d.join("xx_XX.dic"), dict).unwrap();
    std::fs::write(d.join("hyph_xx_XX.dic"), "x").unwrap();
    std::env::set_var("RUSTYOFFICE_DICTIONARIES", &d);
    assert_eq!(available(), ["xx_XX"]);
    // Another variant of the same language works; another language does not.
    assert!(find("xx-YY").is_some());
    assert!(find("zz").is_none());
    let x = Dictionary::load("xx-XX").unwrap();
    assert_eq!(x.name, "xx_XX");
    assert!(x.is_correct("canción") && x.is_correct("canciones") && x.is_correct("Canción") && x.is_correct("CASA"));
    assert!(!x.is_correct("cancion") && !x.is_correct("malo") && !x.is_correct("Nasa"));
    assert!(x.is_correct("ca\u{ad}sa"));
    assert_eq!(x.suggestions("kasa", 5).first().map(String::as_str), Some("casa"));
    assert!(x.suggestions("cancion", 5).contains(&"canción".to_string()));
    let mut c = SpellChecker::new(std::sync::Arc::new(x));
    assert!(c.is_correct("casa") && c.is_correct("casa") && !c.is_correct("cosa"));
    std::env::remove_var("RUSTYOFFICE_DICTIONARIES");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn broken_dictionary_breaks_nothing() {
    for (a, d) in [("FLAG num\nSFX", "x\n\u{0}/999999999999\n"), ("", ""), ("PFX A Y 9\n", "2\nb/A\n")] {
        let _ = std::panic::catch_unwind(|| Dictionary::from_strs(a, d).map(|x| x.is_correct("b")));
    }
    let d = folder("roto");
    std::fs::write(d.join("a.aff"), "SET KOI8-R\n").unwrap();
    std::fs::write(d.join("a.dic"), "1\nx\n").unwrap();
    assert!(Dictionary::from_files(&d.join("a.aff"), &d.join("a.dic")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn system_spanish() {
    let (a, d) = (Path::new("/usr/share/hunspell/es_ES.aff"), Path::new("/usr/share/hunspell/es_ES.dic"));
    if !a.exists() || !d.exists() {
        return;
    }
    let t = std::time::Instant::now();
    let x = Dictionary::from_files(a, d).unwrap();
    eprintln!("es_ES cargado en {:?}", t.elapsed());
    for w in ["camión", "Madrid", "rápidamente", "físico-químico", "dámelo", "ESPAÑA", "etc"] {
        assert!(x.is_correct(w), "{w}");
    }
    for w in ["camion", "madrid", "ortografico", "holaa"] {
        assert!(!x.is_correct(w), "{w}");
    }
    let t = std::time::Instant::now();
    let s = x.suggestions("camion", 5);
    eprintln!("sugerencias en {:?}", t.elapsed());
    assert_eq!(s.first().map(String::as_str), Some("camión"));
    assert!(x.suggestions("ortografico", 5).contains(&"ortográfico".to_string()));
}

#[test]
fn personal_dictionary() {
    let d = folder("personal");
    let r = d.join("rustyoffice/diccionario.txt");
    let mut p = Personal::load(Some(r.clone()));
    assert!(p.is_empty() && !p.contains("Folio"));
    p.add("Folio").unwrap();
    p.add("xyzzy").unwrap();
    assert!(p.add("").is_err() && p.add("a\nb").is_err());
    assert_eq!(std::fs::read_to_string(&r).unwrap(), "Folio\nxyzzy\n");
    // What someone else added in the meantime is kept.
    std::fs::write(&r, "Folio\nxyzzy\notra\n").unwrap();
    p.add("Ábaco").unwrap();
    let q = Personal::load(Some(r.clone()));
    assert!(q.contains("Folio") && q.contains("otra") && q.contains("Ábaco") && q.len() == 4);
    // Taking one out leaves the others, also those of another window.
    std::fs::write(&r, "Folio\nxyzzy\notra\nnueva\n").unwrap();
    p.remove("xyzzy").unwrap();
    p.remove("no está").unwrap();
    assert_eq!((std::fs::read_to_string(&r).unwrap().as_str(), p.words()), ("Folio\notra\nnueva\n", vec!["Folio".to_string(), "nueva".into(), "otra".into()]));
    assert!(!p.contains("xyzzy"));
    // Comments, lines too long and what is not UTF-8 stay as they were, and what another
    // window took out does not come back.
    let long = "x".repeat(crate::MAX_WORD + 1);
    let odd = [b"# mine\r\nFolio\r\n".as_slice(), long.as_bytes(), b"\nma\xF1ana\nlast"].concat();
    std::fs::write(&r, &odd).unwrap();
    p.add("Folio").unwrap();
    assert_eq!(std::fs::read(&r).unwrap(), odd);
    p.add("fin").unwrap();
    assert_eq!(std::fs::read(&r).unwrap(), [odd.as_slice(), b"\nfin\n"].concat());
    assert!(!p.contains("otra") && p.add("#no").is_err());
    p.remove("Folio").unwrap();
    assert_eq!(std::fs::read(&r).unwrap(), [b"# mine\r\n".as_slice(), long.as_bytes(), b"\nma\xF1ana\nlast\nfin\n"].concat());
    // One too big, or that cannot be read, is left alone.
    let big = "palabra\n".repeat((5 << 20) / 8);
    std::fs::write(&r, &big).unwrap();
    assert!(p.add("nueva").is_err() && p.remove("palabra").is_err());
    assert_eq!(std::fs::metadata(&r).unwrap().len(), big.len() as u64);
    std::fs::remove_file(&r).unwrap();
    std::fs::create_dir(&r).unwrap();
    assert!(p.add("nueva").is_err() && r.is_dir());
    // No leftover temporary files.
    assert_eq!(std::fs::read_dir(r.parent().unwrap()).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn what_sounds_the_same_is_suggested_first() {
    let aff = "SET UTF-8\nTRY aeiorsntlbv\n";
    let d = Dictionary::from_strs(aff, "6\nbetas\nbeatas\nrentas\nventas\nlentas\nmentas\n").unwrap();
    assert_eq!(d.suggestions("bentas", 2)[0], "ventas");
    let aff = "SET UTF-8\nTRY aeiorsntlbvh\n";
    let d = Dictionary::from_strs(aff, "3\nala\nola\nhola\n").unwrap();
    assert_eq!(d.suggestions("jola", 2)[0], "hola", "the key beside");
    assert_eq!((sounds("zapallo"), sounds("Gente")), ("sapayo".into(), "jente".into()));
}
