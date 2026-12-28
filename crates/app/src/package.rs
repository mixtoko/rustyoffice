//! Package metadata generated from `component::COMPONENT_INFO`, so the packages never drift from
//! what the program opens: macOS's Info.plist, the Windows installer's registry entries and
//! shortcuts (Inno Setup and MSI), the list of extensions, and the AppStream file Linux software
//! centres read. Used by `tools/packaging`.
use crate::component::{Component, EDITORS, ALL};

/// Bundle and application id, reverse-DNS from the project's home.
pub const ID: &str = "io.github.mixtoko.rustyoffice";

/// Plain text and web pages: offered in "Open with" under RustyWriter, apart from its own types.
const TEXT_EXTS: &[&str] = &["txt", "text", "md", "markdown", "html", "htm", "xhtml"];

/// Extensions the packages declare for a component.
fn offered(c: Component) -> Vec<&'static str> {
    let mut v = c.token().extensions.to_vec();
    if c == Component::Writer {
        v.extend(TEXT_EXTS.iter().filter(|x| !c.token().extensions.contains(x)));
    }
    // PDF files and pictures open in RustyDraw to be edited. Only in "Open with" on Windows and macOS: Linux
    // desktop files do not get it, where the first program found can end up being the default.
    if c == Component::Draw {
        v.push("pdf");
        v.extend(crate::ui::pictures::IMAGE_EXTENSIONS);
    }
    v
}

/// English text for the packages.
fn english(c: Component) -> (&'static str, &'static str) {
    match c {
        Component::Office => ("Office suite launcher", "Create documents and open recent ones"),
        Component::Writer => ("Word processor", "Text document"),
        Component::Calc => ("Spreadsheet", "Spreadsheet"),
        Component::Impress => ("Presentations", "Presentation"),
        Component::Draw => ("Drawing", "Drawing"),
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
        "odm" => "org.oasis-open.opendocument.text-master",
        "doc" => "com.microsoft.word.doc",
        "dot" => "com.microsoft.word.dot",
        "rtf" => "public.rtf",
        "txt" | "text" => "public.plain-text",
        "html" | "htm" => "public.html",
        "xhtml" => "public.xhtml",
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
        "pdf" => "com.adobe.pdf",
        "png" => "public.png",
        "jpg" | "jpeg" => "public.jpeg",
        "gif" => "com.compuserve.gif",
        "bmp" => "com.microsoft.bmp",
        "webp" => "org.webmproject.webp",
        "tif" | "tiff" => "public.tiff",
        "svg" => "public.svg-image",
        _ => return None,
    })
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// `1.2.3-beta.1` → `1.2.3`: Apple only accepts numbers there.
fn numeric(v: &str) -> String {
    let n: Vec<&str> = v.split(['-', '+']).next().unwrap_or("").split('.').filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).take(3).collect();
    if n.is_empty() { "0.0.0".into() } else { n.join(".") }
}

/// Info.plist of RustyOffice.app. One bundle holds the four components: macOS seals each
/// bundle's executable with its own Info.plist, so separate apps would need four copies of
/// the binary. Every document type is offered in "Open With" without becoming the default.
pub fn info_plist(version: &str) -> String {
    let c = Component::Office;
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n");
    let key = |s: &mut String, k: &str, v: &str| *s += &format!("\t<key>{k}</key>\n\t<string>{}</string>\n", xml(v));
    key(&mut s, "CFBundleDevelopmentRegion", "en");
    key(&mut s, "CFBundleExecutable", c.id());
    key(&mut s, "CFBundleIdentifier", ID);
    key(&mut s, "CFBundleInfoDictionaryVersion", "6.0");
    key(&mut s, "CFBundleName", c.name());
    key(&mut s, "CFBundleDisplayName", c.name());
    key(&mut s, "CFBundleIconFile", c.id());
    key(&mut s, "CFBundlePackageType", "APPL");
    key(&mut s, "CFBundleShortVersionString", &numeric(version));
    key(&mut s, "CFBundleVersion", &numeric(version));
    key(&mut s, "LSApplicationCategoryType", "public.app-category.productivity");
    key(&mut s, "LSMinimumSystemVersion", "11.0");
    key(&mut s, "NSMicrophoneUsageDescription", "To record your voice with a slide show, when you press Record.");
    key(&mut s, "NSHumanReadableCopyright", "Mozilla Public License 2.0");
    s += "\t<key>NSHighResolutionCapable</key>\n\t<true/>\n\t<key>NSSupportsAutomaticGraphicsSwitching</key>\n\t<true/>\n";
    s += "\t<key>CFBundleDocumentTypes</key>\n\t<array>\n";
    for e in EDITORS {
        let f = e.token();
        let role = if f.creates { "Editor" } else { "Viewer" };
        let extensions = offered(e);
        let mut utis: Vec<&str> = extensions.iter().filter_map(|x| uti(x)).collect();
        utis.dedup();
        // Known types by identifier; the rest by extension, in an entry of their own
        // (an entry with identifiers ignores its extensions).
        let loose: Vec<&str> = extensions.iter().copied().filter(|x| uti(x).is_none()).collect();
        for (k, v) in [("LSItemContentTypes", utis), ("CFBundleTypeExtensions", loose)] {
            if v.is_empty() {
                continue;
            }
            s += "\t\t<dict>\n";
            s += &format!("\t\t\t<key>CFBundleTypeName</key>\n\t\t\t<string>{} ({})</string>\n", english(e).1, xml(f.name));
            s += &format!("\t\t\t<key>CFBundleTypeRole</key>\n\t\t\t<string>{role}</string>\n");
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
    let exe = format!("{}.exe", Component::Office.id());
    let mut s = String::from("; Generated by `rustyoffice --package inno`.\n[Icons]\n");
    for c in ALL {
        let f = c.token();
        s += &format!(
            "Name: \"{{autoprograms}}\\{}\"; Filename: \"{{app}}\\{exe}\"; Parameters: \"--component {}\"; IconFilename: \"{{app}}\\icons\\{}.ico\"; AppUserModelID: \"RustyOffice.{}\"; Comment: \"{}\"\n",
            f.name,
            f.id,
            f.id,
            f.id,
            english(c).0
        );
    }
    s += "\n[Registry]\n";
    let r = |s: &mut String, key: &str, name: &str, value: &str, flags: &str| {
        let n = if name.is_empty() { String::new() } else { format!("ValueName: \"{name}\"; ") };
        *s += &format!("Root: HKA; Subkey: \"Software\\Classes\\{key}\"; ValueType: string; {n}ValueData: \"{value}\"{flags}\n");
    };
    r(&mut s, &format!("Applications\\{exe}"), "FriendlyAppName", "RustyOffice", "; Flags: uninsdeletekey");
    for c in EDITORS {
        let f = c.token();
        let prog = format!("RustyOffice.{}", f.id);
        r(&mut s, &prog, "", &format!("{} ({})", english(c).1, f.name), "; Flags: uninsdeletekey");
        r(&mut s, &prog, "AppUserModelID", &prog, "");
        r(&mut s, &format!("{prog}\\DefaultIcon"), "", &format!("{{app}}\\icons\\{}.ico,0", f.id), "");
        r(&mut s, &format!("{prog}\\shell\\open\\command"), "", &format!("\"\"{{app}}\\{exe}\"\" --component {} \"\"%1\"\"", f.id), "");
        for x in offered(c) {
            // The keys that were only there for this go too; undone from the last line to the first.
            for key in [x.to_string(), format!("{x}\\OpenWithProgids")] {
                s += &format!("Root: HKA; Subkey: \"Software\\Classes\\.{key}\"; Flags: uninsdeletekeyifempty\n");
            }
            r(&mut s, &format!(".{x}\\OpenWithProgids"), &prog, "", "; Flags: uninsdeletevalue");
            r(&mut s, &format!("Applications\\{exe}\\SupportedTypes"), &format!(".{x}"), "", "");
        }
    }
    s
}

/// WiX fragment for the MSI: the same shortcuts and "Open with" entries as `inno`. HKMU is
/// HKCU in a per-user installation and HKLM in a per-machine one.
pub fn wix() -> String {
    let exe = format!("{}.exe", Component::Office.id());
    let mut s = String::from("<!-- Generated by tools/packaging/msi.sh from the program. -->\n<Wix xmlns=\"http://wixtoolset.org/schemas/v4/wxs\">\n  <Fragment>\n    <ComponentGroup Id=\"Shortcuts\">\n");
    // One component per entry, each with a registry value as its key path: a shortcut cannot be one.
    for c in ALL {
        let f = c.token();
        s += &format!(
            "      <Component Id=\"Shortcut.{id}\" Directory=\"ProgramMenuFolder\">\n        <Shortcut Id=\"Shortcut.{id}\" Name=\"{}\" Description=\"{}\" Target=\"[INSTALLFOLDER]{exe}\" Arguments=\"--component {id}\" WorkingDirectory=\"INSTALLFOLDER\" Icon=\"{id}.ico\">\n          <ShortcutProperty Key=\"System.AppUserModel.ID\" Value=\"RustyOffice.{id}\" />\n        </Shortcut>\n        <RegistryValue Root=\"HKMU\" Key=\"Software\\RustyOffice\\Installer\\Shortcuts\" Name=\"{id}\" Value=\"1\" Type=\"integer\" KeyPath=\"yes\" />\n      </Component>\n",
            xml(f.name),
            xml(english(c).0),
            id = f.id
        );
    }
    s += "    </ComponentGroup>\n";
    for c in ALL {
        s += &format!("    <Icon Id=\"{0}.ico\" SourceFile=\"$(Src)\\icons\\{0}.ico\" />\n", c.id());
    }
    s += "    <ComponentGroup Id=\"OpenWith\" Directory=\"INSTALLFOLDER\">\n";
    let value = |s: &mut String, key: &str, name: &str, value: &str, key_path: bool| {
        let n = if name.is_empty() { String::new() } else { format!(" Name=\"{name}\"") };
        let k = if key_path { " KeyPath=\"yes\"" } else { "" };
        *s += &format!("        <RegistryValue Root=\"HKMU\" Key=\"Software\\Classes\\{key}\"{n} Value=\"{}\" Type=\"string\"{k} />\n", xml(value));
    };
    // Whole keys of our own go away with their empty subkeys.
    let own_key = |key: &str| format!("        <RegistryKey Root=\"HKMU\" Key=\"Software\\Classes\\{key}\" ForceDeleteOnUninstall=\"yes\" />\n");
    s += "      <Component Id=\"OpenWith.rustyoffice\">\n";
    s += &own_key(&format!("Applications\\{exe}"));
    value(&mut s, &format!("Applications\\{exe}"), "FriendlyAppName", "RustyOffice", true);
    for x in EDITORS.into_iter().flat_map(offered) {
        value(&mut s, &format!("Applications\\{exe}\\SupportedTypes"), &format!(".{x}"), "", false);
    }
    s += "      </Component>\n";
    for c in EDITORS {
        let f = c.token();
        let prog = format!("RustyOffice.{}", f.id);
        s += &format!("      <Component Id=\"OpenWith.{}\">\n", f.id);
        s += &own_key(&prog);
        value(&mut s, &prog, "", &format!("{} ({})", english(c).1, f.name), true);
        value(&mut s, &prog, "AppUserModelID", &prog, false);
        value(&mut s, &format!("{prog}\\DefaultIcon"), "", &format!("[INSTALLFOLDER]icons\\{}.ico,0", f.id), false);
        value(&mut s, &format!("{prog}\\shell\\open\\command"), "", &format!("\"[INSTALLFOLDER]{exe}\" --component {} \"%1\"", f.id), false);
        for x in offered(c) {
            value(&mut s, &format!(".{x}\\OpenWithProgids"), &prog, "", false);
        }
        s += "      </Component>\n";
    }
    s += "    </ComponentGroup>\n  </Fragment>\n</Wix>\n";
    s
}

/// Every declared extension, one per line (winget's `FileExtensions`).
pub fn extensions() -> String {
    EDITORS.into_iter().flat_map(offered).map(|x| format!("{x}\n")).collect()
}

/// What a version that is not a release is (`tools/packaging/version.sh` says the same).
fn stage(version: &str) -> Option<&'static str> {
    let suffix = version.split_once('-')?.1;
    let known = [("alpha", "an alpha"), ("beta", "a beta"), ("rc", "a release candidate")];
    Some(known.into_iter().find(|k| suffix.starts_with(k.0)).map_or("a development build", |k| k.1))
}

/// AppStream metadata, for software centres and Flatpak. `date` (YYYY-MM-DD) is the release's,
/// which AppStream requires; empty, it is left out.
pub fn metainfo(version: &str, date: &str) -> String {
    let stage = stage(version);
    // AppStream sorts `1.0.0-beta` after `1.0.0`, and `1.0.0~beta` before.
    let version = version.replacen('-', "~", 1);
    let warning = stage.map(|s| format!(" It is {s}: keep backups of anything important.")).unwrap_or_default();
    let date = if date.is_empty() { String::new() } else { format!(" date=\"{}\"", xml(date)) };
    let mimes: Vec<&str> = EDITORS.iter().flat_map(|c| c.token().mime.iter().copied()).collect();
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<component type=\"desktop-application\">\n  <id>{ID}</id>\n  <name>RustyOffice</name>\n  <summary>Fast, lightweight office suite for Word, Excel and PowerPoint files</summary>\n  <metadata_license>CC0-1.0</metadata_license>\n  <project_license>MPL-2.0</project_license>\n  <developer id=\"io.github.mixtoko\">\n    <name>mixtoko</name>\n  </developer>\n  <description>\n    <p>RustyOffice opens and edits Word, Excel and PowerPoint files, starts in a few dozen milliseconds and uses no CPU while idle.</p>\n    <p>It comes as RustyWriter (text documents), RustyCalc (spreadsheets), RustyImpress (presentations), RustyDraw (drawings) and a launcher.{warning}</p>\n  </description>\n  <launchable type=\"desktop-id\">{}.desktop</launchable>\n  <url type=\"homepage\">https://github.com/mixtoko/rustyoffice</url>\n  <url type=\"bugtracker\">https://github.com/mixtoko/rustyoffice/issues</url>\n  <categories>\n    <category>Office</category>\n  </categories>\n  <provides>\n",
        Component::Office.id()
    );
    for c in ALL {
        s += &format!("    <binary>{}</binary>\n", c.id());
    }
    for m in mimes {
        s += &format!("    <mediatype>{}</mediatype>\n", xml(m));
    }
    s += &format!("  </provides>\n  <content_rating type=\"oars-1.1\"/>\n  <releases>\n    <release version=\"{}\"{date} type=\"{}\"/>\n  </releases>\n</component>\n", xml(&version), if stage.is_some() { "development" } else { "stable" });
    s
}

/// `--package plist|inno|wix|extensions|metainfo [VERSION [DATE]]`.
pub fn generate(a: &[String]) -> Result<(), String> {
    let version = a.get(1).map_or(env!("CARGO_PKG_VERSION"), String::as_str);
    print!(
        "{}",
        match a.first().map(String::as_str) {
            Some("plist") => info_plist(version),
            Some("inno") => inno(),
            Some("wix") => wix(),
            Some("extensions") => extensions(),
            Some("metainfo") => metainfo(version, a.get(2).map_or("", String::as_str)),
            // How the one that is running was installed, for the tests of the packages.
            Some("installed") => format!("{}\n", crate::updates::installed::kind().name()),
            // What the program tells the installer of a new version, one in each line: for the same tests.
            Some("update") => {
                let f = std::path::Path::new(a.get(1).ok_or("--package update FILE")?);
                let msi = f.extension().is_some_and(|e| e == "msi").then_some(false);
                crate::updates::others::arguments(msi, f).iter().map(|a| format!("{}\n", a.to_string_lossy())).collect()
            }
            _ => return Err("--package plist|inno|wix|extensions|metainfo|installed|update [VERSION|FILE]".into()),
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apple_version() {
        assert_eq!(numeric("0.1.0-alpha.2"), "0.1.0");
        assert_eq!(numeric("1.2"), "1.2");
        assert_eq!(numeric("x"), "0.0.0");
    }
    #[test]
    fn plist_with_all_types() {
        let p = info_plist("0.2.0-beta.1");
        assert!(p.contains("<key>CFBundleExecutable</key>\n\t<string>rustyoffice</string>"));
        assert!(p.contains("<string>0.2.0</string>"));
        for c in EDITORS {
            for x in offered(c) {
                let inside = match uti(x) {
                    Some(u) => p.contains(&format!("<string>{u}</string>")),
                    None => p.contains(&format!("<string>{x}</string>")),
                };
                assert!(inside, "{x}");
            }
        }
        assert!(!p.contains("<string>Owner</string>") && !p.contains("Default"), "never the default");
        assert_eq!(p.matches("<dict>").count(), p.matches("</dict>").count());
    }
    #[test]
    fn windows_installer() {
        let s = inno();
        assert!(s.contains("Name: \"{autoprograms}\\RustyWriter\"; Filename: \"{app}\\rustyoffice.exe\"; Parameters: \"--component rustywriter\""));
        assert!(s.contains("Subkey: \"Software\\Classes\\.xlsx\\OpenWithProgids\"; ValueType: string; ValueName: \"RustyOffice.rustycalc\"; ValueData: \"\"; Flags: uninsdeletevalue"));
        assert!(s.contains("ValueData: \"\"\"{app}\\rustyoffice.exe\"\" --component rustyimpress \"\"%1\"\"\""));
        // Nothing writes the extension's own default value.
        assert!(!s.lines().any(|l| l.contains("Classes\\.") && !l.contains("OpenWithProgids") && l.contains("Value")));
    }
    #[test]
    fn msi() {
        let s = wix();
        assert!(s.contains("Key=\"Software\\Classes\\.xlsx\\OpenWithProgids\" Name=\"RustyOffice.rustycalc\" Value=\"\" Type=\"string\""));
        // PDF and pictures only in "Open with", under RustyDraw.
        assert!(s.contains("Key=\"Software\\Classes\\.png\\OpenWithProgids\" Name=\"RustyOffice.rustydraw\""));
        assert!(!crate::component::desktop_entry(Component::Draw, "rustydraw").contains("image/"));
        assert!(s.contains("Key=\"Software\\Classes\\.pdf\\OpenWithProgids\" Name=\"RustyOffice.rustydraw\""));
        assert!(s.contains("Value=\"&quot;[INSTALLFOLDER]rustyoffice.exe&quot; --component rustyimpress &quot;%1&quot;\""));
        // Nothing writes the extension's own default value.
        assert!(!s.lines().any(|l| l.contains("Classes\\.") && !l.contains("OpenWithProgids")));
        assert_eq!(s.matches("<Component ").count(), s.matches("KeyPath=").count(), "one key path per component");
        assert_eq!(s.matches("<Shortcut ").count(), ALL.len());
        // Both installers offer the same types.
        let progids = |t: &str| t.matches("\\OpenWithProgids").count();
        assert_eq!(progids(&s), inno().matches("Flags: uninsdeletevalue").count());
        assert_eq!(progids(&s), extensions().lines().count());
    }
    #[test]
    fn one_owner_per_extension() {
        let e = extensions();
        let mut v: Vec<&str> = e.lines().collect();
        for x in ["rtf", "txt", "md", "html", "tsv", "xlsb", "ott", "potm"] {
            assert!(v.contains(&x), "{x}");
        }
        let n = v.len();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), n);
    }
    #[test]
    fn appstream() {
        let m = metainfo("0.1.0", "2026-12-18");
        assert!(m.contains("<id>io.github.mixtoko.rustyoffice</id>"));
        assert!(m.contains("<release version=\"0.1.0\" date=\"2026-12-18\" type=\"stable\"/>") && !m.contains("keep backups"));
        assert!(m.contains("<binary>rustycalc</binary>"));
        assert!(m.contains("<mediatype>text/csv</mediatype>"));
        for (version, written, what) in [
            ("0.13.0-alpha", "0.13.0~alpha", "an alpha"),
            ("0.14.0-beta", "0.14.0~beta", "a beta"),
            ("1.0.0-rc.1", "1.0.0~rc.1", "a release candidate"),
            ("1.0.0-dev.1a2b3c4d", "1.0.0~dev.1a2b3c4d", "a development build"),
        ] {
            let m = metainfo(version, "");
            assert!(m.contains(&format!("<release version=\"{written}\" type=\"development\"/>")), "{m}");
            assert!(m.contains(&format!("a launcher. It is {what}: keep backups")), "{m}");
        }
    }
}
