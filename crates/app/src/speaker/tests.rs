use super::*;
use std::sync::mpsc::channel;

fn speech(n: u32, text: &str) -> Speech {
    Speech { n, speed: 100, lang: "es-ES".into(), voice: String::new(), text: text.into() }
}
#[test]
fn orders_and_news_go_and_come() {
    let s = Speech { n: 7, speed: 150, lang: "es-ES".into(), voice: "Una Voz".into(), text: "Hola, ¿qué tal? <b>&".into() };
    for o in [Order::Say(s), Order::Stop] {
        let l = o.line();
        assert_eq!(Order::read(l.trim_end_matches('\n')), Some(o));
    }
    let v = Voice { id: "a b".into(), lang: "es".into(), name: "Á".into() };
    for s in [Said::Voice(v), Said::Ready, Said::Missing, Said::Began(1), Said::Word(2, 30), Said::Ended(3), Said::Broken] {
        assert_eq!(Said::read(&s.line()), Some(s));
    }
    for bad in ["", "say", "say\t1\t100\tes", "say\tx\t100\t\t\t", "fly"] {
        assert_eq!(Order::read(bad), None);
    }
    for bad in ["", "word\t1", "word\t1\t-3", "voice\ta", "what"] {
        assert_eq!(Said::read(bad), None);
    }
}
/// A text cannot give orders of its own.
#[test]
fn a_text_is_one_field() {
    let l = Order::Say(Speech { voice: "a\tb".into(), ..speech(1, "uno\nstop\r\nsay\t2\u{85}\u{2028}x\0") }).line();
    assert_eq!(l.matches('\n').count(), 1);
    let Some(Order::Say(s)) = Order::read(l.trim_end_matches('\n')) else { panic!() };
    assert_eq!((s.voice.as_str(), s.text.as_str()), ("a b", "uno stop  say 2  x "));
    // Nor the name of a language.
    let Some(Order::Say(s)) = Order::read("say\t1\t100\tes ES;x\t\thola") else { panic!() };
    assert_eq!(s.lang, "esESx");
}
#[test]
fn languages_that_a_voice_speaks() {
    assert!(speaks("es-ES", "es-MX") && speaks("cmn", "zh-CN") && speaks("nb-NO", "no") && speaks("EN-gb", "en"));
    let v = ["es-MX", "es-ES", "en"].map(|l| Voice { lang: l.into(), ..Default::default() });
    assert_eq!(["es-ES", "es-AR", "en-US", "fr", ""].map(|l| for_language(v.iter(), l).map(|v| v.lang.as_str())), [Some("es-ES"), Some("es-MX"), Some("en"), None, None]);
    assert!(!speaks("es", "eu") && !speaks("", "") && !speaks("en", ""));
}
#[test]
fn places_in_utf16() {
    let s = "a😀ñ b";
    let v: Vec<usize> = (0..8).map(|i| from_utf16(s, i)).collect();
    assert_eq!(v, [0, 1, 1, 5, 7, 8, 9, 9]);
}
/// What it says until its orders end.
fn said<E: Engine>(orders: &[Order], most: usize) -> Vec<Said> {
    struct Few(Vec<u8>, usize);
    impl Write for Few {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.0.iter().filter(|x| **x == b'\n').count() >= self.1 {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            self.0.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (tx, rx) = channel();
    orders.iter().for_each(|o| tx.send(o.clone()).unwrap());
    let mut out = Few(vec![], most);
    let _ = run::<E>(&rx, &mut out);
    String::from_utf8(out.0).unwrap().lines().map(|l| Said::read(l).unwrap()).collect()
}
#[test]
fn it_goes_through_the_words() {
    let quick = |n, s: &str| Order::Say(Speech { speed: 400, ..speech(n, s) });
    let v = said::<Silent>(&[quick(1, "nunca"), Order::Stop, quick(2, "a ñ b"), quick(3, "c")], 11);
    let after: Vec<Said> = v.into_iter().skip_while(|s| *s != Said::Ready).skip(1).collect();
    assert_eq!(after, [Said::Began(2), Said::Word(2, 0), Said::Word(2, 2), Said::Word(2, 5), Said::Ended(2), Said::Began(3)]);
}
struct Mute;
impl Engine for Mute {
    fn open() -> Result<(Mute, Vec<Voice>), String> {
        Ok((Mute, vec![]))
    }
    fn say(&mut self, _: &Speech) -> Result<(), String> {
        Ok(())
    }
    fn stop(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn next(&mut self, _: Duration) -> Result<Next, String> {
        Ok(Next::Nothing)
    }
}
#[test]
fn without_voices_nothing_can_be_read() {
    assert_eq!(said::<Mute>(&[], 9), [Said::Missing]);
}

#[cfg(all(unix, not(target_os = "macos")))]
mod service {
    use super::super::system::System;
    use super::*;
    use std::io::BufReader;
    use std::os::unix::net::UnixStream;

    /// A service that is not one: to each order that comes, what a function answers.
    fn service(mut f: impl FnMut(&str) -> String + Send + 'static) -> (UnixStream, std::thread::JoinHandle<Vec<String>>) {
        let (a, mut b) = UnixStream::pair().unwrap();
        let t = std::thread::spawn(move || {
            let mut all = vec![];
            for l in BufReader::new(b.try_clone().unwrap()).lines() {
                let Ok(l) = l else { break };
                let r = f(&l);
                all.push(l);
                if b.write_all(r.as_bytes()).is_err() {
                    break;
                }
            }
            all
        });
        (a, t)
    }
    fn usual() -> impl FnMut(&str) -> String + Send {
        let (mut data, mut n) = (false, 20);
        move |l| {
            if data {
                data = l != ".";
                if data {
                    return String::new();
                }
                n += 1;
                // The news of a phrase, cut among the answers.
                return format!("225-{n}\r\n225 OK MESSAGE QUEUED\r\n701-{n}\r\n701-3\r\n701 BEGIN\r\n700-{n}\r\n700-3\r\n700-0\r\n700 INDEX MARK\r\n700-{n}\r\n700-3\r\n700-99999999999999999999999\r\n700 INDEX MARK\r\n");
            }
            match l.split(' ').next().unwrap() {
                "LIST" => "249-Spanish_(Spain)\tes\tnone\r\n249-Spanish_(Spain)+Andy\tes\tAndy\r\n249-English\ten-GB\tnone\r\n249 OK VOICE LIST SENT\r\n".into(),
                "SPEAK" => {
                    data = true;
                    "230 OK RECEIVING DATA\r\n".into()
                }
                "CANCEL" => format!("703-{n}\r\n703-3\r\n210 OK CANCELED\r\n"),
                _ if l.contains("LANGUAGE xx") => "513 ERR UNKNOWN LANGUAGE\r\n".into(),
                _ => "208 OK\r\n".into(),
            }
        }
    }
    #[test]
    fn it_speaks_its_protocol() {
        let (s, t) = service(usual());
        let (mut e, v) = System::new(s).unwrap();
        let names: Vec<_> = v.iter().map(|v| (v.id.as_str(), v.lang.as_str(), v.name.as_str())).collect();
        assert_eq!(names, [("Spanish_(Spain)", "es", "Spanish (Spain)"), ("English", "en-GB", "English")]);
        e.say(&speech(1, "Uno <mark name=\"9\"/> & «ñ»")).unwrap();
        let wait = Duration::from_secs(20);
        assert_eq!(e.next(wait), Ok(Next::Began(1)));
        assert_eq!(e.next(wait), Ok(Next::Word(1, 0)));
        // With the voice of the one before, the language alone would not change it.
        e.say(&Speech { voice: "English".into(), lang: "en".into(), speed: 200, ..speech(2, "Two") }).unwrap();
        e.say(&Speech { voice: "nobody\r\nQUIT".into(), ..speech(3, ".") }).unwrap();
        e.say(&Speech { lang: "xx".into(), ..speech(4, "a") }).unwrap();
        e.stop().unwrap();
        // Of what was cut, nothing more is heard.
        assert_eq!(e.next(Duration::from_millis(50)), Ok(Next::Nothing));
        drop(e);
        let all = t.join().unwrap();
        let from = all.iter().position(|l| l == "LIST SYNTHESIS_VOICES").unwrap() + 1;
        assert_eq!(all[from..], [
            "SET self LANGUAGE es-ES", "SET self RATE 0", "SPEAK",
            "<speak><mark name=\"0\"/>Uno <mark name=\"4\"/>&lt;mark <mark name=\"10\"/>name=&quot;9&quot;/&gt; <mark name=\"21\"/>&amp; <mark name=\"23\"/>«ñ»</speak>", ".",
            "SET self LANGUAGE en", "SET self RATE 70", "SET self SYNTHESIS_VOICE English", "SPEAK", "<speak><mark name=\"0\"/>Two</speak>", ".",
            "SET self LANGUAGE es-ES", "SET self RATE 0", "SET self SYNTHESIS_VOICE Spanish_(Spain)", "SPEAK", "<speak><mark name=\"0\"/>.</speak>", ".",
            "SET self LANGUAGE xx", "SPEAK", "<speak><mark name=\"0\"/>a</speak>", ".",
            "CANCEL self",
        ]);
    }
    #[test]
    fn one_that_goes_wrong_is_an_error() {
        let fails = |f: fn(&str) -> String| {
            let (s, t) = service(f);
            let r = System::new(s).map(|_| ());
            drop(t);
            r.unwrap_err()
        };
        assert!(fails(|_| "300 ERR INTERNAL\r\n".into()).contains("300"));
        assert_eq!(fails(|_| "ñandú\r\n".into()), "that is no answer");
        assert_eq!(fails(|_| "7\r\n8\r\n".into()), "that is no answer");
        assert_eq!(fails(|_| "x".repeat(100_000)), "a line without an end");
        let (s, t) = UnixStream::pair().unwrap();
        drop(t);
        assert!(System::new(s).is_err());
    }
}
