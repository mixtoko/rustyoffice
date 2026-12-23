use super::*;

const MP4: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00rest of a sound";
const PROGRAM: &[u8] = b"MZ\x90\x00\x03\x00\x00\x00 this program cannot be run";

fn scratch(name: &str) -> PathBuf {
    let d = testdir::shared_file(&format!("media-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn only_media_with_media_extensions_passes() {
    for part in ["ppt/media/x.exe", "ppt/media/x.desktop", "ppt/media/x", "ppt/media/x.mp4", "Pictures/x.sh"] {
        assert_eq!(safe_extension(part, PROGRAM), None, "{part}");
        assert_eq!(safe_extension(part, b"#!/bin/sh\nrm -rf ~\n"), None, "{part}");
    }
    assert_eq!(safe_extension("ppt/media/media1.mp4", MP4), Some("mp4"));
    assert_eq!(safe_extension("ppt/media/media1.mov", MP4), Some("mov"));
    assert_eq!(safe_extension("ppt/media/media1.mp3", MP3), Some("mp3"));
    // A media file with a dangerous or missing name gets its kind's extension instead.
    assert_eq!(safe_extension("ppt/media/x.exe", MP4), Some("mp4"));
    assert_eq!(safe_extension("ppt/media/x.desktop", MP3), Some("mp3"));
    assert_eq!(safe_extension("ppt/media/x", MP3), Some("mp3"));
    // An allowed extension that does not fit the content is not kept.
    assert_eq!(safe_extension("ppt/media/x.mp3", MP4), Some("mp4"));
    // Every extension ever written is on the list.
    for (_, f) in ALLOWED {
        assert!(ALLOWED.iter().any(|(e, _)| *e == default_ext(*f)));
    }
}

#[test]
fn clips_are_written_privately_and_refused_when_not_media() {
    let d = scratch("write");
    assert_eq!(write_clip_in(&d, "ppt/media/x.exe", PROGRAM), Err(REFUSED.to_string()));
    let f = write_clip_in(&d, "ppt/media/x.exe", MP4).unwrap();
    assert!(f.ends_with(".mp4"), "{f}");
    assert_eq!(std::fs::read(&f).unwrap(), MP4);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // The same clip again is the same file; clearing removes it.
    assert_eq!(write_clip_in(&d, "ppt/media/y.mp4", MP4).unwrap(), f);
    clear_in(&d);
    assert!(!Path::new(&f).exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn planted_links_are_not_followed() {
    let d = scratch("link");
    let victim = scratch("victim-file");
    std::fs::write(&victim, b"precious").unwrap();
    // A link where the clip goes: it is replaced, the file it points at is untouched.
    let f = write_clip_in(&d, "a.mp3", MP3).unwrap();
    std::fs::remove_file(&f).unwrap();
    std::os::unix::fs::symlink(&victim, &f).unwrap();
    let g = write_clip_in(&d, "a.mp3", MP3).unwrap();
    assert_eq!(g, f);
    assert!(!std::fs::symlink_metadata(&g).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
    // The folder itself as a link (another user's planted one) is refused.
    let other = scratch("other-dir");
    std::fs::create_dir_all(&other).unwrap();
    let linked = scratch("linked-dir");
    std::os::unix::fs::symlink(&other, &linked).unwrap();
    assert_eq!(write_clip_in(&linked, "a.mp3", MP3), Err(REFUSED.to_string()));
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    for p in [&d, &other] {
        let _ = std::fs::remove_dir_all(p);
    }
    let _ = std::fs::remove_file(&linked);
    let _ = std::fs::remove_file(&victim);
}
#[test]
fn the_same_clip_from_several_shows_at_once() {
    let d = testdir::TempDir::new("clips-at-once");
    let clip = [MP3, &[7; 300_000]].concat();
    for _ in 0..30 {
        let _ = std::fs::remove_dir_all(&d);
        let files: Vec<_> = std::thread::scope(|s| {
            let v: Vec<_> = (0..8).map(|_| s.spawn(|| {
                let f = write_clip_in(&d, "a.mp3", &clip).unwrap();
                assert_eq!(std::fs::read(&f).unwrap().len(), clip.len());
                f
            })).collect();
            v.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(files.iter().all(|f| *f == files[0]));
        // Nothing else is left.
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }
}
/// Two documents with the same name on their way to other windows: writing one took away the
/// other, that perhaps had not been read yet, or did not manage to be written.
#[test]
fn files_for_other_windows_with_the_same_name() {
    let files: Vec<PathBuf> = std::thread::scope(|s| {
        let v: Vec<_> = (0..8u8).map(|k| s.spawn(move || (0..20).map(|_| write_to_send("Informe.potx", &[k; 9]).unwrap()).collect::<Vec<_>>())).collect();
        v.into_iter().enumerate().flat_map(|(k, h)| {
            let v = h.join().unwrap();
            assert!(v.iter().all(|f| std::fs::read(f).unwrap() == [k as u8; 9]));
            v
        }).collect()
    });
    // It is the name that is seen there.
    assert!(files.iter().all(|f| f.ends_with("Informe.potx")));
    files.iter().for_each(|f| std::fs::remove_dir_all(f.parent().unwrap()).unwrap());
}
