use super::super::super::tests::Bench;
use super::*;

/// A document with the paragraphs that are given.
fn docx(body: &str) -> Vec<u8> {
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.write().unwrap()
}
fn p(lang: &str, s: &str) -> String {
    format!("<w:p><w:r><w:rPr><w:lang w:val=\"{lang}\"/></w:rPr><w:t>{s}</w:t></w:r></w:p>")
}
struct Voiced {
    b: Bench,
    fake: Fakes,
}
impl Voiced {
    fn new(body: &str) -> Voiced {
        let mut b = Bench::new();
        let fake = Fakes::default();
        b.app.shared.aloud.fake = Some(fake.clone());
        b.open("a.docx", &docx(body));
        Voiced { b, fake }
    }
    fn says(&mut self, v: &[Said]) {
        let s: String = v.iter().map(Said::line).collect();
        let f = lock(&self.fake).last().unwrap().0.clone();
        listen(s.as_bytes(), &f, &|| {});
        // Unless the test wants it to have died.
        lock(&f).gone = v.is_empty();
        self.b.paint();
    }
    fn begin(&mut self) -> Vec<Order> {
        self.b.action(order(AloudOp::Read));
        let v = |id: &str, lang: &str| Said::Voice(Voice { id: id.into(), lang: lang.into(), name: id.into() });
        self.says(&[v("Alba", "es-ES"), v("Daisy", "en-GB"), v("Bruno", "es-ES"), Said::Ready]);
        self.told()
    }
    /// What the voice has been told since the last time.
    fn told(&self) -> Vec<Order> {
        lock(&self.fake).last().unwrap().1.try_iter().collect()
    }
    fn word(&self) -> Option<String> {
        let s = self.b.app.shared.aloud.session.as_ref()?;
        let v = self.b.app.aloud_view(s.tab)?;
        let (a, b) = v.said_word()?;
        Some(v.editor()?.logical(a.p)[a.i as usize..b.i as usize].to_string())
    }
    fn reads(&self) -> bool {
        self.b.app.shared.aloud.session.is_some()
    }
    fn note(&self) -> String {
        self.b.app.tabs[self.b.app.current].note.clone().unwrap_or_default()
    }
}
fn say(o: &Order) -> (u32, &str, &str, &str, u32) {
    let Order::Say(s) = o else { panic!("{o:?}") };
    (s.n, &s.text, &s.lang, &s.voice, s.speed)
}

#[test]
fn it_reads_phrase_by_phrase() {
    let mut v = Voiced::new(&format!("{}{}", p("es-ES", "Hola a todos. Segunda frase."), p("en-GB", "The end")));
    let o = v.begin();
    assert_eq!(o.iter().map(say).collect::<Vec<_>>(), [(1, "Hola a todos.", "es-ES", "", 100), (2, "Segunda frase.", "es-ES", "", 100)]);
    v.says(&[Said::Began(1), Said::Word(1, 5)]);
    assert_eq!(v.word().as_deref(), Some("a"));
    v.says(&[Said::Word(1, 7), Said::Ended(1), Said::Began(2)]);
    assert_eq!(v.word().as_deref(), Some("Segunda"));
    let o = v.told();
    assert_eq!(o.iter().map(say).collect::<Vec<_>>(), [(3, "The end", "en-GB", "", 100)]);
    // What it says of a phrase that has gone by, or out of it, is nothing.
    v.says(&[Said::Word(1, 0), Said::Word(9, 0), Said::Word(2, 5000)]);
    assert_eq!(v.word(), None);
    v.says(&[Said::Ended(2), Said::Began(3), Said::Word(3, 4)]);
    assert_eq!(v.word().as_deref(), Some("end"));
    v.says(&[Said::Ended(3)]);
    assert!(!v.reads() && v.told().iter().all(|o| *o == Order::Stop) && v.note().is_empty());
}
#[test]
fn pauses_and_goes_on_from_the_same_word() {
    let mut v = Voiced::new(&format!("{}{}{}", p("es-ES", "Primero de todos."), p("es-ES", "Segundo de todos."), p("es-ES", "Tercero.")));
    v.begin();
    v.says(&[Said::Began(1), Said::Word(1, 8)]);
    v.b.action(order(AloudOp::Pause));
    assert_eq!(v.told(), [Order::Stop]);
    // What was on its way does not move it.
    v.says(&[Said::Word(1, 11), Said::Ended(1)]);
    assert_eq!(v.word().as_deref(), Some("de"));
    v.b.action(order(AloudOp::Pause));
    let o = v.told();
    assert_eq!((say(&o[0]).1, say(&o[1]).1), ("de todos.", "Segundo de todos."));
    v.says(&[Said::Began(3), Said::Word(3, 3)]);
    assert_eq!(v.word().as_deref(), Some("todos"));
    // Paragraphs: the next one, and back to the start of this one or to the one before.
    v.b.action(order(AloudOp::Go(false)));
    let o = v.told();
    assert_eq!((&o[0], say(&o[1]).1), (&Order::Stop, "Segundo de todos."));
    assert_eq!(v.word().as_deref(), Some("Segundo"));
    v.b.action(order(AloudOp::Go(true)));
    assert_eq!(say(&v.told()[1]).1, "Primero de todos.");
    v.b.action(order(AloudOp::Go(true)));
    assert_eq!(say(&v.told()[1]).1, "Primero de todos.");
    v.b.key(Key::Esc, false);
    assert!(!v.reads() && v.told() == [Order::Stop]);
}
#[test]
fn speed_and_voice_are_heard_at_once() {
    let mut v = Voiced::new(&p("es-ES", "Hola a todos."));
    v.begin();
    v.says(&[Said::Began(1), Said::Word(1, 5)]);
    v.b.action(order(AloudOp::Voices));
    let texts: Vec<String> = match &v.b.app.menu.as_ref().unwrap().what {
        bar::List::Options(v) => v.iter().map(|c| c.text.trim().to_string()).collect(),
        _ => vec![],
    };
    assert_eq!(texts, ["✓ Voz del sistema", "", "Alba (es-ES)", "Bruno (es-ES)"]);
    v.b.action(order(AloudOp::Voice(Some(2))));
    let o = v.told();
    assert_eq!((&o[0], say(&o[1])), (&Order::Stop, (2, "a todos.", "es-ES", "Bruno", 100)));
    v.b.action(order(AloudOp::Speeds));
    v.b.action(order(AloudOp::Speed(150)));
    assert_eq!(say(&v.told()[1]), (3, "a todos.", "es-ES", "Bruno", 150));
    v.b.action(order(AloudOp::Voices));
    v.b.action(order(AloudOp::Voice(None)));
    assert_eq!(say(&v.told()[1]).3, "");
}
#[test]
fn it_ends_with_what_is_written_or_closed() {
    let body = p("es-ES", "Hola a todos.");
    let mut v = Voiced::new(&body);
    v.begin();
    // Moving the cursor is not writing.
    v.b.key(Key::Right, false);
    assert!(v.reads());
    v.b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    v.b.paint();
    assert!(!v.reads() && v.told() == [Order::Stop]);
    let mut v = Voiced::new(&body);
    v.begin();
    v.b.app.new_document();
    v.b.wait();
    assert!(!v.reads());
    let mut v = Voiced::new(&body);
    v.begin();
    v.b.app.make(Action::Close(0));
    v.b.paint();
    assert!(!v.reads());
    assert_eq!(v.told(), [Order::Stop]);
}
#[test]
fn it_says_what_is_missing() {
    let mut v = Voiced::new(&format!("{}{}", p("eu-ES", "Kaixo guztioi."), p("eu-ES", "Agur.")));
    let o = v.begin();
    // Once, and with the voice of always.
    assert!(v.note().contains("Euskera"), "{}", v.note());
    assert_eq!(say(&o[0]).2, "es-ES");
    v.b.app.tabs[0].note = None;
    v.says(&[Said::Began(1), Said::Ended(1), Said::Began(2)]);
    assert_eq!(v.note(), "");
    // It has not told a word of the first one: the second is seen whole.
    assert_eq!(v.word().as_deref(), Some("Agur."));
    v.says(&[]);
    assert!(!v.reads() && v.note().contains("ha dejado de funcionar"));
    v.b.action(order(AloudOp::Read));
    v.says(&[Said::Missing]);
    assert!(!v.reads() && v.note() == missing());
    // A service that does not answer.
    v.b.action(order(AloudOp::Read));
    let late = Instant::now().checked_sub(OPENING * 2);
    if let Some(t) = late {
        v.b.app.shared.aloud.session.as_mut().unwrap().heard = t;
        assert!(v.b.app.next_tick().unwrap() < Instant::now());
        v.b.paint();
        assert!(!v.reads() && v.note().contains("no contesta"));
    }
    let mut v = Voiced::new("<w:p/>");
    v.b.action(order(AloudOp::Read));
    assert!(!v.reads() && v.note() == "Aquí no hay texto que leer");
}
/// The view goes with the words, but not when somebody has taken it elsewhere.
#[test]
fn the_view_goes_after_the_word() {
    let mut v = Voiced::new(&(0..300).map(|i| p("es-ES", &format!("Frase número {i}."))).collect::<String>());
    v.begin();
    let top = |v: &Voiced| match v.b.app.view() {
        Some(View::Word(w)) => w.scrolled(),
        _ => 0.,
    };
    let mut n = 1;
    let mut on = |v: &mut Voiced, k: u32| {
        for _ in 0..k {
            v.says(&[Said::Began(n), Said::Word(n, 0), Said::Ended(n)]);
            n += 1;
        }
    };
    let begun = top(&v);
    on(&mut v, 60);
    let far = top(&v);
    assert!(far > begun + 200., "{begun} {far}");
    v.b.app.wheel(0., -1e6, Mods::default());
    v.b.paint();
    on(&mut v, 60);
    assert_eq!(top(&v), 0.);
    v.b.action(order(AloudOp::Go(false)));
    assert!(top(&v) > far);
}
#[test]
fn what_comes_out_of_a_broken_process() {
    let h = Shared::default();
    listen(&[b'x'; 100_000][..], &h, &|| {});
    assert!(lock(&h).gone && lock(&h).news.is_empty());
    let h = Shared::default();
    listen("ended\t1\n".repeat(MAX_NEWS * 2).as_bytes(), &h, &|| {});
    assert!(lock(&h).gone && lock(&h).news.len() <= MAX_NEWS + 1);
    let h = Shared::default();
    listen(&b"what\n\xff\xfe\nready\nbro"[..], &h, &|| {});
    assert_eq!(lock(&h).news, [Said::Ready]);
}
/// A word that is on no page is not looked for in all of them again and again.
#[test]
fn a_word_without_a_place() {
    let n = std::env::var("PAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let page = format!("<w:p><w:pPr><w:pageBreakBefore/></w:pPr></w:p>{}", p("es-ES", "Una línea.").repeat(45));
    let mut v = Voiced::new(&page.repeat(n));
    v.begin();
    let t = testdir::CpuTimer::start();
    let Some(View::Word(w)) = v.b.app.tabs.iter_mut().next().map(|p| &mut p.view) else { unreachable!() };
    let at = |i| document::edit::TextPos { p: 3_000_000_000, i };
    for i in 0..5000 {
        w.say_word(Some((at(i), at(i + 1))), false);
    }
    let t = t.elapsed();
    let all = testdir::CpuTimer::start();
    (0..100).for_each(|i| w.say_word(Some((at(i), at(i + 1))), true));
    eprintln!("{n} pages, 5000 words: {t:?}; looking for 100 in all of them: {:?}", all.elapsed());
    assert!(t < Duration::from_millis(500), "{t:?}");
}
/// What fields show is said as it is seen, each one its own.
#[test]
fn fields_as_they_are_seen() {
    let f = |code: &str, s: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>{code}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{s}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let t = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let body = format!("<w:p>{}{}{}{}</w:p><w:p><w:pPr><w:pageBreakBefore/></w:pPr>{}{}{}</w:p>", t("Página "), f("PAGE", "9"), t(" de "), f("NUMPAGES", "9"), t("Y esta es la "), f("PAGE", "9"), t("."));
    let mut v = Voiced::new(&body);
    let o = v.begin();
    assert_eq!(o.iter().map(|o| say(o).1).collect::<Vec<_>>(), ["Página 1 de 2", "Y esta es la 2."]);
}
