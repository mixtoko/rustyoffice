//! Messages to the server for agents, in the same process and with a folder of documents.
use std::path::Path;

const MODERN: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;
pub const WORDS: &[&str] = &["path", "range", "sheet", "from", "row", "max_chars", "max_cells", "limit", "regex", "A1", "A1:XFD1048576", "B2:A1", "1:1", "Sheet1!A1", "..", "../", "/", "below", ".hidden", "0", "-1", "1", "9223372036854775807", "1e308", "null", "true", "{}", "[]", "\\u0000", "\\ud83d", "(a+)+$", ".*", "\\\\b", "tools/call", "notifications/cancelled"];

pub fn seeds() -> Vec<Vec<u8>> {
    let hello = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}}"#;
    let call = |tool: &str, arguments: &str| format!("{hello}\n{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{arguments}}}}}");
    let mut v = vec![
        format!("{hello}\n{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}\n{{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"tools/list\"}}\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}}"),
        format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"server/discover\",\"params\":{{{MODERN}}}}}\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{{\"name\":\"list_files\",\"arguments\":{{\"path\":\"below\",\"subfolders\":true,\"limit\":3}},{MODERN}}}}}"),
        call("list_files", "{}"),
        call("read_text", r#"{"path":"a.md","from":2,"row":1,"max_chars":500}"#),
        call("read_cells", r#"{"path":"a.csv","range":"A1:B2","max_cells":2}"#),
        call("read_slides", r#"{"path":"a.pptx","from":1,"count":1}"#),
        call("search", r#"{"path":"a.md","text":"o+","regex":true,"limit":2}"#),
        call("search", r#"{"path":"below/../a.csv","text":"X","match_case":true,"whole_word":true}"#),
        call("search", r#"{"path":"a.pptx","text":"e"}"#),
    ];
    v.extend(["a.md", "a.csv", "a.pptx", "../a.md"].map(|f| call("inspect", &format!("{{\"path\":\"{f}\"}}"))));
    v.into_iter().map(String::into_bytes).collect()
}

pub fn run(b: &[u8], home: &Path) -> bool {
    let d = home.join("documents");
    if !d.exists() {
        let made = std::fs::create_dir_all(d.join("below")).is_ok()
            && std::fs::write(d.join("a.md"), "# One\n\nTwo **words** ñ.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- x\n- y\n").is_ok()
            && std::fs::write(d.join("a.csv"), "a,b\n1,2.5\nx,\n").is_ok()
            && crate::seeds::slides().into_iter().find(|b| b.starts_with(b"PK")).is_some_and(|b| std::fs::write(d.join("a.pptx"), b).is_ok());
        assert!(made, "the documents of the folder");
    }
    rustyoffice::mcp::attend(&d, b)
}
