//! What can be done in one of the calls that change a document: the names, what is said of each to a model, and
//! what each one needs and takes.
use super::json::{object, Json};

pub struct Action {
    pub name: &'static str,
    about: &'static str,
    needs: &'static [&'static str],
    takes: &'static [&'static str],
}
/// Those of a kind of document, with their properties in JSON Schema: the same name is the same thing in all.
pub struct Set {
    actions: &'static [Action],
    properties: &'static str,
}
const fn a(name: &'static str, about: &'static str, needs: &'static [&'static str], takes: &'static [&'static str]) -> Action {
    Action { name, about, needs, takes }
}
/// Orders in a call.
const MOST: i64 = 500;

pub static TEXT: Set = Set {
    actions: &[
        a("insert_text", "puts new paragraphs, written in Markdown (headings, lists, tables, bold, italics, links)", &["text"], &["after", "before"]),
        a("set_text", "changes the whole text of a paragraph or of a cell, keeping its format; a line break stays inside the paragraph", &["id", "text"], &[]),
        a("replace_text", "replaces a text wherever it is, or only in the paragraph id", &["find", "replace"], &["id", "match_case", "whole_word", "regex"]),
        a("delete_paragraphs", "deletes from paragraph id to paragraph to, both included", &["id"], &["to"]),
        a("format_text", "format of the letters, from paragraph id to paragraph to, or only of the words find inside id", &["id"], &["to", "find", "bold", "italic", "underline", "strike", "size", "font", "color", "highlight"]),
        a("format_paragraphs", "style by its name (Heading 1, Title, Quote, or one of the document), alignment, list and spaces", &["id"], &["to", "style", "align", "list", "line_spacing", "space_before", "space_after", "page_break_before", "keep_with_next"]),
        a("insert_table", "a new table with these cells; the first row is its header unless header is false", &["rows"], &["after", "before", "header"]),
        a("insert_rows", "new rows in the table of the cell id, under it or over it (where)", &["id"], &["count", "where"]),
        a("insert_columns", "new columns in the table of the cell id, after it or before it (where)", &["id"], &["count", "where"]),
        a("delete_row", "the row of the cell id", &["id"], &[]),
        a("delete_column", "the column of the cell id", &["id"], &[]),
        a("delete_table", "the table of the cell id", &["id"], &[]),
        a("insert_image", "a picture from a file of the allowed folders, in a paragraph of its own", &["image"], &["after", "before", "width", "description"]),
        a("insert_chart", "a chart from data, in a paragraph of its own", &["kind", "data"], &["after", "before", "title", "description"]),
        a("insert_page_break", "what follows begins in another page", &[], &["after", "before"]),
        a("insert_contents", "a table of contents of the headings, or updates the one there is. Put it the last one: it has the page numbers. Give title in the language of the document", &[], &["after", "before", "title"]),
        a("insert_footnote", "a footnote at the end of paragraph id, or after the words find", &["id", "text"], &["find"]),
        a("add_comment", "a comment on paragraph id, or only on the words find", &["id", "text"], &["find"]),
        a("reply_comment", "an answer to a comment, by its number in read_text", &["comment", "text"], &[]),
        a("resolve_comment", "marks a comment as resolved", &["comment"], &[]),
        a("set_header", "the header of all the pages; {page} and {pages} are the page number and how many there are. If there is one with pictures, tables or fields, it is only replaced with overwrite", &[], &["left", "center", "right", "overwrite"]),
        a("set_footer", "the same with the footer", &[], &["left", "center", "right", "overwrite"]),
        a("set_page", "paper and orientation", &[], &["paper", "landscape"]),
    ],
    properties: r##""id":{"type":"string","description":"Paragraph, or first paragraph of a cell, as read_text gives it: p12."},"to":{"type":"string","description":"Last paragraph. Default, the same."},"after":{"type":"string","description":"Paragraph after which it goes. Without after or before, at the end of the document."},"before":{"type":"string","description":"Paragraph before which it goes."},"text":{"type":"string"},"find":{"type":"string"},"replace":{"type":"string"},"match_case":{"type":"boolean"},"whole_word":{"type":"boolean"},"regex":{"type":"boolean","description":"find is a regular expression, and $1 in replace is its first group."},"bold":{"type":"boolean"},"italic":{"type":"boolean"},"underline":{"type":"boolean"},"strike":{"type":"boolean"},"size":{"type":"number","minimum":1,"maximum":400,"description":"In points."},"font":{"type":"string"},"color":{"type":"string","description":"#RRGGBB, or auto."},"highlight":{"type":"string","description":"Colour behind the letters: #RRGGBB, or none."},"style":{"type":"string"},"align":{"type":"string","enum":["left","center","right","justify"]},"list":{"type":"string","enum":["bullets","numbers","none"]},"line_spacing":{"type":"number","minimum":0.5,"maximum":10,"description":"Times the usual one."},"space_before":{"type":"number","minimum":0,"maximum":500,"description":"In points."},"space_after":{"type":"number","minimum":0,"maximum":500,"description":"In points."},"page_break_before":{"type":"boolean"},"keep_with_next":{"type":"boolean"},"rows":{"type":"array","minItems":1,"maxItems":500,"items":{"type":"array","minItems":1,"maxItems":63,"items":{"type":["string","number","boolean","null"]}},"description":"Rows of cells."},"header":{"type":"boolean"},"count":{"type":"integer","minimum":1,"maximum":200,"description":"Default 1."},"where":{"type":"string","enum":["before","after"],"description":"Default after."},"image":{"type":"string","description":"Path of a PNG, JPG, GIF, BMP, WebP, TIFF or SVG."},"width":{"type":"number","minimum":5,"maximum":2000,"description":"In points, 72 to an inch. Default, its own, no wider than the text."},"description":{"type":"string","description":"What it shows, for who cannot see it."},"kind":{"type":"string","enum":["column","bar","line","area","pie","doughnut","scatter","radar"]},"data":{"type":"array","minItems":2,"maxItems":2000,"items":{"type":"array","minItems":2,"maxItems":50,"items":{"type":["string","number","null"]}},"description":"Rows: the first one has the names of the series after an empty cell; the others, a category (in scatter, a number) and its values."},"title":{"type":"string"},"comment":{"type":"integer","minimum":1},"left":{"type":"string"},"center":{"type":"string"},"right":{"type":"string"},"overwrite":{"type":"boolean"},"paper":{"type":"string","enum":["A4","A3","A5","Letter","Legal"]},"landscape":{"type":"boolean"}"##,
};

pub static CELLS: Set = Set {
    actions: &[
        a("set_cells", "writes rows of values from cell on, as if they were typed in US English: numbers, texts, dates (2026-03-31), 15%, and formulas with = (English names, commas between arguments). null empties a cell", &["cell", "rows"], &[]),
        a("clear_cells", "empties the cells, and also takes their format away if formats is true", &["range"], &["formats"]),
        a("fill", "copies the first row of the range down to the others (or its first column to the right, with direction), with the formulas adjusted and the series continued", &["range"], &["direction"]),
        a("format_cells", "format of a range", &["range"], &["number_format", "bold", "italic", "underline", "size", "font", "color", "fill", "align", "vertical", "wrap", "borders"]),
        a("size_columns", "width of the columns (A:C), or as wide as what they have if width is not given", &["columns"], &["width"]),
        a("merge_cells", "joins the cells of a range in one; the text of the first one stays", &["range"], &[]),
        a("unmerge_cells", "separates them", &["range"], &[]),
        a("sort", "sorts the rows of a range by some columns; its first row is a header unless header is false", &["range", "by"], &["header"]),
        a("filter", "shows only the rows of a list (range, with its header) whose column has one of these values, or that meet a condition with a number or a text", &["range", "column"], &["values", "condition", "value"]),
        a("clear_filter", "takes the filter away, and all the rows are seen", &[], &[]),
        a("create_table", "makes a table of a range, with its header, banded rows and buttons to filter; its name serves in formulas", &["range"], &["name", "header", "total"]),
        a("insert_chart", "a chart of a range that has the categories in its first column and the names of the series in its first row", &["range", "kind"], &["title"]),
        a("insert_rows", "empty rows before the row at", &["at"], &["count"]),
        a("insert_columns", "empty columns before the column letter column", &["column"], &["count"]),
        a("delete_rows", "rows from the row at", &["at"], &["count"]),
        a("delete_columns", "columns from the column letter column", &["column"], &["count"]),
        a("add_sheet", "a new sheet after the last one", &["name"], &[]),
        a("rename_sheet", "gives sheet another name; the formulas follow it", &["sheet", "name"], &[]),
        a("copy_sheet", "a copy of sheet after it, with that name if it is given", &["sheet"], &["name"]),
        a("move_sheet", "puts sheet at a position, from 1", &["sheet", "at"], &[]),
        a("delete_sheet", "deletes sheet with all that it has", &["sheet"], &[]),
        a("freeze", "keeps in view what is over and to the left of cell; A1, nothing", &["cell"], &[]),
        a("define_name", "gives a name to a range or a formula, for the formulas", &["name", "refers_to"], &[]),
        a("add_comment", "a note in a cell", &["cell", "text"], &[]),
        a("insert_image", "a picture from a file of the allowed folders, with its corner in cell", &["cell", "image"], &["description"]),
    ],
    properties: r##""sheet":{"type":"string","description":"Name of the sheet. Default, the first visible one. It is taken by all the actions on cells."},"cell":{"type":"string","description":"Such as B2."},"range":{"type":"string","description":"Such as A1:F40."},"rows":{"type":"array","minItems":1,"maxItems":5000,"items":{"type":"array","minItems":1,"maxItems":1000,"items":{"type":["string","number","boolean","null"]}}},"formats":{"type":"boolean"},"direction":{"type":"string","enum":["down","right"]},"number_format":{"type":"string","description":"As Excel in English writes it: 0.00, #,##0.00, 0%, yyyy-mm-dd, #,##0.00 [$EUR]."},"bold":{"type":"boolean"},"italic":{"type":"boolean"},"underline":{"type":"boolean"},"size":{"type":"number","minimum":1,"maximum":400,"description":"In points."},"font":{"type":"string"},"color":{"type":"string","description":"Of the letters: #RRGGBB, or auto."},"fill":{"type":"string","description":"Of the cell: #RRGGBB, or none."},"align":{"type":"string","enum":["left","center","right","general"]},"vertical":{"type":"string","enum":["top","middle","bottom"]},"wrap":{"type":"boolean"},"borders":{"type":"string","enum":["all","outline","none"]},"columns":{"type":"string","description":"One (C) or several (A:C)."},"width":{"type":"number","minimum":0,"maximum":255,"description":"In characters, as Excel says it."},"by":{"type":"array","minItems":1,"maxItems":10,"items":{"type":"object","properties":{"column":{"type":"string"},"descending":{"type":"boolean"}},"required":["column"],"additionalProperties":false},"description":"Column letters, the most important first."},"header":{"type":"boolean"},"column":{"type":"string","description":"Letter of the column."},"values":{"type":"array","minItems":1,"maxItems":1000,"items":{"type":"string"},"description":"Texts as they are shown."},"condition":{"type":"string","enum":["equals","not_equals","greater","greater_or_equal","less","less_or_equal"]},"value":{"type":["string","number"]},"name":{"type":"string"},"total":{"type":"boolean","description":"A last row with the sum of the last column."},"kind":{"type":"string","enum":["column","bar","line","area","pie","doughnut","scatter","radar"]},"title":{"type":"string"},"at":{"type":"integer","minimum":1,"maximum":1048576,"description":"Number of the row, or position."},"count":{"type":"integer","minimum":1,"maximum":10000,"description":"Default 1."},"refers_to":{"type":"string","description":"Such as Sheet1!$A$1:$A$9."},"text":{"type":"string"},"image":{"type":"string","description":"Path of a PNG, JPG, GIF, BMP, WebP, TIFF or SVG."},"description":{"type":"string","description":"What it shows, for who cannot see it."}"##,
};

pub static SLIDES: Set = Set {
    actions: &[
        a("add_slide", "a new slide after another one (after, 0 is the beginning; default, the last one), with a layout by its name in inspect, its title, its text and its notes", &[], &["after", "layout", "title", "text", "notes"]),
        a("duplicate_slide", "a copy after it", &["slide"], &[]),
        a("move_slide", "puts it at the position to", &["slide", "to"], &[]),
        a("delete_slide", "deletes it", &["slide"], &[]),
        a("hide_slide", "it is left out of the show, or not with hidden false", &["slide"], &["hidden"]),
        a("set_title", "the title of a slide", &["slide", "text"], &[]),
        a("set_text", "all the text of a shape, by its id in read_slides; without id, the main text of the slide", &["slide", "text"], &["id"]),
        a("replace_text", "replaces a text in all the slides, tables and notes", &["find", "replace"], &["match_case", "whole_word", "regex"]),
        a("set_notes", "the notes of the speaker", &["slide", "text"], &[]),
        a("insert_text_box", "a new box with text", &["slide", "text", "box"], &["size", "bold", "color", "align"]),
        a("insert_image", "a picture from a file of the allowed folders; without box it takes the empty place of the layout, if there is one", &["slide", "image"], &["box", "description"]),
        a("insert_table", "a table with these cells; the first row is its header", &["slide", "rows"], &["box"]),
        a("insert_chart", "a chart from data", &["slide", "kind", "data"], &["box", "title", "description"]),
        a("set_cells", "writes in a table from a row and a column, from 1", &["slide", "id", "rows"], &["row", "column"]),
        a("format_text", "format of all the text of a shape", &["slide", "id"], &["bold", "italic", "underline", "size", "font", "color", "align"]),
        a("set_box", "place and size of a shape", &["slide", "id", "box"], &[]),
        a("set_fill", "colour of a shape", &["slide", "id", "color"], &[]),
        a("describe", "what a shape shows, for who cannot see it", &["slide", "id", "text"], &[]),
        a("delete_shape", "deletes it", &["slide", "id"], &[]),
        a("add_comment", "a comment on a slide", &["slide", "text"], &[]),
    ],
    properties: r##""slide":{"type":"integer","minimum":1,"description":"Its number when this action is done: those before may have moved it."},"id":{"type":"integer","minimum":1,"description":"Shape, as read_slides gives it."},"after":{"type":"integer","minimum":0},"to":{"type":"integer","minimum":1},"layout":{"type":"string"},"title":{"type":"string"},"text":{"type":"string","description":"One paragraph in each line; in the main text of a slide they are points, and two spaces before one are a level."},"notes":{"type":"string"},"hidden":{"type":"boolean"},"find":{"type":"string"},"replace":{"type":"string"},"match_case":{"type":"boolean"},"whole_word":{"type":"boolean"},"regex":{"type":"boolean"},"box":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number","minimum":-5000,"maximum":5000},"description":"Left, top, width and height in points; inspect says the size of the slides."},"size":{"type":"number","minimum":1,"maximum":400,"description":"In points."},"bold":{"type":"boolean"},"italic":{"type":"boolean"},"underline":{"type":"boolean"},"font":{"type":"string"},"color":{"type":"string","description":"#RRGGBB, or none."},"align":{"type":"string","enum":["left","center","right","justify"]},"image":{"type":"string","description":"Path of a PNG, JPG, GIF, BMP, WebP, TIFF or SVG."},"description":{"type":"string","description":"What it shows, for who cannot see it."},"rows":{"type":"array","minItems":1,"maxItems":100,"items":{"type":"array","minItems":1,"maxItems":40,"items":{"type":["string","number","boolean","null"]}},"description":"Rows of cells."},"row":{"type":"integer","minimum":1,"description":"Default 1."},"column":{"type":"integer","minimum":1,"description":"Default 1."},"kind":{"type":"string","enum":["column","bar","line","area","pie","doughnut","scatter","radar"]},"data":{"type":"array","minItems":2,"maxItems":2000,"items":{"type":"array","minItems":2,"maxItems":50,"items":{"type":["string","number","null"]}},"description":"Rows: the first one has the names of the series after an empty cell; the others, a category (in scatter, a number) and its values."}"##,
};

impl Set {
    fn known(&self) -> Json {
        Json::read(&format!("{{{}}}", self.properties)).unwrap_or(Json::Null)
    }
    /// The schema of the list of orders.
    pub fn schema(&self) -> Json {
        let names: Vec<Json> = self.actions.iter().map(|a| a.name.into()).collect();
        let mut all = vec![("action".to_string(), object! {"type": "string", "enum": names})];
        if let Json::Object(v) = self.known() {
            all.extend(v);
        }
        object! {"type": "array", "minItems": Json::Int(1), "maxItems": Json::Int(MOST), "description": "What to do, in order. All of it is done, or nothing.", "items": object! {"type": "object", "properties": Json::Object(all), "required": vec![Json::from("action")], "additionalProperties": false}}
    }
    /// One line for each, for the description of the tool.
    pub fn told(&self) -> String {
        let line = |a: &Action| {
            let more = if a.takes.is_empty() { String::new() } else { format!("; optional {}", a.takes.join(", ")) };
            format!("\n- {}({}{more}): {}.", a.name, a.needs.join(", "), a.about)
        };
        self.actions.iter().map(line).collect()
    }
    /// Whether each of them has what it needs and nothing else. Their kinds are already right.
    pub fn check(&self, v: &[Json]) -> Result<(), String> {
        for (i, x) in v.iter().enumerate() {
            let name = x.get("action").str().unwrap_or_default();
            let Some(a) = self.actions.iter().find(|a| a.name == name) else { continue };
            let Json::Object(given) = x else { continue };
            let takes = |k: &str| k == "action" || a.needs.contains(&k) || a.takes.contains(&k) || k == "sheet" && self.properties.starts_with("\"sheet\"");
            let own = || a.needs.iter().chain(a.takes).copied().collect::<Vec<_>>().join(", ");
            if let Some((k, _)) = given.iter().find(|g| !takes(&g.0)) {
                return Err(format!("edits[{i}]: {name} does not take \"{k}\". It takes: {}.", own()));
            }
            if let Some(n) = a.needs.iter().find(|n| x.get(n).is_null()) {
                return Err(format!("edits[{i}]: {name} needs \"{n}\"."));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_one_takes_is_known() {
        for s in [&TEXT, &CELLS, &SLIDES] {
            let known = s.known();
            for a in s.actions {
                for n in a.needs.iter().chain(a.takes) {
                    assert!(known.get(n).is_object(), "{}: {n}", a.name);
                }
            }
            // And none is there for nothing.
            let Json::Object(v) = &known else { panic!() };
            for (k, _) in v {
                assert!(s.actions.iter().any(|a| a.needs.contains(&&**k) || a.takes.contains(&&**k)), "{k}");
            }
            assert!(s.told().is_ascii());
        }
    }
}
