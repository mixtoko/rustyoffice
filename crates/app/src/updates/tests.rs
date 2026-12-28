use super::*;
use ::spellcheck::install::Failed;

const T: u64 = 1_800_000_000;
fn v(s: &str) -> Version {
    Version::own(s).unwrap()
}
fn answer(tag: &str, body: &str) -> Asked {
    Ok(format!(r#"[{{"tag_name":"v{tag}","draft":false,"prerelease":true,"body":"{body}"}}]"#).into_bytes())
}
fn never() -> Asked {
    panic!("nobody is asked")
}
struct Place(testdir::TempDir);
impl Place {
    fn new(n: &str) -> Place {
        Place(testdir::TempDir::new(n))
    }
    fn weekly(&self, own: &str, now: u64, ask: impl FnOnce() -> Asked) -> Option<String> {
        Memory::read(&self.0.join("versiones")).weekly(&v(own), now, ask).map(|f| f.version.to_string())
    }
}

#[test]
fn once_a_week() {
    let p = Place::new("versions-week");
    assert_eq!(p.weekly("0.1.0-beta", T, || answer("0.2.0-beta", "a")).as_deref(), Some("0.2.0-beta"));
    // It is said again, without asking, until it is installed.
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK - 1, never).as_deref(), Some("0.2.0-beta"));
    assert_eq!(p.weekly("0.2.0-beta", T + 1, never), None);
    assert_eq!(p.weekly("0.1.0", T + 1, never), None, "a finished one does not go to a beta");
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK, || answer("0.1.0-beta", "a")), None);
    // The clock went back.
    assert_eq!(p.weekly("0.1.0-beta", T, || answer("0.3.0-beta", "a")).as_deref(), Some("0.3.0-beta"));
}
#[test]
fn what_fails_is_not_repeated() {
    let p = Place::new("versions-fail");
    // Refused, slow, cut, or something else.
    for (i, a) in [Err(Failed::from("la descarga tardó demasiado o se quedó parada")), Ok(b"[{\"tag_name\":\"v9.0.0\",".to_vec()), Ok(b"<html>".to_vec())].into_iter().enumerate() {
        let t = T + i as u64 * WEEK;
        assert_eq!(p.weekly("0.1.0", t, || a), None);
        assert_eq!(p.weekly("0.1.0", t + WEEK - 1, never), None);
    }
    // Without a connection, the next day.
    let t = T + 9 * WEEK;
    assert_eq!(p.weekly("0.1.0-beta", t, || Err(Failed { unreached: true, text: "x".into() })), None);
    assert_eq!(p.weekly("0.1.0-beta", t + DAY - 1, never), None);
    assert_eq!(p.weekly("0.1.0-beta", t + DAY, || answer("0.2.0-beta", "")).as_deref(), Some("0.2.0-beta"));
    // Where nothing can be written, it would be asked every time: it is not.
    let f = p.0.join("versiones");
    let mut m = Memory::read(&f.join("inside-a-file"));
    assert_eq!(m.weekly(&v("0.1.0"), T, never), None);
}
#[test]
fn skipped_and_later() {
    let p = Place::new("versions-skip");
    settings::HERE.set(Some(p.0.to_path_buf()));
    let found = |t, a: &'static str| p.weekly("0.1.0-beta", t, move || answer(a, "a"));
    assert!(found(T, "0.2.0-beta").is_some());
    later();
    assert_eq!(p.weekly("0.1.0-beta", T + 1, never), None);
    assert!(found(T + WEEK, "0.2.0-beta").is_some());
    skip(&v("0.2.0-beta"));
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK + 1, never), None);
    assert_eq!(found(T + 2 * WEEK, "0.2.0-beta"), None);
    assert_eq!(found(T + 3 * WEEK, "0.2.1-beta").as_deref(), Some("0.2.1-beta"), "the next one is");
    settings::HERE.set(None);
}
#[test]
fn by_hand_it_is_always_said() {
    let p = Place::new("versions-hand");
    let mut m = Memory::read(&p.0.join("versiones"));
    m.kept.set(SKIPPED, "0.2.0-beta");
    let own = v("0.1.0-beta");
    let f = m.by_hand(&own, T, || answer("0.2.0-beta", "### Please update\\n- One\\n- Two = 2")).unwrap().unwrap();
    assert_eq!((f.version.to_string().as_str(), f.urgent, f.news.as_slice()), ("0.2.0-beta", true, ["One".to_string(), "Two = 2".into()].as_slice()));
    assert_eq!(Memory::read(&m.path).found(), Some(f));
    assert_eq!(m.by_hand(&own, T, || answer("0.1.0-beta", "")), Ok(None));
    assert_eq!(m.by_hand(&own, T, || Err(Failed { unreached: true, text: "x".into() })), Err("No hay conexión con GitHub".into()));
    assert_eq!(m.by_hand(&own, T, || Err("cancelado".into())), Err("cancelado".into()));
}
#[test]
fn until_it_is_answered_there_is_no_question() {
    let mut a = Settings::default();
    assert_eq!(choice(&a), None);
    a.set(KEY, "no");
    assert_eq!(choice(&a), Some(false));
    a.set(KEY, "si");
    assert_eq!(choice(&a), Some(true));
    // And the tests do not reach the network.
    assert_eq!(at_start(), Start::Nothing);
    assert_eq!(weekly(), None);
    assert_eq!(by_hand(&AtomicBool::new(false)), Err(crate::outside::SHUT.into()));
}
