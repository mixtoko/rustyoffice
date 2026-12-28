//! Answers about the versions there are, as GitHub writes them, the list of what a version has, and what
//! is inside its package.

pub const WORDS: &[&str] = &["tag_name", "draft", "prerelease", "body", "true", "false", "null", "v1.0.0", "v0.14.1-beta", "v1.0.0-rc.1", "v999999.0.0", "v1.0.0-beta/../..", "-beta", "-rc.1", "ro-1.tar.gz", "ro-1/", "../", "ustar  \0", "size", "SHA256SUMS", "SHA256SUMS.sig", "### Please update", "### Downloads", "\\n", "\\u202e", "\\ud83d", "[a](b)", "**", "{", "}", "[", "]", "\"", "-1", "1e999"];

pub fn seeds() -> Vec<Vec<u8>> {
    let one = |tag: &str, pre: bool, body: &str| format!(r#"{{"url":"https://api.github.com/x","id":1,"tag_name":"{tag}","name":"x","draft":false,"prerelease":{pre},"created_at":"2026-12-27T10:00:00Z","assets":[{{"name":"SHA256SUMS","size":1234}},{{"name":"SHA256SUMS.sig","size":70}},{{"name":"ro-1.0.0.tar.gz","size":25000000}}],"body":"{body}"}}"#);
    let body = "Whole **jobs**, [done](https://example.org) as people do them.\\r\\n\\r\\n### New\\n- `a` b\\n- c\\n\\n### Please update if you use any of these\\n- d\\n\\n### Downloads\\n| a | b |\\n|---|---|";
    let list = |v: &[String]| format!("[{}]", v.join(",")).into_bytes();
    vec![
        list(&[]),
        list(&[one("v1.0.0", false, body)]),
        [entry("ro-1/", b'5', b""), entry("ro-1/bin/a", b'0', b"abc"), entry("ro-1/bin/b", b'2', b""), vec![0; 1024]].concat(),
        format!("{0}  ro-1.tar.gz\n{0} *b.exe\n", "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d").into_bytes(),
        list(&[one("v1.1.0-alpha", true, body), one("v1.0.0", false, "One line."), one("v0.14.1-beta", true, ""), one("nightly", true, "x")]),
    ]
}

/// A file or folder of a .tar.
fn entry(name: &str, kind: u8, b: &[u8]) -> Vec<u8> {
    let mut h = vec![0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..107].copy_from_slice(b"0000755");
    h[124..135].copy_from_slice(format!("{:011o}", b.len()).as_bytes());
    h[148..156].fill(b' ');
    h[156] = kind;
    let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
    h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
    h.extend_from_slice(b);
    h.resize(h.len().next_multiple_of(512), 0);
    h
}
