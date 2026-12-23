//! Pictures of headers and footers (`&G`): Excel keeps them in a VML drawing of their own,
//! `legacyDrawingHF`, where the name of each shape says which zone it is of.
use ooxml::light_sort::LightSort as _;
use crate::dump::{around, insert, ORDER};
use crate::edit::{err, Editor, R};
use crate::header_footer::{join, zones, Pair};
use crate::structure::remove_part;
use crate::{Range, Workbook};
use ooxml::header_pictures::{self, name, place_of, MAX_SIDE};
use ooxml::parts::{add_part, rels_path};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::{Package, Relationships};
use std::sync::Arc;

const VML: &str = "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const VML_TYPE: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";
const KIND_75: &str = "<v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:formulas><v:f eqn=\"if lineDrawn pixelLineWidth 0\"/><v:f eqn=\"sum @0 1 0\"/><v:f eqn=\"sum 0 0 @1\"/><v:f eqn=\"prod @2 1 2\"/><v:f eqn=\"prod @3 21600 pixelWidth\"/><v:f eqn=\"prod @3 21600 pixelHeight\"/><v:f eqn=\"sum @0 0 1\"/><v:f eqn=\"prod @6 1 2\"/><v:f eqn=\"prod @7 21600 pixelWidth\"/><v:f eqn=\"sum @8 21600 0\"/><v:f eqn=\"prod @7 21600 pixelHeight\"/><v:f eqn=\"sum @10 21600 0\"/></v:formulas><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>";

/// A picture of a zone, with its size on paper in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    pub data: Arc<Vec<u8>>,
    pub size: (f32, f32),
}
/// Those of a sheet, by place: left, centre and right of the header and then of the footer; six
/// for the usual pages, six for the even ones and six for the first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logos {
    pub list: Vec<(u8, Logo)>,
    /// Its drawing, also when nothing in it is understood.
    pub(crate) part: String,
}
impl Logos {
    pub fn get(&self, place: u8) -> Option<&Logo> {
        self.list.iter().find(|x| x.0 == place).map(|x| &x.1)
    }
}
/// The place of a zone: `kind` is 0 for the usual pages, 1 for even ones and 2 for the first.
pub fn place(kind: usize, footer: bool, zone: usize) -> u8 {
    (kind * 6 + usize::from(footer) * 3 + zone) as u8
}
/// Whether a text of a header asks for its picture.
pub fn asks(zone: &str) -> bool {
    zone.replace("&&", "").contains("&G")
}

/// Reads the drawing of the headers.
pub(crate) fn read(q: &mut Package, known: &mut header_pictures::Known, sheet: &Relationships, id: &str) -> Logos {
    let Some(part) = sheet.get(id).filter(|r| !r.external).map(|r| r.target.clone()) else { return Logos::default() };
    Logos { list: known.read(q, &part).into_iter().map(|(p, size, data)| (p, Logo { data, size })).collect(), part }
}

pub(crate) fn kind_of(b: &[u8]) -> Option<(&'static str, &'static str)> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => ("png", "image/png"),
        [0xFF, 0xD8, ..] => ("jpeg", "image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => ("gif", "image/gif"),
        [b'B', b'M', ..] => ("bmp", "image/bmp"),
        _ => return None,
    })
}

impl Editor {
    /// Changes the headers and footers of a sheet, as [`Editor::headers_and_footers`], and the
    /// pictures of their zones: `logos` are all the ones they are going to have.
    pub fn headers_with_logos(&mut self, l: &mut Workbook, i: usize, odd: Pair, even: Option<Pair>, first: Option<Pair>, mut logos: Vec<(u8, Logo)>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda cómo se imprime: guárdalo como Excel".into());
        }
        // A zone shows its picture where it says so, and the other way round.
        let pairs = [Some(&odd), even.as_ref(), first.as_ref()];
        let shown = |p: u8| {
            let (kind, foot, zone) = (p as usize / 6, p as usize / 3 % 2, p as usize % 3);
            // Those of a kind of page that is switched off stay in the file.
            pairs.get(kind).copied().flatten().map(|t| asks(&zones(if foot == 1 { &t.1 } else { &t.0 })[zone]))
        };
        let old = l.sheets.get(i).ok_or("No existe esa hoja")?.print.logos.clone();
        logos.retain(|x| shown(x.0).unwrap_or_else(|| old.get(x.0).is_some()));
        logos.light_sort_by_key(|x| x.0);
        logos.dedup_by_key(|x| x.0);
        if logos == old.list {
            return self.headers_and_footers(l, i, odd, even, first);
        }
        if let Some(x) = logos.iter().find(|x| old.get(x.0) != Some(&x.1) && kind_of(&x.1.data).is_none()) {
            let _ = x;
            return Err("Esa imagen no es PNG, JPEG, GIF ni BMP".into());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| s.headers_and_footers(l, i, odd, even, first))?;
            s.dump(l)?;
            s.package.refresh();
            let part = s.write_logos(i, &old, &logos)?;
            Arc::make_mut(&mut l.sheets[i]).print.logos = Arc::new(Logos { list: logos, part });
            Ok(())
        })
    }
    /// Changes the drawing. What is not one of the pictures that change stays.
    fn write_logos(&mut self, i: usize, old: &Logos, new: &[(u8, Logo)]) -> R<String> {
        let sheet = self.parts[i].clone();
        let q = &mut self.package;
        let mut link: Option<String> = None;
        let part = if old.part.is_empty() || !q.exists(&old.part) {
            let p = (1..).map(|k| format!("xl/drawings/vmlDrawing{k}.vml")).find(|p| !q.exists(p)).unwrap_or_default();
            let b = format!("<xml {VML}><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout></xml>", i + 1);
            link = Some(add_part(q, &sheet, &p, b.into_bytes(), "vmlDrawing", VML_TYPE).map_err(err)?);
            p
        } else {
            old.part.clone()
        };
        let mut a = Tree::read(&q.part(&part).map_err(err)?).map_err(|_| "Esta hoja tiene un dibujo de encabezado que RustyOffice no sabe cambiar")?;
        let place = |e: &Elem| e.attr("id").filter(|_| e.is("shape")).and_then(|v| place_of(&v));
        a.root.children.retain(|c| !matches!(c, Child::E(e) if place(e).is_some_and(|p| old.get(p) != new.iter().find(|x| x.0 == p).map(|x| &x.1))));
        let changed: Vec<&(u8, Logo)> = new.iter().filter(|x| old.get(x.0) != Some(&x.1)).collect();
        if !changed.is_empty() && !a.root.elems().any(|e| e.is("shapetype") && e.attr("id").as_deref() == Some("_x0000_t75")) {
            let t = a.from_text(KIND_75);
            let k = a.root.children.iter().position(|c| matches!(c, Child::E(e) if e.is("shape"))).unwrap_or(a.root.children.len());
            a.root.children.insert(k, Child::E(t));
        }
        // Pictures already written for another place.
        let mut written: Vec<(&Arc<Vec<u8>>, String)> = vec![];
        for (p, x) in changed {
            let id = match written.iter().find(|w| w.0 == &x.data) {
                Some(w) => w.1.clone(),
                None => {
                    let (ext, kind) = kind_of(&x.data).unwrap_or(("png", "image/png"));
                    let media = (1..).map(|k| format!("xl/media/image{k}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default();
                    let id = add_part(q, &part, &media, x.data.to_vec(), "image", kind).map_err(err)?;
                    written.push((&x.data, id.clone()));
                    id
                }
            };
            let n = name(*p);
            let shape = format!(
                "<v:shape {VML} id=\"{n}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\" style=\"position:absolute;margin-left:0;margin-top:0;width:{:.2}pt;height:{:.2}pt;z-index:{}\"><v:imagedata o:relid=\"{id}\" o:title=\"\"/><o:lock v:ext=\"edit\" rotation=\"t\"/></v:shape>",
                1024 * (i + 1) + 1 + *p as usize,
                x.size.0.clamp(1., MAX_SIDE),
                x.size.1.clamp(1., MAX_SIDE),
                p + 1
            );
            let e = a.from_text(&shape);
            a.root.children.push(Child::E(e));
        }
        let empty = !a.root.elems().any(|e| !e.is("shapelayout") && !e.is("shapetype"));
        if empty {
            q.delete(&rels_path(&part));
            remove_part(q, &sheet, &part).map_err(err)?;
        } else {
            q.set(&part, a.write());
        }
        if empty || link.is_some() {
            let x = crate::chunks::text(&q.part(&sheet).map_err(err)?).map_err(err)?;
            let (n, ()) = around(
                &x,
                |a, pre| {
                    a.root.remove("legacyDrawingHF");
                    if let Some(id) = link.as_ref().filter(|_| !empty) {
                        let e = a.from_text(&format!("<{pre}legacyDrawingHF xmlns:r=\"{REL}\" r:id=\"{id}\"/>"));
                        insert(&mut a.root, e, ORDER);
                    }
                    Ok(())
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            q.set(&sheet, n.into_bytes());
        }
        Ok(if empty { String::new() } else { part })
    }
}

/// The text of a zone with its picture in front, if it is not there.
pub fn with_logo(text: &str, zone: usize) -> String {
    let mut z = zones(text);
    if let Some(t) = z.get_mut(zone).filter(|t| !asks(t)) {
        t.insert_str(0, "&G");
    }
    join(&z)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nuno";
    const GIF: &[u8] = b"GIF89a dos";
    fn logo(b: &[u8], w: f32) -> Logo {
        Logo { data: Arc::new(b.to_vec()), size: (w, 20.) }
    }
    fn open(b: Vec<u8>) -> (Workbook, Editor) {
        let mut q = Package::from_bytes(b).unwrap();
        (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
    }
    fn drawing(l: &Workbook) -> &Logos {
        &l.sheets[0].print.logos
    }

    #[test]
    fn put_kept_changed_and_removed() {
        let (mut l, mut e) = open(crate::blank::template("Hoja1").write().unwrap());
        let odd = ("&L&G Casa".to_string(), "&R&G".to_string());
        let v = vec![(0, logo(PNG, 40.)), (5, logo(PNG, 40.)), (1, logo(GIF, 9.))];
        e.headers_with_logos(&mut l, 0, odd.clone(), None, None, v).unwrap();
        // The one of a zone that does not ask for it is not kept.
        assert_eq!(drawing(&l).list.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 5]);
        // A note has a drawing of its own.
        e.set_comment(&mut l, 0, (1, 1), Some("nota".into())).unwrap();
        let b = e.bytes(&l).unwrap();
        let (mut l2, mut e2) = open(b.clone());
        assert_eq!((drawing(&l2).list.clone(), l2.sheets[0].comments.len()), (drawing(&l).list.clone(), 1));
        let mut q = Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(s.find("<legacyDrawing ").unwrap() < s.find("<legacyDrawingHF ").unwrap(), "{s}");
        // One picture for the two places.
        assert_eq!(q.names().filter(|n| n.starts_with("xl/media/")).count(), 1);
        // The text is changed and the pictures stay, with what else the drawing says of them.
        e2.headers_and_footers(&mut l2, 0, ("&L&G Otra".into(), odd.1.clone()), None, None).unwrap();
        e2.headers_with_logos(&mut l2, 0, ("&L&G Otra&C&G".into(), odd.1.clone()), Some(("&C&G".into(), String::new())), None, vec![(0, logo(PNG, 40.)), (1, logo(GIF, 9.)), (5, logo(GIF, 30.)), (7, logo(PNG, 8.))]).unwrap();
        let (mut l3, mut e3) = open(e2.bytes(&l2).unwrap());
        assert_eq!(drawing(&l3).list, [(0, logo(PNG, 40.)), (1, logo(GIF, 9.)), (5, logo(GIF, 30.)), (7, logo(PNG, 8.))]);
        assert_eq!(l3.sheets[0].comments.len(), 1);
        // The copy of a sheet has them too.
        e3.copy_sheet(&mut l3, 0).unwrap();
        assert_eq!(l3.sheets[1].print.logos.list, drawing(&l3).list);
        assert_ne!(l3.sheets[1].print.logos.part, drawing(&l3).part);
        // Without them, neither the drawing nor its relationship.
        e3.headers_with_logos(&mut l3, 0, ("&Lx".into(), String::new()), Some(Default::default()), None, vec![]).unwrap();
        let mut q = Package::from_bytes(e3.bytes(&l3).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(!s.contains("legacyDrawingHF") && s.contains("<legacyDrawing "), "{s}");
        e3.undo(&mut l3, false).unwrap();
        assert_eq!((drawing(&l3).list.len(), open(e3.bytes(&l3).unwrap()).0.sheets[0].print.logos.list.len()), (4, 4));
        // What is not a picture is not put in.
        assert!(e3.headers_with_logos(&mut l3, 0, odd, None, None, vec![(0, logo(b"<svg/>", 4.))]).is_err());
    }
    #[test]
    fn hostile_drawings() {
        let (mut l, mut e) = open(crate::blank::template("Hoja1").write().unwrap());
        e.headers_with_logos(&mut l, 0, ("&L&G".into(), String::new()), None, None, vec![(0, logo(PNG, 40.))]).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let p = drawing(&l).part.clone();
        let s = String::from_utf8(q.part(&p).unwrap()).unwrap();
        let mut see = |x: String| {
            q.set(&p, x.into_bytes());
            let (mut l, mut e) = open(q.write().unwrap());
            let n = drawing(&l).list.len();
            // Whatever it has, a picture can be put or it is said that it cannot.
            let _ = e.headers_with_logos(&mut l, 0, ("&L&G".into(), String::new()), None, None, vec![(0, logo(GIF, 4.))]);
            open(e.bytes(&l).unwrap());
            n
        };
        assert_eq!(see(s.clone()), 1);
        for (a, b) in [("width:40.00pt", "width:NaNpt"), ("width:40.00pt", "width:-4pt"), ("width:40.00pt", "width:1e30pt"), ("width:40.00pt", "width:50%"), ("width:40.00pt", ""), ("o:relid", "o:otro"), ("\"LH\"", "\"ZZ\""), ("</xml>", "")] {
            assert!(s.contains(a), "{a}");
            assert_eq!(see(s.replace(a, b)), 0, "{b}");
        }
        // The same place many times counts once.
        let shape = &s[s.find("<v:shape ").unwrap()..s.find("</xml>").unwrap()];
        assert_eq!(see(s.replace(shape, &shape.repeat(500))), 1);
    }
}
