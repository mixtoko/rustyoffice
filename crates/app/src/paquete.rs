//! Package metadata generated from `componente::FICHAS`, so the packages never drift from
//! what the program opens: macOS's Info.plist, the Windows installer's registry entries and
//! shortcuts, and the AppStream file Linux software centres read. Used by `herramientas/paquetes`.
use crate::componente::{Componente, EDITORES, TODOS};

/// Bundle and application id, reverse-DNS from the project's home.
pub const ID: &str = "io.github.mixtoko.rustyoffice";

/// English text for the packages.
fn ingles(c: Componente) -> (&'static str, &'static str) {
    match c {
        Componente::Oficina => ("Office suite launcher", "Create documents and open recent ones"),
        Componente::Folio => ("Word processor", "Text document"),
        Componente::Abaco => ("Spreadsheet", "Spreadsheet"),
        Componente::Proyector => ("Presentations", "Presentation"),
        Componente::Trazo => ("Drawing", "Drawing"),
    }
}

/// System type identifiers that macOS already knows, by extension.
fn uti(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "docx" => "org.openxmlformats.wordprocessingml.document",
        "docm" => "org.openxmlformats.wordprocessingml.document.macroenabled",
        "dotx" => "org.openxmlformats.wordprocessingml.template",
        "dotm" => "org.openxmlformats.wordprocessingml.template.macroenabled",
        "odt" => "org.oasis-open.opendocument.text",
        "ott" => "org.oasis-open.opendocument.text-template",
        "doc" => "com.microsoft.word.doc",
        "dot" => "com.microsoft.word.dot",
        "rtf" => "public.rtf",
        "xlsx" => "org.openxmlformats.spreadsheetml.sheet",
        "xlsm" => "org.openxmlformats.spreadsheetml.sheet.macroenabled",
        "xltx" => "org.openxmlformats.spreadsheetml.template",
        "xltm" => "org.openxmlformats.spreadsheetml.template.macroenabled",
        "ods" => "org.oasis-open.opendocument.spreadsheet",
        "ots" => "org.oasis-open.opendocument.spreadsheet-template",
        "csv" => "public.comma-separated-values-text",
        "tsv" => "public.tab-separated-values-text",
        "xls" => "com.microsoft.excel.xls",
        "pptx" => "org.openxmlformats.presentationml.presentation",
        "pptm" => "org.openxmlformats.presentationml.presentation.macroenabled",
        "ppsx" => "org.openxmlformats.presentationml.slideshow",
        "ppsm" => "org.openxmlformats.presentationml.slideshow.macroenabled",
        "potx" => "org.openxmlformats.presentationml.template",
        "potm" => "org.openxmlformats.presentationml.template.macroenabled",
        "odp" => "org.oasis-open.opendocument.presentation",
        "otp" => "org.oasis-open.opendocument.presentation-template",
        "ppt" => "com.microsoft.powerpoint.ppt",
        "pps" => "com.microsoft.powerpoint.pps",
        "pot" => "com.microsoft.powerpoint.pot",
        "odg" => "org.oasis-open.opendocument.graphics",
        "otg" => "org.oasis-open.opendocument.graphics-template",
        _ => return None,
    })
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// `1.2.3-beta.1` → `1.2.3`: Apple only accepts numbers there.
fn numerica(v: &str) -> String {
    let n: Vec<&str> = v.split(['-', '+']).next().unwrap_or("").split('.').filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).take(3).collect();
    if n.is_empty() { "0.0.0".into() } else { n.join(".") }
}

/// Info.plist of RustyOffice.app. One bundle holds the four components: macOS seals each
/// bundle's executable with its own Info.plist, so separate apps would need four copies of
/// the binary. Every document type is offered in "Open With" without becoming the default.
pub fn info_plist(version: &str) -> String {
    let c = Componente::Oficina;
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n");
    let clave = |s: &mut String, k: &str, v: &str| *s += &format!("\t<key>{k}</key>\n\t<string>{}</string>\n", xml(v));
    clave(&mut s, "CFBundleDevelopmentRegion", "en");
    clave(&mut s, "CFBundleExecutable", c.id());
    clave(&mut s, "CFBundleIdentifier", ID);
    clave(&mut s, "CFBundleInfoDictionaryVersion", "6.0");
    clave(&mut s, "CFBundleName", c.nombre());
    clave(&mut s, "CFBundleDisplayName", c.nombre());
    clave(&mut s, "CFBundleIconFile", c.id());
    clave(&mut s, "CFBundlePackageType", "APPL");
    clave(&mut s, "CFBundleShortVersionString", &numerica(version));
    clave(&mut s, "CFBundleVersion", &numerica(version));
    clave(&mut s, "LSApplicationCategoryType", "public.app-category.productivity");
    clave(&mut s, "LSMinimumSystemVersion", "11.0");
    clave(&mut s, "NSHumanReadableCopyright", "Mozilla Public License 2.0");
    s += "\t<key>NSHighResolutionCapable</key>\n\t<true/>\n\t<key>NSSupportsAutomaticGraphicsSwitching</key>\n\t<true/>\n";
    s += "\t<key>CFBundleDocumentTypes</key>\n\t<array>\n";
    for e in EDITORES {
        let f = e.ficha();
        let rol = if f.crea { "Editor" } else { "Viewer" };
        let utis: Vec<&str> = f.extensiones.iter().filter_map(|x| uti(x)).collect();
        // Known types by identifier; the rest by extension, in an entry of their own
        // (an entry with identifiers ignores its extensions).
        let sueltas: Vec<&str> = f.extensiones.iter().copied().filter(|x| uti(x).is_none()).collect();
        for (k, v) in [("LSItemContentTypes", utis), ("CFBundleTypeExtensions", sueltas)] {
            if v.is_empty() {
                continue;
            }
            s += "\t\t<dict>\n";
            s += &format!("\t\t\t<key>CFBundleTypeName</key>\n\t\t\t<string>{} ({})</string>\n", ingles(e).1, xml(f.nombre));
            s += &format!("\t\t\t<key>CFBundleTypeRole</key>\n\t\t\t<string>{rol}</string>\n");
            s += "\t\t\t<key>LSHandlerRank</key>\n\t\t\t<string>Alternate</string>\n";
            s += &format!("\t\t\t<key>CFBundleTypeIconFile</key>\n\t\t\t<string>{}</string>\n", f.id);
            s += &format!("\t\t\t<key>{k}</key>\n\t\t\t<array>\n");
            for x in v {
                s += &format!("\t\t\t\t<string>{x}</string>\n");
            }
            s += "\t\t\t</array>\n\t\t</dict>\n";
        }
    }
    s += "\t</array>\n</dict>\n</plist>\n";
    s
}

/// Inno Setup lines: a Start menu shortcut per component and "Open with" for every
/// extension (OpenWithProgids), which never takes the default from another program.
pub fn inno() -> String {
    let exe = format!("{}.exe", Componente::Oficina.id());
    let mut s = String::from("; Generated by `rustyoffice --paquete inno`.\n[Icons]\n");
    for c in TODOS {
        let f = c.ficha();
        s += &format!(
            "Name: \"{{autoprograms}}\\{}\"; Filename: \"{{app}}\\{exe}\"; Parameters: \"--componente {}\"; IconFilename: \"{{app}}\\icons\\{}.ico\"; AppUserModelID: \"RustyOffice.{}\"; Comment: \"{}\"\n",
            f.nombre,
            f.id,
            f.id,
            f.id,
            ingles(c).0
        );
    }
    s += "\n[Registry]\n";
    let r = |s: &mut String, clave: &str, nombre: &str, valor: &str, flags: &str| {
        let n = if nombre.is_empty() { String::new() } else { format!("ValueName: \"{nombre}\"; ") };
        *s += &format!("Root: HKA; Subkey: \"Software\\Classes\\{clave}\"; ValueType: string; {n}ValueData: \"{valor}\"{flags}\n");
    };
    r(&mut s, &format!("Applications\\{exe}"), "FriendlyAppName", "RustyOffice", "; Flags: uninsdeletekey");
    for c in EDITORES {
        let f = c.ficha();
        let prog = format!("RustyOffice.{}", f.id);
        r(&mut s, &prog, "", &format!("{} ({})", ingles(c).1, f.nombre), "; Flags: uninsdeletekey");
        r(&mut s, &prog, "AppUserModelID", &prog, "");
        r(&mut s, &format!("{prog}\\DefaultIcon"), "", &format!("{{app}}\\icons\\{}.ico,0", f.id), "");
        r(&mut s, &format!("{prog}\\shell\\open\\command"), "", &format!("\"\"{{app}}\\{exe}\"\" --componente {} \"\"%1\"\"", f.id), "");
        for x in f.extensiones {
            r(&mut s, &format!(".{x}\\OpenWithProgids"), &prog, "", "; Flags: uninsdeletevalue");
            r(&mut s, &format!("Applications\\{exe}\\SupportedTypes"), &format!(".{x}"), "", "");
        }
    }
    s
}

/// AppStream metadata, for software centres and Flatpak.
pub fn metainfo(version: &str) -> String {
    let mimes: Vec<&str> = EDITORES.iter().flat_map(|c| c.ficha().mime.iter().copied()).collect();
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<component type=\"desktop-application\">\n  <id>{ID}</id>\n  <name>RustyOffice</name>\n  <summary>Fast, lightweight office suite for Word, Excel and PowerPoint files</summary>\n  <metadata_license>CC0-1.0</metadata_license>\n  <project_license>MPL-2.0</project_license>\n  <developer id=\"io.github.mixtoko\">\n    <name>mixtoko</name>\n  </developer>\n  <description>\n    <p>RustyOffice opens and edits Word, Excel and PowerPoint files, starts in a few dozen milliseconds and uses no CPU while idle.</p>\n    <p>It comes as RustyWriter (text documents), RustyCalc (spreadsheets), RustyImpress (presentations) and a launcher. It is pre-alpha: keep backups of anything important.</p>\n  </description>\n  <launchable type=\"desktop-id\">{}.desktop</launchable>\n  <url type=\"homepage\">https://github.com/mixtoko/rustyoffice</url>\n  <url type=\"bugtracker\">https://github.com/mixtoko/rustyoffice/issues</url>\n  <categories>\n    <category>Office</category>\n  </categories>\n  <provides>\n",
        Componente::Oficina.id()
    );
    for c in TODOS {
        s += &format!("    <binary>{}</binary>\n", c.id());
    }
    for m in mimes {
        s += &format!("    <mediatype>{}</mediatype>\n", xml(m));
    }
    s += &format!("  </provides>\n  <content_rating type=\"oars-1.1\"/>\n  <releases>\n    <release version=\"{}\" type=\"development\"/>\n  </releases>\n</component>\n", xml(version));
    s
}

/// `--paquete plist|inno|metainfo [VERSION]`.
pub fn generar(a: &[String]) -> Result<(), String> {
    let version = a.get(1).map_or(env!("CARGO_PKG_VERSION"), String::as_str);
    print!(
        "{}",
        match a.first().map(String::as_str) {
            Some("plist") => info_plist(version),
            Some("inno") => inno(),
            Some("metainfo") => metainfo(version),
            _ => return Err("--paquete plist|inno|metainfo [VERSION]".into()),
        }
    );
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn version_para_apple() {
        assert_eq!(numerica("0.1.0-alpha.2"), "0.1.0");
        assert_eq!(numerica("1.2"), "1.2");
        assert_eq!(numerica("x"), "0.0.0");
    }
    #[test]
    fn plist_con_todos_los_tipos() {
        let p = info_plist("0.2.0-beta.1");
        assert!(p.contains("<key>CFBundleExecutable</key>\n\t<string>rustyoffice</string>"));
        assert!(p.contains("<string>0.2.0</string>"));
        for c in EDITORES {
            for x in c.ficha().extensiones {
                let dentro = match uti(x) {
                    Some(u) => p.contains(&format!("<string>{u}</string>")),
                    None => p.contains(&format!("<string>{x}</string>")),
                };
                assert!(dentro, "{x}");
            }
        }
        assert!(!p.contains("<string>Owner</string>") && !p.contains("Default"), "never the default");
        assert_eq!(p.matches("<dict>").count(), p.matches("</dict>").count());
    }
    #[test]
    fn instalador_de_windows() {
        let s = inno();
        assert!(s.contains("Name: \"{autoprograms}\\RustyWriter\"; Filename: \"{app}\\rustyoffice.exe\"; Parameters: \"--componente rustywriter\""));
        assert!(s.contains("Subkey: \"Software\\Classes\\.xlsx\\OpenWithProgids\"; ValueType: string; ValueName: \"RustyOffice.rustycalc\"; ValueData: \"\"; Flags: uninsdeletevalue"));
        assert!(s.contains("ValueData: \"\"\"{app}\\rustyoffice.exe\"\" --componente rustyimpress \"\"%1\"\"\""));
        // Nothing writes the extension's own default value.
        assert!(!s.lines().any(|l| l.contains("Classes\\.") && !l.contains("OpenWithProgids")));
    }
    #[test]
    fn appstream() {
        let m = metainfo("0.1.0");
        assert!(m.contains("<id>io.github.mixtoko.rustyoffice</id>"));
        assert!(m.contains("<binary>rustycalc</binary>"));
        assert!(m.contains("<mediatype>text/csv</mediatype>"));
    }
}
