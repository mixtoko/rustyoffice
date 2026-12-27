//! Slide, section and summary zooms of PowerPoint: pictures of other slides that a click goes to, and
//! that may come back from. They are a frame of their own, with a picture or a group of them, with their links,
//! for the programs that do not know them; that is what is drawn.
use ooxml::xml::Node;

/// Most of them looked at in a slide.
pub(crate) const MOST: usize = 500;
/// The `p:graphicFrame` of a zoom.
pub(crate) fn frame(c: &Node) -> Option<&Node> {
    c.child("graphicFrame").filter(|f| data(f).is_some())
}
fn data(f: &Node) -> Option<&Node> {
    f.path(&["graphic", "graphicData"])?.children.iter().find(|c| matches!(&*c.name, "sldZm" | "sectionZm" | "summaryZm"))
}
/// The one place a slide or section zoom goes to, as the target of a link.
pub(crate) fn target(f: &Node) -> Option<String> {
    let d = data(f)?;
    let o = d.children.first()?;
    match &*o.name {
        "sldZmObj" => Some(format!("{}{}", crate::link::SLIDE_ID, o.attr("sldId")?.parse::<u32>().ok()?)),
        "sectionZmObj" => Some(format!("{}{}", crate::link::SECTION, o.attr("sectionId")?.chars().take(64).collect::<String>())),
        _ => None,
    }
}
/// Where each picture of a section zoom or a summary goes, in their order: what other programs follow leads to
/// the slide the section began with when it was saved.
pub(crate) fn sections(f: &Node) -> Vec<String> {
    let all = data(f).filter(|d| !d.is("sldZm")).into_iter().flat_map(|d| d.children.iter());
    let all = all.filter(|o| matches!(&*o.name, "sectionZmObj" | "summaryZmObj")).take(MOST);
    all.map(|o| format!("{}{}", crate::link::SECTION, o.attr("sectionId").unwrap_or("").chars().take(64).collect::<String>())).collect()
}
fn new(name: &str, children: Vec<Node>) -> Node {
    Node::from_parts(name.as_bytes(), vec![], children, String::new(), 0)
}
/// The picture of a zoom, as the picture of a slide that takes the place of its frame. A summary has several,
/// that go where the frame says: it is left to what there is for other programs.
pub(crate) fn picture(f: &Node) -> Option<Node> {
    let d = data(f).filter(|d| !d.is("summaryZm"))?;
    let z = d.children.first()?.child("zmPr")?;
    let mut fill = z.child("blipFill")?.clone();
    fill.name = "blipFill".into();
    let mut look = z.child("spPr").cloned().unwrap_or_else(|| new("spPr", vec![]));
    // Its place there is that of the picture in the frame.
    look.children.retain(|c| !c.is("xfrm"));
    let mut place = f.child("xfrm")?.clone();
    place.name = "xfrm".into();
    look.children.insert(0, place);
    Some(new("pic", vec![fill, look]))
}
