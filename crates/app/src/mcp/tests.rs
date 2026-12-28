use super::*;

fn ask(s: &Server, m: &str) -> Option<Json> {
    match s.read(m.as_bytes()) {
        Step::Nothing => None,
        Step::Answer(v) => Some(v),
        Step::Work(c) => s.work(*c),
    }
}
fn code(v: Option<Json>) -> Option<i64> {
    v?.get("error").get("code").int()
}
const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

#[test]
fn both_ways_of_speaking() {
    let s = Server::default();
    // Nothing has been agreed yet.
    assert_eq!(code(ask(&s, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)), Some(WRONG_PARAMS));
    let v = ask(&s, &format!(r#"{{"jsonrpc":"2.0","id":"a","method":"server/discover","params":{{{META}}}}}"#)).unwrap();
    let r = v.get("result");
    assert_eq!((v.get("id").str(), r.get("resultType").str(), r.get("supportedVersions").text()), (Some("a"), Some("complete"), format!("[\"{MODERN}\"]")));
    assert!(r.get("ttlMs").int().is_some() && r.get("_meta").get("io.modelcontextprotocol/serverInfo").get("name").str() == Some("rustyoffice"));
    let v = ask(&s, &META.replace("2026-07-28", "2099-01-01").replace(r#""_meta""#, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta""#).as_str().to_owned().add("}}")).unwrap();
    assert_eq!((v.get("error").get("code").int(), v.get("error").get("data").get("requested").str()), (Some(NO_VERSION), Some("2099-01-01")));
    assert_eq!(code(ask(&s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#)), Some(WRONG_PARAMS));
    assert_eq!(code(ask(&s, &format!(r#"{{"jsonrpc":"2.0","id":3,"method":"ping","params":{{{META}}}}}"#))), Some(NO_METHOD));
    for (asked, given) in [("2024-11-05", "2024-11-05"), ("2025-06-18", "2025-06-18"), ("2025-03-26", "2025-11-25"), ("1", "2025-11-25"), ("2025-11-25", "2025-11-25")] {
        let v = ask(&s, &format!(r#"{{"jsonrpc":"2.0","id":0,"method":"initialize","params":{{"protocolVersion":"{asked}","capabilities":{{}}}}}}"#)).unwrap();
        assert_eq!(v.get("result").get("protocolVersion").str(), Some(given));
        assert!(v.get("result").get("resultType").is_null());
    }
    assert_eq!(ask(&s, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), None);
    assert_eq!(ask(&s, r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#).unwrap().text(), r#"{"jsonrpc":"2.0","id":4,"result":{}}"#);
    let v = ask(&s, r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#).unwrap();
    assert_eq!(v.get("result").get("tools").list().unwrap().len(), tools::TOOLS.len());
    assert_eq!(code(ask(&s, r#"{"jsonrpc":"2.0","id":6,"method":"server/discover"}"#)), Some(NO_METHOD));
}
use std::ops::Add;

#[test]
fn a_broken_message_gets_an_answer_and_no_more() {
    let s = Server::default();
    let deep = "[".repeat(100_000);
    for (m, c) in [("{", NOT_JSON), ("hello", NOT_JSON), (&deep, NOT_JSON), ("[]", NOT_REQUEST), ("1", NOT_REQUEST), ("{}", NOT_REQUEST), (r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, NOT_REQUEST), (r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#, NOT_REQUEST), (r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, NOT_REQUEST), (r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#, NOT_REQUEST)] {
        let v = ask(&s, m).unwrap();
        assert_eq!((v.get("error").get("code").int(), v.get("id").clone()), (Some(c), Json::Null), "{}", &m[..m.len().min(60)]);
    }
    assert!(matches!(s.read(b"\xff\xfe"), Step::Answer(_)));
    for m in ["", "  ", r#"{"jsonrpc":"2.0","id":1,"result":{}}"#, r#"{"jsonrpc":"2.0","method":"nothing"}"#, r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#] {
        assert_eq!(ask(&s, m), None, "{m}");
    }
}

#[test]
fn without_folders_it_says_how_to_give_them() {
    let s = Server::default();
    let v = ask(&s, &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"list_files",{META}}}}}"#)).unwrap();
    assert_eq!(v.get("result").get("isError").bool(), Some(true));
    assert!(v.text().contains("--folder"));
    assert_eq!(code(ask(&s, &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"rm",{META}}}}}"#))), Some(WRONG_PARAMS));
}

#[test]
fn lines() {
    let mut b = vec![];
    let long = [&b"x".repeat(LONGEST + 1)[..], b"\nnext\n\nlast without end"].concat();
    let mut r = std::io::BufReader::with_capacity(1000, &long[..]);
    assert!(matches!(line(&mut r, &mut b).unwrap(), Some(Err(o)) if o.read().is_none()));
    assert_eq!((line(&mut r, &mut b).unwrap(), &b[..]), (Some(Ok(())), &b"next"[..]));
    assert_eq!((line(&mut r, &mut b).unwrap(), &b[..]), (Some(Ok(())), &b""[..]));
    assert_eq!(line(&mut r, &mut b).unwrap(), None);
}

#[test]
fn one_too_long_is_answered_by_its_name() {
    let big = "x \\\" }]".repeat(LONGEST / 7 + 1);
    let answer = |s: &Server, m: &str| {
        assert!(m.len() > LONGEST);
        let (m, mut b) = (format!("{m}\n"), vec![]);
        let Some(Err(o)) = line(&mut std::io::BufReader::with_capacity(1000, m.as_bytes()), &mut b).unwrap() else { panic!() };
        assert!(b.len() <= LONGEST);
        let Step::Answer(v) = s.too_long(&o) else { panic!() };
        assert_eq!(v.get("error").get("code").int(), Some(NOT_REQUEST));
        match &v {
            Json::Object(v) => v.iter().find(|x| x.0 == "id").map(|x| x.1.text()),
            _ => None,
        }
    };
    let s = Server::default();
    let params = format!(r#"{{"a":[1,{{"id":9,"b":"{big}"}}],"id":8}}"#);
    // The name goes before or after what is long.
    for (id, said) in [("7", "7"), (r#""a\"b""#, r#""a\"b""#)] {
        assert_eq!(answer(&s, &format!(r#"{{"jsonrpc":"2.0", "id": {id}, "method":"tools/call","params":{params}}}"#)).as_deref(), Some(said));
        assert_eq!(answer(&s, &format!(r#"{{"method":"tools/call","params": {params},"jsonrpc":"2.0","id":{id} }}"#)).as_deref(), Some(said));
    }
    // What is no request, and what cannot be known whose it is.
    let unknown = [
        format!(r#"{{"jsonrpc":"2.0","method":"x","params":{params}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"x","params":{params}"#),
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"x","params":{params}}}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":1.5,"method":"x","params":{params}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"x","other":"{big}"}}"#),
        format!(r#"[{{"jsonrpc":"2.0","id":1,"method":"x","params":{params}}}]"#),
        "[".repeat(LONGEST + 1),
        "\"".repeat(LONGEST + 1),
    ];
    for m in &unknown {
        assert_eq!(answer(&s, m), None, "{}", &m[..60]);
    }
    // As it is said by those that began with `initialize`.
    ask(&s, r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    assert_eq!(answer(&s, &unknown[1]).as_deref(), Some("null"));
}

#[test]
fn what_it_is_started_with() {
    let o = |v: &[&str]| options(&v.iter().map(OsString::from).collect::<Vec<_>>());
    assert_eq!(o(&["--folder", "a", "--read-only", "--folder=b c"]), Ok((vec!["a".into(), "b c".into()], true)));
    assert_eq!(o(&[]), Ok((vec![], false)));
    for v in [&["--folder"][..], &["--folder", ""], &["--folder="], &["--readonly"], &["x"]] {
        assert!(o(v).is_err(), "{v:?}");
    }
    assert_eq!(date(SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_367_400)), "2026-12-27T10:30:00Z");
}

/// One waits for another that changes the same file, and not for ever.
#[test]
fn each_file_has_its_turn() {
    let s = Server::default();
    let off = AtomicBool::new(false);
    let one = s.placing("/a/B.md", &off).ok().unwrap();
    assert!(s.placing("/a/c.md", &off).is_ok());
    assert!(matches!(s.placing("/a/b.md", &off), Err(Fail::Said(e)) if e.contains("Try again")));
    std::thread::scope(|t| {
        let two = t.spawn(|| s.placing("/a/B.md", &off).is_ok());
        std::thread::sleep(Duration::from_millis(50));
        drop(one);
        assert!(two.join().unwrap());
    });
    off.store(true, SeqCst);
    assert!(matches!(s.placing("/a/B.md", &off), Err(Fail::Stopped)));
}
