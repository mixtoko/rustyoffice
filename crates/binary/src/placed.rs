//! The place of a table with the text round it, said by the rows of an RTF and of a .doc.
use std::fmt::Write;

/// Farthest that a table goes, and widest space round it, in twips.
const FAR: i32 = 31_680;
const APART: i32 = 4000;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Placed {
    /// What it is measured from, across and down, as WordprocessingML calls it; empty if it is not said.
    pub from: [&'static str; 2],
    /// The side it is at, if it is not at a distance.
    pub side: [&'static str; 2],
    pub at: [i32; 2],
    /// Left, right, top, bottom.
    pub apart: [i32; 4],
    pub never_over: bool,
}
impl Placed {
    /// Whether it has a place: the space round it alone does not give it one.
    pub fn is_placed(&self) -> bool {
        self.from.iter().chain(&self.side).any(|x| !x.is_empty()) || self.at != [0, 0]
    }
    /// Whether two rows that go one after the other are of the same table.
    pub fn same_table(&self, next: &Placed) -> bool {
        self.is_placed() == next.is_placed() && (!self.is_placed() || self == next)
    }
    /// What goes in `w:tblPr`, after its style. `right`: what is added to a distance across.
    pub fn write(&self, o: &mut String, right: i32) {
        if !self.is_placed() {
            return;
        }
        o.push_str("<w:tblpPr");
        for (k, v) in ["leftFromText", "rightFromText", "topFromText", "bottomFromText"].iter().zip(self.apart) {
            if v > 0 {
                let _ = write!(o, " w:{k}=\"{}\"", v.min(APART));
            }
        }
        for (k, [anchor, spec, at]) in [["horzAnchor", "tblpXSpec", "tblpX"], ["vertAnchor", "tblpYSpec", "tblpY"]].iter().enumerate() {
            if !self.from[k].is_empty() {
                let _ = write!(o, " w:{anchor}=\"{}\"", self.from[k]);
            }
            if !self.side[k].is_empty() {
                let _ = write!(o, " w:{spec}=\"{}\"", self.side[k]);
            } else {
                let v = self.at[k] + if k == 0 { right } else { 0 };
                if v != 0 {
                    let _ = write!(o, " w:{at}=\"{}\"", v.clamp(-FAR, FAR));
                }
            }
        }
        o.push_str("/>");
        if self.never_over {
            o.push_str("<w:tblOverlap w:val=\"never\"/>");
        }
    }
    /// A word of an RTF row. False if it is not of this.
    pub fn rtf(&mut self, w: &str, v: i32, on: bool) -> bool {
        let far = |v: i32| v.clamp(-FAR, FAR);
        match w {
            "tphcol" => self.from[0] = "text",
            "tphmrg" => self.from[0] = "margin",
            "tphpg" => self.from[0] = "page",
            "tpvpara" => self.from[1] = "text",
            "tpvmrg" => self.from[1] = "margin",
            "tpvpg" => self.from[1] = "page",
            "tposx" => (self.at[0], self.side[0]) = (far(v), ""),
            // Negative, said with its sign or without it.
            "tposnegx" => (self.at[0], self.side[0]) = (-far(v).abs(), ""),
            "tposy" => (self.at[1], self.side[1]) = (far(v), ""),
            "tposnegy" => (self.at[1], self.side[1]) = (-far(v).abs(), ""),
            "tposxl" => self.side[0] = "left",
            "tposxc" => self.side[0] = "center",
            "tposxr" => self.side[0] = "right",
            "tposxi" => self.side[0] = "inside",
            "tposxo" => self.side[0] = "outside",
            "tposyt" => self.side[1] = "top",
            "tposyc" => self.side[1] = "center",
            "tposyb" => self.side[1] = "bottom",
            "tposyin" => self.side[1] = "inside",
            "tposyout" | "tposyoutv" => self.side[1] = "outside",
            "tposyil" => self.side[1] = "inline",
            "tdfrmtxtLeft" => self.apart[0] = v,
            "tdfrmtxtRight" => self.apart[1] = v,
            "tdfrmtxtTop" => self.apart[2] = v,
            "tdfrmtxtBottom" => self.apart[3] = v,
            "tabsnoovrlp" => self.never_over = on,
            _ => return false,
        }
        true
    }
    /// A property of a row of a .doc.
    pub fn sprm(&mut self, s: u16, d: &[u8]) {
        let w = i32::from(crate::reading::u16_(d, 0) as i16);
        // Some values are a side, and the others are one more than the distance.
        let place = |sides: [&'static str; 5]| match w {
            0 => (0, ""),
            -4 => (0, sides[0]),
            -8 => (0, sides[1]),
            -12 => (0, sides[2]),
            -16 => (0, sides[3]),
            -20 => (0, sides[4]),
            v => (v - 1, ""),
        };
        match s {
            0x360D => {
                let b = d.first().copied().unwrap_or(0);
                self.from = [["text", "margin", "page", "text"][(b >> 6) as usize], ["margin", "page", "text", "margin"][(b >> 4 & 3) as usize]];
            }
            0x940E => (self.at[0], self.side[0]) = place(["center", "right", "inside", "outside", ""]),
            0x940F => (self.at[1], self.side[1]) = place(["top", "center", "bottom", "inside", "outside"]),
            0x9410 => self.apart[0] = w,
            0x941E => self.apart[1] = w,
            0x9411 => self.apart[2] = w,
            0x941F => self.apart[3] = w,
            0x3465 => self.never_over = d.first() == Some(&1),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_a_doc() {
        let mut p = Placed::default();
        p.sprm(0x9410, &[141, 0]);
        assert!(!p.is_placed());
        for (s, d) in [(0x360D, &[0x60u8][..]), (0x940E, &[0xF8, 0xFF]), (0x940F, &[0x2D, 1]), (0x941E, &[141, 0]), (0x3465, &[1])] {
            p.sprm(s, d);
        }
        let mut o = String::new();
        p.write(&mut o, 0);
        assert_eq!(o, "<w:tblpPr w:leftFromText=\"141\" w:rightFromText=\"141\" w:horzAnchor=\"margin\" w:tblpXSpec=\"right\" w:vertAnchor=\"text\" w:tblpY=\"300\"/><w:tblOverlap w:val=\"never\"/>");
        // Cut short, it says nothing odd.
        p.sprm(0x940E, &[]);
        p.sprm(0x360D, &[]);
        assert_eq!((p.at[0], p.from), (0, ["text", "margin"]));
    }
    #[test]
    fn out_of_all_measure() {
        let mut p = Placed::default();
        for w in ["tposx", "tposnegy", "tdfrmtxtTop", "tdfrmtxtLeft"] {
            assert!(p.rtf(w, i32::MIN, true) && p.rtf(w, i32::MAX, true));
        }
        let mut o = String::new();
        p.write(&mut o, 0);
        assert_eq!(o, "<w:tblpPr w:leftFromText=\"4000\" w:topFromText=\"4000\" w:tblpX=\"31680\" w:tblpY=\"-31680\"/>");
    }
}
