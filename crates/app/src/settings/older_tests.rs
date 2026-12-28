//! Files of the user as other versions wrote them: all that was chosen is still read, and what this
//! version does not know is there for the one that does.
use super::*;
use crate::recovery::Store;

/// Runs with the settings of the program in a folder of its own.
fn with_folder(f: impl FnOnce(&Path)) {
    let d = testdir::TempDir::new("older-settings");
    HERE.set(Some(d.to_path_buf()));
    f(&d);
    HERE.set(None);
}

#[test]
fn settings_of_each_version() {
    with_folder(|d| {
        let p = d.join("ajustes");
        // 0.1.0, with its first line in Spanish.
        std::fs::write(&p, "# Preferencias de Oficina (Folio, Ábaco y Proyector)\nfuente=Liberation Serif\nguardar_automaticamente=si\nidioma=ca-ES\nnombre=Ana Pérez\nrecuperacion_minutos=0\ntam=12,5\nunidades=pulgadas\n").unwrap();
        let a = current();
        assert_eq!((a.font().as_str(), a.autosave(), a.lang().as_str(), a.name().as_str(), a.minutes(), a.size(), a.units()), ("Liberation Serif", true, "ca-ES", "Ana Pérez", 0, 12.5, Units::Inches));
        // 0.9.0: one format for all the kinds, before there was one for each.
        std::fs::write(&p, "# RustyOffice settings\ncopia_al_guardar=si\nformato=odf\nremitente=Ana\\nCalle 1\n").unwrap();
        let a = current();
        assert!(a.backup() && NewOf::ALL.iter().all(|k| a.opendocument(*k)));
        assert_eq!(a.lines("remitente").as_deref(), Some("Ana\nCalle 1"));
        // What a later version keeps is still there after changing something with this one.
        std::fs::write(&p, "# RustyOffice settings\natajos=microsoft\nde_otra_version=a=b\nescala_interfaz=125\n").unwrap();
        change(|a| a.set("tam", "14")).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# RustyOffice settings\natajos=microsoft\nde_otra_version=a=b\nescala_interfaz=125\ntam=14\n");
    });
}
/// Changing one thing never leaves the file with less than it had.
#[test]
fn a_file_that_is_not_right_is_not_emptied() {
    with_folder(|d| {
        let p = d.join("ajustes");
        std::fs::write(&p, b"fuente=Arial\nnombre=Jos\xe9\n").unwrap();
        assert_eq!(current().font(), "Arial");
        change(|a| a.set("tam", "14")).unwrap();
        assert_eq!((current().font().as_str(), current().size()), ("Arial", 14.));
        // Too large to be read whole.
        let large = format!("fuente=Arial\n#{}\n", "x".repeat(MAX_FILE as usize));
        std::fs::write(&p, &large).unwrap();
        assert!(change(|a| a.set("tam", "14")).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), large);
        std::fs::remove_file(&p).unwrap();
        // There, but it cannot be read.
        std::fs::create_dir(&p).unwrap();
        assert!(change(|a| a.set("tam", "14")).is_err());
    });
}
#[cfg(unix)]
#[test]
fn a_link_stays_a_link() {
    with_folder(|d| {
        let real = d.join("elsewhere");
        std::fs::write(&real, "fuente=Arial\n").unwrap();
        std::os::unix::fs::symlink("elsewhere", d.join("ajustes")).unwrap();
        change(|a| a.set("tam", "14")).unwrap();
        assert!(d.join("ajustes").is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "# RustyOffice settings\nfuente=Arial\ntam=14\n");
    });
}
/// The theme and the donate banner share a file.
#[test]
fn the_theme_leaves_the_rest() {
    with_folder(|d| {
        let p = d.join("tema");
        std::fs::write(&p, "oscuro\naviso_donar=no\n").unwrap();
        assert_eq!(theme(), Some(true));
        set_theme(Some(false));
        assert_eq!((theme(), std::fs::read_to_string(&p).unwrap()), (Some(false), "aviso_donar=no\nclaro\n".into()));
        set_theme(None);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "aviso_donar=no\n");
    });
}
/// Copies that 0.1.0 left when it closed badly: by the number of its process, which is no longer there.
#[test]
fn recovery_copies_of_the_first_version() {
    let base = testdir::TempDir::new("older-recovery");
    let former = base.join("oficina/recuperacion");
    std::fs::create_dir_all(&former).unwrap();
    // No system has a process with this number.
    let pid = u32::MAX - 1;
    std::fs::write(former.join(format!("sesion-{pid}")), format!("pid={pid}\ninicio=1\n")).unwrap();
    std::fs::write(former.join(format!("{pid}-3.docx")), "the copy").unwrap();
    std::fs::write(former.join(format!("{pid}-3.info")), "# Preferencias de Oficina (Folio, Ábaco y Proyector)\next=docx\nfecha=1797595200\nruta=/d/carta.docx\nsello=1797595100 5 9000\ntitulo=carta.docx\n").unwrap();
    let dir = crate::component::folder(&base).join("recuperacion");
    let mut now = Store::new(dir);
    let found = now.orphans();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].info.path.as_path(), found[0].info.title.as_str(), found[0].info.stamp.map(|s| s.1)), (Path::new("/d/carta.docx"), "carta.docx", Some(9000)));
    assert_eq!(now.adopt(&found[0], 1).unwrap(), b"the copy");
}
