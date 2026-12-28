//! The silence that an encoder puts before a sound, when the file says how much it is and the library leaves
//! it: GStreamer 1.28.10 takes it away in an MP4, a WebM or an Ogg, and not in an MP3 nor in what a Matroska file
//! has of AAC, MP3 or AC-3. Everything would be heard that much after its picture.
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// What is looked at of a file, after the tags of an MP3.
const HEAD: u64 = 1 << 20;
/// No encoder puts more, in seconds.
const MOST: f64 = 0.5;

/// In seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Silence {
    pub before: f64,
    /// How long the sound itself is, and all of it with what goes before and after.
    pub long: Option<(f64, f64)>,
}
impl Silence {
    pub fn of(file: &Path) -> Silence {
        let head = |from: u64| -> Option<Vec<u8>> {
            let mut f = std::fs::File::open(file).ok()?;
            f.seek(SeekFrom::Start(from)).ok()?;
            let mut b = vec![];
            f.take(HEAD).read_to_end(&mut b).ok()?;
            Some(b)
        };
        let Some(b) = head(0) else { return Silence::default() };
        let said = match after_tags(&b) {
            0 => in_mp3(&b).or_else(|| in_matroska(&b)),
            n => head(n).and_then(|b| in_mp3(&b)),
        };
        said.filter(|s| s.before > 0. && s.before < MOST).unwrap_or_default()
    }
    /// Takes it away of some samples, unless whoever read them already did.
    pub fn take(&self, v: &mut Vec<i16>, hz: u32) {
        let n = |s: f64| (s * hz as f64).round() as usize;
        let before = n(self.before);
        if let Some((own, all)) = self.long {
            if v.len() + before / 2 < n(all) {
                return;
            }
            v.truncate(before + n(own));
        }
        v.drain(..before.min(v.len()));
    }
}

/// Where the sound begins in a file with an ID3v2 tag.
fn after_tags(b: &[u8]) -> u64 {
    match b.first_chunk::<10>() {
        Some([b'I', b'D', b'3', _, _, flags, n @ ..]) => 10 + n.iter().fold(0, |t, x| t << 7 | (x & 0x7F) as u64) + if flags & 0x10 != 0 { 10 } else { 0 },
        _ => 0,
    }
}
/// The first frame of an MP3 made by LAME, or by those that do as it does, says how many samples are not of it.
fn in_mp3(b: &[u8]) -> Option<Silence> {
    /// What its decoder adds.
    const DECODER: u64 = 529;
    let n32 = |at: usize| b.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64);
    let head = n32(0)?;
    // In step, and of the third layer.
    if head >> 21 != 0x7FF || head >> 17 & 3 != 1 {
        return None;
    }
    let hz = [44_100, 48_000, 32_000].get((head >> 10 & 3) as usize)?;
    let (hz, first) = match head >> 19 & 3 {
        3 => (*hz, true),
        2 => (hz / 2, false),
        0 => (hz / 4, false),
        _ => return None,
    };
    let mono = head >> 6 & 3 == 3;
    let mut at = 4 + match (first, mono) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    if !matches!(b.get(at..at + 4)?, b"Xing" | b"Info") {
        return None;
    }
    let has = n32(at + 4)?;
    at += 8;
    let frames = if has & 1 != 0 { n32(at) } else { None };
    at += [4, 4, 100, 4].iter().enumerate().filter(|(k, _)| has >> k & 1 != 0).map(|(_, n)| n).sum::<usize>();
    // The name of who made it; without it, what comes next is nothing.
    if b.get(at).is_none_or(|c| !c.is_ascii_alphabetic()) {
        return None;
    }
    let v = b.get(at + 21..at + 24)?;
    let (before, after) = ((v[0] as u64) << 4 | v[1] as u64 >> 4, (v[1] as u64 & 15) << 8 | v[2] as u64);
    let secs = |n: u64| n as f64 / hz as f64;
    let long = frames.and_then(|n| {
        let all = n * if first { 1152 } else { 576 };
        Some((secs(all.checked_sub(before + after)?), secs(all)))
    });
    (before > 0).then(|| Silence { before: secs(before + DECODER), long })
}
/// A piece of a Matroska file: its name, what it has and where the next one is. One of a size that is not known
/// goes on to the end.
fn piece(b: &[u8], at: usize) -> Option<(u32, &[u8], usize)> {
    let first = *b.get(at)?;
    let n = first.leading_zeros() as usize + 1;
    if n > 4 {
        return None;
    }
    let name = b.get(at..at + n)?.iter().fold(0, |t, x| t << 8 | *x as u32);
    let at = at + n;
    let first = *b.get(at)?;
    let n = first.leading_zeros() as usize + 1;
    if n > 8 {
        return None;
    }
    let size = b.get(at..at + n)?.iter().fold(0u64, |t, x| t << 8 | *x as u64) & ((1u64 << (7 * n)) - 1);
    let from = at + n;
    let to = if size == (1u64 << (7 * n)) - 1 { b.len() } else { from.saturating_add(usize::try_from(size).ok()?) };
    Some((name, &b[from..to.min(b.len())], to))
}
fn pieces(b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (name, what, to) = piece(b, at)?;
        at = to;
        Some((name, what))
    })
}
/// The first track of sound of a Matroska file says it, in nanoseconds.
fn in_matroska(b: &[u8]) -> Option<Silence> {
    const HEADER: u32 = 0x1A45_DFA3;
    const SEGMENT: u32 = 0x1853_8067;
    const TRACKS: u32 = 0x1654_AE6B;
    const TRACK: u32 = 0xAE;
    const KIND: u32 = 0x83;
    const CODEC: u32 = 0x86;
    const DELAY: u32 = 0x56AA;
    fn of(b: &[u8], n: u32) -> Option<&[u8]> {
        pieces(b).find(|p| p.0 == n).map(|p| p.1)
    }
    if piece(b, 0)?.0 != HEADER {
        return None;
    }
    let track = pieces(of(of(b, SEGMENT)?, TRACKS)?).find(|t| t.0 == TRACK && of(t.1, KIND) == Some(&[2]))?.1;
    // Of the others, whoever reads them already takes it away.
    if !["A_AAC", "A_MPEG/", "A_AC3", "A_EAC3"].iter().any(|n| of(track, CODEC).is_some_and(|c| c.starts_with(n.as_bytes()))) {
        return None;
    }
    let delay = of(track, DELAY).filter(|d| d.len() <= 8)?.iter().fold(0u64, |t, x| t << 8 | *x as u64);
    Some(Silence { before: delay as f64 / 1e9, long: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of LAME with `before` and `after`, of 48 kHz in one channel, for `n` more.
    fn mp3(n: u32, before: u16, after: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xFB, 0x94, 0xC4];
        b.resize(4 + 17, 0);
        b.extend(b"Info\0\0\0\x0F");
        b.extend(n.to_be_bytes());
        b.extend([0; 108]);
        b.extend(b"LAME3.100");
        b.extend([0; 12]);
        b.extend([(before >> 4) as u8, (before << 4) as u8 | (after >> 8) as u8, after as u8]);
        b.resize(384, 0);
        b
    }
    fn piece_of(name: &[u8], b: &[u8]) -> Vec<u8> {
        [name, &(b.len() as u64 | 1 << 56).to_be_bytes(), b].concat()
    }
    fn mkv(codec: &[u8], delay: u32) -> Vec<u8> {
        let track = |kind: u8, codec: &[u8], delay: &[u8]| piece_of(b"\xAE", &[piece_of(b"\x83", &[kind]), piece_of(b"\x86", codec), delay.to_vec()].concat());
        let tracks = piece_of(b"\x16\x54\xAE\x6B", &[track(1, b"V_VP8", &[]), track(2, codec, &piece_of(b"\x56\xAA", &delay.to_be_bytes()))].concat());
        // The size of the segment is not known, as when it is made in one go.
        [piece_of(b"\x1A\x45\xDF\xA3", b"head"), b"\x18\x53\x80\x67\x01\xFF\xFF\xFF\xFF\xFF\xFF\xFF".to_vec(), piece_of(b"\xEC", &[0; 40]), tracks, piece_of(b"\x1F\x43\xB6\x75", &[7; 50])].concat()
    }

    #[test]
    fn what_the_file_says() {
        let d = testdir::TempDir::new("silence");
        std::fs::create_dir_all(d.path()).unwrap();
        let f = d.join("a");
        let of = |b: &[u8]| {
            std::fs::write(&f, b).unwrap();
            Silence::of(&f)
        };
        let s = of(&mp3(85, 576, 1344));
        assert_eq!(s, Silence { before: 1105. / 48_000., long: Some((2., 85. * 0.024)) });
        // After its tag, that may be long.
        let tag = [&b"ID3\x04\0\0\0\x60\0\0"[..], &vec![1; 0x60 << 14]].concat();
        assert_eq!(of(&[tag, mp3(85, 576, 1344)].concat()), s);
        assert_eq!(of(&mkv(b"A_AAC", 21_333_333)), Silence { before: 0.021_333_333, long: None });
        for b in [mkv(b"A_OPUS", 6_500_000), mkv(b"A_AAC", 0), mkv(b"A_AAC", u32::MAX), mp3(85, 0, 0), vec![], b"RIFF".to_vec()] {
            assert_eq!(of(&b), Silence::default());
        }
        for b in [mp3(85, 576, 1344), mkv(b"A_AAC", 21_333_333)] {
            for n in 0..b.len() {
                let _ = (in_mp3(&b[..n]), in_matroska(&b[..n]));
                let mut c = b.clone();
                c[n] ^= 0xFF;
                let _ = (in_mp3(&c), in_matroska(&c), after_tags(&c));
            }
        }
    }
    #[test]
    fn it_is_taken_away_once() {
        let s = Silence { before: 0.01, long: Some((1., 1.03)) };
        let mut v: Vec<i16> = (0..1030).collect();
        s.take(&mut v, 1000);
        assert_eq!((v.len(), v[0]), (1000, 10));
        // Already cut by whoever read it.
        let was = v.clone();
        s.take(&mut v, 1000);
        assert_eq!(v, was);
        let mut v = vec![1; 5];
        Silence { before: 0.01, long: None }.take(&mut v, 1000);
        assert!(v.is_empty());
    }
}
