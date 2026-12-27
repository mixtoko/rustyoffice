//! The patterns of a `pattFill` that are not made of lines (`hatch`): eight by eight points
//! of the colour in front over the one behind, repeated.
use crate::Color;
use std::sync::Arc;

/// Points of a pattern, a row in each number, the left one in the highest bit.
fn points(prst: &str) -> Option<[u8; 8]> {
    if let Some(p) = prst.strip_prefix("pct") {
        let share = p.parse::<u32>().ok().filter(|p| (1..=99).contains(p))?;
        return Some(shaded((share * 64).div_ceil(100)));
    }
    Some(match prst {
        "smCheck" => [0x99, 0x66, 0x66, 0x99, 0x99, 0x66, 0x66, 0x99],
        "lgCheck" => [0xF0, 0xF0, 0xF0, 0xF0, 0x0F, 0x0F, 0x0F, 0x0F],
        "dotGrid" => [0xAA, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00],
        "dotDmnd" => [0x80, 0x00, 0x22, 0x00, 0x08, 0x00, 0x22, 0x00],
        "openDmnd" => [0x82, 0x44, 0x28, 0x10, 0x28, 0x44, 0x82, 0x01],
        "solidDmnd" => [0x10, 0x38, 0x7C, 0xFE, 0x7C, 0x38, 0x10, 0x00],
        "smConfetti" => [0x80, 0x08, 0x40, 0x02, 0x10, 0x01, 0x20, 0x04],
        "lgConfetti" => [0xB1, 0x30, 0x03, 0x1B, 0xD8, 0xC0, 0x0C, 0x8D],
        "horzBrick" => [0xFF, 0x80, 0x80, 0x80, 0xFF, 0x08, 0x08, 0x08],
        "diagBrick" => [0x01, 0x02, 0x04, 0x08, 0x18, 0x24, 0x42, 0x81],
        "plaid" => [0xAA, 0x55, 0xAA, 0x55, 0xF0, 0xF0, 0xF0, 0xF0],
        "sphere" => [0x77, 0x89, 0x8F, 0x8F, 0x77, 0x98, 0xF8, 0xF8],
        "weave" => [0x88, 0x54, 0x22, 0x45, 0x88, 0x15, 0x22, 0x51],
        "divot" => [0x00, 0x10, 0x08, 0x10, 0x00, 0x80, 0x01, 0x80],
        "shingle" => [0x03, 0x84, 0x48, 0x30, 0x0C, 0x02, 0x01, 0x01],
        "wave" => [0x00, 0x18, 0x25, 0xC0, 0x00, 0x18, 0x25, 0xC0],
        "trellis" => [0xFF, 0x66, 0xFF, 0x99, 0xFF, 0x66, 0xFF, 0x99],
        "zigZag" => [0x81, 0x42, 0x24, 0x18, 0x81, 0x42, 0x24, 0x18],
        // Those of the cells of a spreadsheet, by the names that they have there.
        "darkGray" => shaded(48),
        "mediumGray" => shaded(32),
        "lightGray" => shaded(16),
        "gray125" => shaded(8),
        "gray0625" => shaded(4),
        "darkHorizontal" => [0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0],
        "darkVertical" => [0xCC; 8],
        "darkDown" => [0xCC, 0x66, 0x33, 0x99, 0xCC, 0x66, 0x33, 0x99],
        "darkUp" => [0x33, 0x66, 0xCC, 0x99, 0x33, 0x66, 0xCC, 0x99],
        "darkGrid" => [0xCC, 0xCC, 0x33, 0x33, 0xCC, 0xCC, 0x33, 0x33],
        "darkTrellis" => [0xFF, 0x66, 0xFF, 0x99, 0xFF, 0x66, 0xFF, 0x99],
        "lightHorizontal" => [0xFF, 0, 0, 0, 0xFF, 0, 0, 0],
        "lightVertical" => [0x88; 8],
        "lightDown" => [0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22, 0x11],
        "lightUp" => [0x11, 0x22, 0x44, 0x88, 0x11, 0x22, 0x44, 0x88],
        "lightGrid" => [0xFF, 0x88, 0x88, 0x88, 0xFF, 0x88, 0x88, 0x88],
        "lightTrellis" => [0x88, 0x55, 0x22, 0x55, 0x88, 0x55, 0x22, 0x55],
        _ => return None,
    })
}

/// Points of those made of lines, for who has no `hatch` to draw them with.
fn ruled(prst: &str) -> Option<[u8; 8]> {
    const RISES: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];
    const FALLS: [u8; 8] = [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01];
    Some(match prst {
        "horz" => [0xFF, 0, 0, 0, 0, 0, 0, 0],
        "ltHorz" => [0xFF, 0, 0, 0, 0xFF, 0, 0, 0],
        "narHorz" => [0xFF, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0],
        "dkHorz" => [0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0],
        "dashHorz" => [0xF0, 0, 0, 0, 0x0F, 0, 0, 0],
        "vert" => [0x80; 8],
        "ltVert" => [0x88; 8],
        "narVert" => [0xAA; 8],
        "dkVert" => [0xCC; 8],
        "dashVert" => [0x80, 0x80, 0x80, 0x80, 0x08, 0x08, 0x08, 0x08],
        "upDiag" => RISES,
        "ltUpDiag" => RISES.map(|r| r | r.rotate_left(4)),
        "dkUpDiag" => RISES.map(|r| r | r.rotate_left(1) | r.rotate_left(4) | r.rotate_left(5)),
        "wdUpDiag" => RISES.map(|r| r | r.rotate_left(1) | r.rotate_left(2)),
        "dashUpDiag" => [0, 0, 0x11, 0x22, 0x44, 0x88, 0, 0],
        "dnDiag" => FALLS,
        "ltDnDiag" => FALLS.map(|r| r | r.rotate_left(4)),
        "dkDnDiag" => FALLS.map(|r| r | r.rotate_left(1) | r.rotate_left(4) | r.rotate_left(5)),
        "wdDnDiag" => FALLS.map(|r| r | r.rotate_left(1) | r.rotate_left(2)),
        "dashDnDiag" => [0, 0, 0x88, 0x44, 0x22, 0x11, 0, 0],
        "cross" | "lgGrid" => [0xFF, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
        "smGrid" => [0xFF, 0x88, 0x88, 0x88, 0xFF, 0x88, 0x88, 0x88],
        "diagCross" => std::array::from_fn(|i| RISES[i] | FALLS[i]),
        _ => return None,
    })
}

/// `n` of the 64 points, as far as they can be from each other.
fn shaded(n: u32) -> [u8; 8] {
    std::array::from_fn(|y| {
        (0..8usize).fold(0, |row, x| {
            // The order of a point: the bits of its place, interleaved from the lowest one.
            let order = (0..3).fold(0, |o, k| o << 2 | (((x ^ y) >> k & 1) << 1 | (y >> k & 1)) as u32);
            row << 1 | (order < n) as u8
        })
    })
}

/// Every pattern drawn here.
pub const PATTERNS: [&str; 30] = [
    "pct5", "pct10", "pct20", "pct25", "pct30", "pct40", "pct50", "pct60", "pct70", "pct75", "pct80", "pct90", "smCheck", "lgCheck", "dotGrid", "dotDmnd", "openDmnd", "solidDmnd", "smConfetti", "lgConfetti", "horzBrick", "diagBrick", "plaid", "sphere", "weave", "divot", "shingle",
    "wave", "trellis", "zigZag",
];
/// The same name, if it is one of them.
pub fn known(prst: &str) -> Option<&'static str> {
    PATTERNS.into_iter().find(|p| *p == prst)
}

/// Repetitions of the pattern in the picture, and pixels of each point, so that it stays sharp.
const TIMES: u32 = 8;
const SCALE: u32 = 2;

/// Side of the picture as it is repeated, in points.
pub const SIDE: f32 = (8 * TIMES) as f32 * 0.75;
/// How the picture is repeated: each point is a pixel of 96 per inch.
pub const TILE: &str = "<tile sx='50000' sy='50000' algn='tl'/>";

/// The pattern as a picture; `None` if it is not one of these.
pub fn picture(prst: &str, front: Color, behind: Option<Color>) -> Option<Arc<Vec<u8>>> {
    drawn(points(prst)?, front, behind)
}
/// The same, also of those made of lines.
pub fn picture_of_any(prst: &str, front: Color, behind: Option<Color>) -> Option<Arc<Vec<u8>>> {
    drawn(points(prst).or_else(|| ruled(prst))?, front, behind)
}
fn drawn(rows: [u8; 8], front: Color, behind: Option<Color>) -> Option<Arc<Vec<u8>>> {
    let side = 8 * TIMES * SCALE;
    let color = |c: Color| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
    let (on, off) = (color(front), behind.map_or([0; 4], color));
    let px = (0..side * side).flat_map(|i| {
        let (x, y) = (i % side / SCALE % 8, i / side / SCALE % 8);
        if rows[y as usize] >> (7 - x) & 1 == 1 { on } else { off }
    });
    crate::metafile::png_of(side, side, px.collect(), behind.is_none()).map(Arc::new)
}

/// The pattern of a picture made by [`picture`], with its colours, even if another program wrote it again.
pub fn of_picture(b: &[u8]) -> Option<(&'static str, Color, Option<Color>)> {
    let side = 8 * TIMES * SCALE;
    if crate::image_read::dimensions(b)? != (side, side) {
        return None;
    }
    let px = crate::image_read::decode(b)?.to_rgba8();
    let at = |x: u32, y: u32| px.get_pixel(x, y).0;
    let color = |[r, g, b, _]: [u8; 4]| Color::from(r) << 16 | Color::from(g) << 8 | Color::from(b);
    let one = |x: u32, y: u32| at(x * SCALE, y * SCALE);
    // The picture is one square and its copies, and in it there are two colours.
    let first = one(0, 0);
    let other = (0..64).map(|i| one(i % 8, i / 8)).find(|c| *c != first)?;
    let clear = |c: [u8; 4]| c[3] == 0;
    if (0..side * side).any(|i| at(i % side, i / side) != one(i % side / SCALE % 8, i / side / SCALE % 8)) || [first, other].iter().any(|c| !matches!(c[3], 0 | 255)) {
        return None;
    }
    let rows = |front: [u8; 4]| -> Option<[u8; 8]> {
        let mut v = [0; 8];
        for (y, row) in v.iter_mut().enumerate() {
            for x in 0..8 {
                let c = one(x, y as u32);
                if c != first && c != other {
                    return None;
                }
                *row = *row << 1 | (c == front) as u8;
            }
        }
        Some(v)
    };
    [(first, other), (other, first)].into_iter().filter(|(front, _)| !clear(*front)).find_map(|(front, behind)| {
        let r = rows(front)?;
        let prst = PATTERNS.into_iter().find(|p| points(p) == Some(r))?;
        Some((prst, color(front), (!clear(behind)).then(|| color(behind))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_have_as_many_points_as_they_say() {
        for (p, n) in [("pct5", 4), ("pct25", 16), ("pct50", 32), ("pct90", 58)] {
            assert_eq!(points(p).unwrap().iter().map(|r| r.count_ones()).sum::<u32>(), n, "{p}");
        }
        // Half of them is a chessboard.
        assert_eq!(points("pct50").unwrap()[..2].iter().map(|r| r ^ (r << 1 | r >> 7)).collect::<Vec<_>>(), [0xFF, 0xFF]);
        for p in ["pct", "pct0", "pct900", "horz", "", "pct-5"] {
            assert!(points(p).is_none(), "{p}");
        }
    }

    #[test]
    fn those_of_lines_go_where_they_say() {
        let names = "horz ltHorz narHorz dkHorz dashHorz vert ltVert narVert dkVert dashVert upDiag ltUpDiag dkUpDiag wdUpDiag dashUpDiag dnDiag ltDnDiag dkDnDiag wdDnDiag dashDnDiag cross lgGrid smGrid diagCross";
        for p in names.split(' ') {
            assert!(picture_of_any(p, 0, None).is_some() && picture(p, 0, None).is_none(), "{p}");
        }
        // Going up, a row is the one above moved to the left.
        for p in ["upDiag", "ltUpDiag", "dkUpDiag", "wdUpDiag"] {
            let r = ruled(p).unwrap();
            assert!((0..8).all(|i| r[(i + 1) % 8] == r[i].rotate_left(1)), "{p}");
        }
        assert_eq!(ruled("wdDnDiag").unwrap().map(|r| r.count_ones()), [3; 8]);
        assert!(picture_of_any("none", 0, None).is_none());
    }

    #[test]
    fn a_pattern_is_a_picture_with_both_colours() {
        let b = picture("lgCheck", 0xFF0000, Some(0x0000FF)).unwrap();
        assert_eq!(crate::canvas::image_size(&b).map(|s| (s.0, s.1)), Some((128, 128)));
        assert!(PATTERNS.into_iter().all(|p| points(p).is_some()));
        assert!(picture("lgCheck", 0, None).is_some() && picture("none", 0, None).is_none());
    }

    #[test]
    fn a_picture_of_a_pattern_says_which_one_it_is() {
        for p in PATTERNS {
            for behind in [Some(0x0000FF), None] {
                let b = picture(p, 0xFF0000, behind).unwrap();
                let (q, front, back) = of_picture(&b).unwrap();
                // Two of them may be the same points.
                assert_eq!((points(q), front, back), (points(p), 0xFF0000, behind), "{p}");
            }
        }
        assert!(of_picture(b"not a picture").is_none());
    }
}
