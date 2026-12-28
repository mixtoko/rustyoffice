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
    let edit = |tool: &str, name: &str, edits: &str| call(tool, &format!(r#"{{"path":"{name}","revision":"{}","edits":[{edits}]}}"#, documents().iter().find(|d| d.0 == name).map_or(String::new(), |d| rustyoffice::mcp::revision(&d.1))));
    let text = r##"{"action":"insert_text","text":"# A\n\n- b\n","after":"p3"},{"action":"insert_table","rows":[["a","b"],[1,null]]},{"action":"insert_contents"},{"action":"set_text","id":"p3","text":"x"},{"action":"replace_text","find":"o","replace":"0"}"##;
    let more = r##"{"action":"delete_paragraphs","id":"p3"},{"action":"format_text","id":"p8","bold":true,"color":"#C00000"},{"action":"format_paragraphs","id":"p8","style":"Heading 1","list":"bullets"},{"action":"insert_chart","kind":"pie","data":[["","a"],["b",1]]},{"action":"add_comment","id":"p8","text":"c"},{"action":"set_footer","left":"{page}"}"##;
    let cells = r##"{"action":"set_cells","cell":"C1","rows":[["=A1*2",1,"2026-01-01"]]},{"action":"fill","range":"C1:C5"},{"action":"sort","range":"A1:C2","by":[{"column":"B"}]},{"action":"insert_rows","at":1},{"action":"add_sheet","name":"x"},{"action":"delete_columns","column":"A"},{"action":"merge_cells","range":"A1:B2"}"##;
    let slides = r##"{"action":"add_slide","title":"t","text":"a\n  b"},{"action":"insert_table","slide":1,"rows":[["a"]]},{"action":"insert_text_box","slide":1,"text":"x","box":[0,0,100,50]},{"action":"duplicate_slide","slide":1},{"action":"move_slide","slide":1,"to":2},{"action":"delete_slide","slide":1}"##;
    v.extend([edit("edit_text", "a.md", text), edit("edit_text", "a.docx", more), edit("edit_cells", "a.csv", cells), edit("edit_slides", "a.pptx", slides)]);
    v.push(call("create_document", r##"{"output":"new.pptx","text":"# A\n- b\nNotes: c\n# D"}"##));
    v.push(call("create_document", r#"{"output":"new.xlsx","text":"a,=1+1\n\"b\"\"\",3"}"#));
    v.into_iter().map(String::into_bytes).collect()
}

/// Those of the folder, always the same, for their revision goes in what is asked.
fn documents() -> Vec<(&'static str, Vec<u8>)> {
    let zip = |v: Vec<Vec<u8>>| v.into_iter().find(|b| b.starts_with(b"PK")).unwrap_or_default();
    vec![("a.md", "# One\n\nTwo **words** ñ.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- x\n- y\n".into()), ("a.csv", "a,b\n1,2.5\nx,\n".into()), ("a.pptx", zip(crate::seeds::slides())), ("a.docx", document::plain::to_docx(b"# One\n\nTwo\n", document::plain::Format::Markdown).map(|d| d.0).unwrap_or_default())]
}

pub fn run(b: &[u8], home: &Path) -> bool {
    let d = home.join("documents");
    if !d.exists() {
        let made = std::fs::create_dir_all(d.join("below")).is_ok() && documents().iter().all(|(n, b)| std::fs::write(d.join(n), b).is_ok());
        assert!(made, "the documents of the folder");
    }
    rustyoffice::mcp::attend(&d, b)
}
