//! Handing a clip to the system's player safely. The file comes from an untrusted document, and
//! the player is reached through the desktop's "open" (xdg-open, `open`, ShellExecute), which runs
//! programs and scripts by their extension. So:
//! - the extension is chosen here from a fixed list of media formats, and the bytes must start
//!   like that kind of media; anything else is refused;
//! - the file goes to a private per-user folder (0700, owned by the user, not a link), created
//!   with `create_new` so no planted link is followed;
//! - old clips are removed when a show starts.
use std::io::Write;
use std::path::{Path, PathBuf};

/// Kinds of media container, told by their first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// ISO base media (MP4, MOV, M4A, 3GP).
    Iso,
    Avi,
    Wav,
    /// Windows Media (ASF).
    Asf,
    /// Matroska and WebM.
    Ebml,
    Ogg,
    Flac,
    /// MPEG program stream.
    Mpeg,
    /// MP3 or AAC (ADTS), with or without an ID3 tag.
    Mp3,
    Aiff,
    Midi,
}

/// Every extension a clip may have, with its kind. Nothing else is ever written.
const ALLOWED: &[(&str, Family)] = &[
    ("mp4", Family::Iso),
    ("m4v", Family::Iso),
    ("mov", Family::Iso),
    ("3gp", Family::Iso),
    ("m4a", Family::Iso),
    ("avi", Family::Avi),
    ("wmv", Family::Asf),
    ("asf", Family::Asf),
    ("wma", Family::Asf),
    ("mkv", Family::Ebml),
    ("webm", Family::Ebml),
    ("mpg", Family::Mpeg),
    ("mpeg", Family::Mpeg),
    ("ogv", Family::Ogg),
    ("ogg", Family::Ogg),
    ("oga", Family::Ogg),
    ("opus", Family::Ogg),
    ("mp3", Family::Mp3),
    ("aac", Family::Mp3),
    ("wav", Family::Wav),
    ("flac", Family::Flac),
    ("aif", Family::Aiff),
    ("aiff", Family::Aiff),
    ("mid", Family::Midi),
    ("midi", Family::Midi),
];
/// The extension used for a kind when the part's own does not fit.
fn default_ext(f: Family) -> &'static str {
    match f {
        Family::Iso => "mp4",
        Family::Avi => "avi",
        Family::Wav => "wav",
        Family::Asf => "wmv",
        Family::Ebml => "mkv",
        Family::Ogg => "ogg",
        Family::Flac => "flac",
        Family::Mpeg => "mpg",
        Family::Mp3 => "mp3",
        Family::Aiff => "aiff",
        Family::Midi => "mid",
    }
}

pub(in crate::ui) const REFUSED: &str = "Este vídeo o sonido no se puede reproducir por seguridad";

/// The kind of media the bytes start like, if any.
fn sniff(b: &[u8]) -> Option<Family> {
    let at = |i: usize, s: &[u8]| b.get(i..i + s.len()) == Some(s);
    if b.len() >= 12 && [&b"ftyp"[..], b"moov", b"mdat", b"wide", b"free", b"skip", b"pnot"].iter().any(|s| at(4, s)) {
        return Some(Family::Iso);
    }
    if at(0, b"RIFF") && at(8, b"AVI ") {
        return Some(Family::Avi);
    }
    if at(0, b"RIFF") && at(8, b"WAVE") {
        return Some(Family::Wav);
    }
    if at(0, &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        return Some(Family::Asf);
    }
    if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(Family::Ebml);
    }
    if at(0, b"OggS") {
        return Some(Family::Ogg);
    }
    if at(0, b"fLaC") {
        return Some(Family::Flac);
    }
    if at(0, &[0, 0, 1, 0xBA]) || at(0, &[0, 0, 1, 0xB3]) {
        return Some(Family::Mpeg);
    }
    if at(0, b"ID3") || (b.len() >= 4 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0) {
        return Some(Family::Mp3);
    }
    if at(0, b"FORM") && (at(8, b"AIFF") || at(8, b"AIFC")) {
        return Some(Family::Aiff);
    }
    if at(0, b"MThd") {
        return Some(Family::Midi);
    }
    None
}

/// The extension the clip is written with: the part's own if it is an allowed media extension
/// that fits the content, else the content's usual one. None if the content is no known media.
pub(in crate::ui) fn safe_extension(part: &str, bytes: &[u8]) -> Option<&'static str> {
    let fam = sniff(bytes)?;
    let name = part.rsplit('/').next().unwrap_or(part);
    let own = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase());
    let own = own.and_then(|e| ALLOWED.iter().find(|(x, f)| *x == e && *f == fam)).map(|x| x.0);
    Some(own.unwrap_or_else(|| default_ext(fam)))
}

/// The private folder for clips: under XDG_RUNTIME_DIR or the user's cache folder.
fn base_dir() -> Option<PathBuf> {
    folder("rustyoffice-media")
}
fn folder(name: &str) -> Option<PathBuf> {
    // The tests' clips go with the tests' folder, not into the user's runtime folder.
    #[cfg(test)]
    let d = Some(testdir::shared().join(name));
    #[cfg(not(test))]
    let d = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(crate::platform::base_cache)
        .map(|p| p.join(name));
    d
}
/// Creates (or checks) the folder: a real folder, the user's own and only theirs.
fn private_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        if let Some(p) = dir.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
        let m = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc::getuid() };
        if !m.file_type().is_dir() || m.uid() != uid {
            return Err(REFUSED.into());
        }
        if m.mode() & 0o077 != 0 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let m = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
        if !m.file_type().is_dir() {
            return Err(REFUSED.into());
        }
    }
    Ok(())
}

/// Writes a clip for the player and gives its path, or refuses it.
pub(in crate::ui) fn write_clip(part: &str, bytes: &[u8]) -> Result<String, String> {
    let dir = base_dir().ok_or("no hay dónde dejar el vídeo o sonido")?;
    write_clip_in(&dir, part, bytes)
}
pub(in crate::ui) fn write_clip_in(dir: &Path, part: &str, bytes: &[u8]) -> Result<String, String> {
    let ext = safe_extension(part, bytes).ok_or(REFUSED)?;
    private_dir(dir)?;
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    let f = dir.join(format!("{:016x}.{ext}", h.finish()));
    // The same clip already written (a plain file of ours with that size) is used again;
    // anything else there goes, a link included (replacing a link never touches its target).
    let there = || std::fs::symlink_metadata(&f).is_ok_and(|m| m.file_type().is_file() && m.len() == bytes.len() as u64);
    if !there() {
        // Another show may be writing the same one: nobody sees it half written.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let own = dir.join(format!("{:016x}-{}-{n}.tmp", h.finish(), std::process::id()));
        write_new(&own, bytes)?;
        // If the other one ended first, its file stays: on Windows, whoever opens it while it is being
        // replaced is told that it cannot. A link never replaces what is there.
        if std::fs::hard_link(&own, &f).is_ok() || there() {
            let _ = std::fs::remove_file(&own);
        } else if let Err(e) = std::fs::rename(&own, &f) {
            let _ = std::fs::remove_file(&own);
            // On Windows, one that is playing cannot be replaced, nor has to be.
            if !there() {
                return Err(e.to_string());
            }
        }
    }
    Ok(f.to_string_lossy().into_owned())
}
/// How long a file for another window is kept: that window reads it when it opens.
const SENT: std::time::Duration = std::time::Duration::from_secs(600);

/// Writes a file made here for another window of the program. `name` has no folders. Each one goes
/// in a folder of its own: another with the same name may still have to be read.
pub(in crate::ui) fn write_to_send(name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = folder("rustyoffice-sent").ok_or("no hay dónde dejar el archivo")?;
    private_dir(&dir)?;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten().take(10_000) {
        if let Some(m) = e.metadata().ok().filter(|m| m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|t| t > SENT))) {
            let _ = if m.is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        }
    }
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // Of another process that had this number, there may be one.
    for _ in 0..1000 {
        let own = dir.join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        match std::fs::create_dir(&own) {
            Ok(()) => {
                let f = own.join(name);
                write_new(&f, bytes)?;
                return Ok(f);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no hay dónde dejar el archivo".into())
}
fn write_new(f: &Path, bytes: &[u8]) -> Result<(), String> {
    // `create_new` fails on anything already there, links too: nothing outside is written.
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(f).and_then(|mut w| w.write_all(bytes)).map_err(|e| {
        let _ = std::fs::remove_file(f);
        e.to_string()
    })
}
/// Removes the clips of earlier shows (a player that still has one open keeps reading it).
#[cfg_attr(test, allow(dead_code))]
pub(in crate::ui) fn clear_clips() {
    let Some(dir) = base_dir() else { return };
    clear_in(&dir);
}
fn clear_in(dir: &Path) {
    let Ok(m) = std::fs::symlink_metadata(dir) else { return };
    if !m.file_type().is_dir() {
        return;
    }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().take(10_000) {
        if e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
#[path = "media_file_tests.rs"]
mod tests;
