//! Copying the format of one place to others.
use super::*;
use ooxml::font_features as ff;

/// Format picked at one place, to paint others with it.
#[derive(Clone, Debug)]
pub struct Brush {
    /// How the letters look, whatever it comes from.
    character: Vec<CharFormat>,
    /// Properties of the paragraph and of its text as they are written, if it goes with it.
    paragraph: Option<(Option<Elem>, Option<Elem>)>,
}

/// Everything about the look of some letters.
fn look(c: &PropC) -> Vec<CharFormat> {
    let mut v = vec![
        CharFormat::Clear,
        CharFormat::Font(c.font.to_string()),
        CharFormat::Size(c.size),
        CharFormat::Bold(c.bold),
        CharFormat::Italic(c.italic),
        CharFormat::UnderlineKind(c.underline, c.underline_color),
        CharFormat::Overline(c.overline),
        if c.double_strike { CharFormat::DoubleStrike(true) } else { CharFormat::Strike(c.strike) },
        if c.small_caps { CharFormat::SmallCaps(true) } else { CharFormat::Caps(c.caps) },
        CharFormat::Color(c.color),
        CharFormat::Background(c.background),
        CharFormat::Position(c.position.signum() as i8),
    ];
    if c.raise != 0. {
        v.push(CharFormat::Raise(c.raise));
    }
    if c.char_spacing != 0. {
        v.push(CharFormat::Spacing(c.char_spacing));
    }
    let (fx, none) = (c.fx, LetterFx::default());
    if fx.stretch != none.stretch {
        v.push(CharFormat::Stretch(fx.stretch));
    }
    v.extend([CharFormat::Outline(fx.outline), CharFormat::Shadow(fx.shadow)].into_iter().filter(|x| matches!(x, CharFormat::Outline(true) | CharFormat::Shadow(true))));
    if fx.relief != 0 {
        v.push(CharFormat::Relief(fx.relief));
    }
    if fx.border.is_some() {
        v.push(CharFormat::Border(fx.border));
    }
    if fx.emphasis != none.emphasis {
        v.push(CharFormat::Emphasis(fx.emphasis));
    }
    if fx.opacity < 100 {
        v.push(CharFormat::Opacity(fx.opacity, c.color));
    }
    if fx.turn != 0 {
        v.push(CharFormat::Turn(fx.turn, fx.fit));
    }
    if let Some(f) = &c.features {
        v.extend(ff::GROUPS.map(|g| (g, ff::of(f, g))).into_iter().filter(|x| !x.1.is_empty()).map(|x| CharFormat::Features(x.0, x.1)));
    }
    v
}

impl Editor {
    /// Format at the start of the selection. The paragraph goes too if nothing is selected,
    /// or whole paragraphs are.
    pub fn pick_format(&self, sel: Selection) -> Option<Brush> {
        let (a, b) = self.normalized(sel);
        let p = self.paragraph(a.p)?;
        let i = if a != b { a.i + 1 } else { a.i.max(1) };
        let (mut q, mut c) = (0, None);
        for t in &p.chunks {
            q += t.content.len() as u32;
            if matches!(t.content, RunContent::Text(_)) {
                c = Some(&t.prop);
            }
            if q >= i {
                break;
            }
        }
        // A link gives its colour and underline: the format is that of the text around it.
        let mut c: PropC = c.map_or(&p.end, |c| c).as_ref().clone();
        if c.link.is_some() {
            (c.color, c.underline) = (p.end.color, p.end.underline);
        }
        let whole = a == b || a.p != b.p || a.i == 0 && b.i >= self.len(b.p);
        let paragraph = whole.then(|| {
            let e = self.root(a.p).find(a.p)?;
            let clean = |mut x: Elem| {
                for n in ["sectPr", "pPrChange", "framePr", "cnfStyle", "rPr"] {
                    x.remove(n);
                }
                x
            };
            Some((e.child("pPr").cloned().map(clean), format_at(e, &p.fonts, i)))
        });
        // What it says of the theme goes as it is said.
        if let Some(r) = self.root(a.p).find(a.p).and_then(|e| format_at(e, &p.fonts, i)) {
            let named = |c: Option<Color>, n: &str, own: &str| {
                let e = r.child(n)?;
                let k = |s: &str| e.attr(&format!("theme{own}{s}"));
                Some(ooxml::theme::picked::from_wml(&k(if own.is_empty() { "Color" } else { "" })?, k("Tint").as_deref(), k("Shade").as_deref())? | c?)
            };
            c.color = named(c.color, "color", "").or(c.color);
            c.background = named(c.background, "shd", "Fill").or(c.background);
            c.underline_color = named(c.underline_color, "u", "").or(c.underline_color);
        }
        Some(Brush { character: look(&c), paragraph: paragraph.flatten() })
    }
    /// Gives the picked format to the selection. Without one, to the whole paragraph if the
    /// brush carries it, or to the word at the cursor.
    pub fn brush(&mut self, sel: Selection, f: &Brush) -> R<Selection> {
        let (a, b) = self.reach(sel);
        let whole = a == b || a.p != b.p || a.i == 0 && b.i >= self.len(b.p);
        let Some((ppr, rpr)) = f.paragraph.as_ref().filter(|_| whole) else {
            let s = self.selection_or_word(sel);
            if s.0 == s.1 {
                return Ok(sel);
            }
            return self.step(sel, false, |e| e.apply_format(s, &f.character).map(|_| sel));
        };
        let all = (TextPos { i: 0, ..a }, TextPos { i: self.len(b.p), ..b });
        self.step(sel, false, |e| {
            e.each_format(all, &mut |e, k, _| {
                // The language belongs to the text, and a mark of the paragraph is not format.
                k.children.retain(|h| matches!(h, Child::E(x) if matches!(x.local(), "lang" | "rtl" | "cs" | "ins" | "del" | "moveFrom" | "moveTo" | "rPrChange")));
                for x in rpr.iter().flat_map(|r| r.elems()) {
                    if !matches!(x.local(), "lang" | "rtl" | "cs") {
                        let x = e.tree.copy(x);
                        insert(k, x, R_ORDER);
                    }
                }
            })?;
            for p in e.spans(all) {
                let (pp, i, mut x) = e.place(p)?;
                let mut q = match ppr {
                    Some(q) => e.tree.copy(q),
                    None => e.e("pPr", &[]),
                };
                let old = x.child("pPr").cloned();
                let records = e.doc.track_changes && !e.is_new(&x);
                if let Some(old) = &old {
                    for n in ["rPr", "sectPr", "framePr", "cnfStyle", "pPrChange"] {
                        if let Some(y) = old.child(n) {
                            insert(&mut q, y.clone(), PPR_ORDER);
                        }
                    }
                }
                x.remove("pPr");
                if records {
                    let old = old.unwrap_or_else(|| e.e("pPr", &[]));
                    e.note_format(&mut q, old);
                }
                x.children.insert(0, Child::E(q));
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }
}
