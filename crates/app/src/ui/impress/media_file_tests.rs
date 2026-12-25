use super::*;

const MP4: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00rest of a sound";
const PROGRAM: &[u8] = b"MZ\x90\x00\x03\x00\x00\x00 this program cannot be run";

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
