//! Answers about the versions there are, as GitHub writes them.

pub const WORDS: &[&str] = &["tag_name", "draft", "prerelease", "body", "true", "false", "null", "v1.0.0", "v0.14.1-beta", "v1.0.0-rc.1", "v999999.0.0", "v1.0.0-beta/../..", "-beta", "-rc.1", "### Please update", "### Downloads", "\\n", "\\u202e", "\\ud83d", "[a](b)", "**", "{", "}", "[", "]", "\"", "-1", "1e999"];

pub fn seeds() -> Vec<Vec<u8>> {
    let one = |tag: &str, pre: bool, body: &str| format!(r#"{{"url":"https://api.github.com/x","id":1,"tag_name":"{tag}","name":"x","draft":false,"prerelease":{pre},"created_at":"2026-12-27T10:00:00Z","assets":[{{"name":"SHA256SUMS","size":1234,"browser_download_url":"https://github.com/x"}}],"body":"{body}"}}"#);
    let body = "Whole **jobs**, [done](https://example.org) as people do them.\\r\\n\\r\\n### New\\n- `a` b\\n- c\\n\\n### Please update if you use any of these\\n- d\\n\\n### Downloads\\n| a | b |\\n|---|---|";
    let list = |v: &[String]| format!("[{}]", v.join(",")).into_bytes();
    vec![
        list(&[]),
        list(&[one("v1.0.0", false, body)]),
        list(&[one("v1.1.0-alpha", true, body), one("v1.0.0", false, "One line."), one("v0.14.1-beta", true, ""), one("nightly", true, "x")]),
    ]
}
