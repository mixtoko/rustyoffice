//! Printing on Windows: the printers the spooler knows, and jobs drawn by the program itself. The
//! pages are painted by the same code as the screen, at the printer's resolution, and copied to
//! its device context strip by strip (`ui::strips`); copies, sides, colour, paper and tray go in
//! the DEVMODE, which the driver itself completes. No dialog of the system is shown.
//!
//! Only std and raw calls, so it also builds (unlinked) on other systems with
//! `RUSTFLAGS="--cfg clip_check" cargo check`, which is how it is type-checked off Windows.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::ui::printer::{Failure, Paper, Printer, Printers, Sides, Submission, Tray};
use crate::ui::strips::{self, Sink};
use std::ffi::c_void;
use std::path::Path;

type Handle = *mut c_void;

/// The public part of a DEVMODE, as far as it is used here; drivers keep their own data after it.
#[repr(C)]
struct DevMode {
    device: [u16; 32],
    spec: u16,
    driver: u16,
    size: u16,
    extra: u16,
    fields: u32,
    orientation: i16,
    paper: i16,
    length: i16,
    width: i16,
    scale: i16,
    copies: i16,
    source: i16,
    quality: i16,
    color: i16,
    duplex: i16,
    y_resolution: i16,
    tt_option: i16,
    collate: i16,
    form: [u16; 32],
}
#[repr(C)]
struct PrinterInfo4 {
    name: *const u16,
    server: *const u16,
    attributes: u32,
}
#[repr(C)]
struct DocInfo {
    size: i32,
    name: *const u16,
    output: *const u16,
    kind: *const u16,
    flags: u32,
}
#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image: u32,
    x_per_meter: i32,
    y_per_meter: i32,
    used: u32,
    important: u32,
}

#[cfg_attr(windows, link(name = "winspool"))]
extern "system" {
    fn EnumPrintersW(flags: u32, name: *const u16, level: u32, buf: *mut u8, size: u32, needed: *mut u32, count: *mut u32) -> i32;
    fn GetDefaultPrinterW(name: *mut u16, len: *mut u32) -> i32;
    fn OpenPrinterW(name: *const u16, h: *mut Handle, defaults: *const c_void) -> i32;
    fn ClosePrinter(h: Handle) -> i32;
    fn GetPrinterW(h: Handle, level: u32, buf: *mut u8, size: u32, needed: *mut u32) -> i32;
    fn DocumentPropertiesW(window: Handle, printer: Handle, name: *const u16, out: *mut DevMode, input: *const DevMode, mode: u32) -> i32;
    fn DeviceCapabilitiesW(name: *const u16, port: *const u16, what: u16, out: *mut u16, mode: *const DevMode) -> i32;
}
#[cfg_attr(windows, link(name = "gdi32"))]
extern "system" {
    fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, mode: *const DevMode) -> Handle;
    fn ResetDCW(dc: Handle, mode: *const DevMode) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn GetDeviceCaps(dc: Handle, what: i32) -> i32;
    fn StartDocW(dc: Handle, info: *const DocInfo) -> i32;
    fn EndDoc(dc: Handle) -> i32;
    fn AbortDoc(dc: Handle) -> i32;
    fn StartPage(dc: Handle) -> i32;
    fn EndPage(dc: Handle) -> i32;
    fn SetStretchBltMode(dc: Handle, mode: i32) -> i32;
    fn StretchDIBits(dc: Handle, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void, info: *const BitmapInfo, usage: u32, rop: u32) -> i32;
}

const DC_PAPERS: u16 = 2;
const DC_BINS: u16 = 6;
const DC_BINNAMES: u16 = 12;
const DC_COPIES: u16 = 18;
const DC_COLLATE: u16 = 22;
// Which fields of the DEVMODE say something.
const DM_ORIENTATION: u32 = 0x1;
const DM_PAPERSIZE: u32 = 0x2;
const DM_PAPERLENGTH: u32 = 0x4;
const DM_PAPERWIDTH: u32 = 0x8;
const DM_COPIES: u32 = 0x100;
const DM_DEFAULTSOURCE: u32 = 0x200;
const DM_COLOR: u32 = 0x800;
const DM_DUPLEX: u32 = 0x1000;
const DM_COLLATE: u32 = 0x8000;
const DM_FORMNAME: u32 = 0x1_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().filter(|c| *c != 0).chain([0]).collect()
}
/// The text up to its NUL.
fn text(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}
/// # Safety
/// `p` is null or a NUL-terminated string.
unsafe fn text_at(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let n = (0..4096).find(|i| *p.add(*i) == 0).unwrap_or(0);
    text(std::slice::from_raw_parts(p, n))
}
fn failure() -> String {
    std::io::Error::last_os_error().to_string()
}

/// A printer opened in the spooler, closed on drop.
struct Open(Handle);
impl Open {
    fn new(name: &[u16]) -> Option<Open> {
        let mut h = std::ptr::null_mut();
        // SAFETY: NUL-terminated name; the handle is only kept if the call succeeds.
        let good = unsafe { OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) } != 0 && !h.is_null();
        // Only made when it is good: dropping it closes it.
        good.then(|| Open(h))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened in `new` and closed once.
        unsafe { ClosePrinter(self.0) };
    }
}

fn state(status: u32) -> &'static str {
    // Paused, error, jam, no paper, paper problem, offline, not available, door open.
    const STOPPED: u32 = 0x1 | 0x2 | 0x8 | 0x10 | 0x40 | 0x80 | 0x1000 | 0x40_0000;
    match status {
        s if s & STOPPED != 0 => "parada",
        s if s & 0x400 != 0 => "imprimiendo",
        _ => "lista",
    }
}

/// The printers of this machine and the ones it is connected to, the default one first.
pub fn printers() -> Printers {
    // 2 | 4: local and connected. Level 4 comes from the registry: it never waits for the network.
    const WHICH: u32 = 2 | 4;
    let (mut needed, mut count) = (0u32, 0u32);
    // SAFETY: an empty buffer only asks for the size.
    unsafe { EnumPrintersW(WHICH, std::ptr::null(), 4, std::ptr::null_mut(), 0, &mut needed, &mut count) };
    let mut list = vec![];
    if needed > 0 {
        // Of eight-byte words, so that the pointers inside are aligned; with room for one more.
        let mut buf = vec![0u64; needed as usize / 8 + 64];
        let size = (buf.len() * 8) as u32;
        // SAFETY: the buffer has the size given and outlives the entries read from it.
        unsafe {
            if EnumPrintersW(WHICH, std::ptr::null(), 4, buf.as_mut_ptr().cast(), size, &mut needed, &mut count) == 0 {
                return Printers { failure: Some(failure()), ..Default::default() };
            }
            let v = std::slice::from_raw_parts(buf.as_ptr().cast::<PrinterInfo4>(), count.min(200) as usize);
            for p in v {
                let name = text_at(p.name);
                // Asking a printer of another computer how it is could take many seconds.
                let local = p.attributes & 0x40 != 0;
                let state = if local { status(&name).map(|s| state(s).to_string()) } else { None };
                if !name.is_empty() {
                    list.push(Printer { name, state });
                }
            }
        }
    }
    let mut name = [0u16; 512];
    let mut len = name.len() as u32;
    // SAFETY: the buffer has the length given.
    let default = (unsafe { GetDefaultPrinterW(name.as_mut_ptr(), &mut len) } != 0).then(|| text(&name)).filter(|n| list.iter().any(|p| &p.name == n));
    if let Some(i) = default.as_ref().and_then(|d| list.iter().position(|p| &p.name == d)) {
        let p = list.remove(i);
        list.insert(0, p);
    }
    Printers { list, default, failure: None }
}
fn status(name: &str) -> Option<u32> {
    let p = Open::new(&wide(name))?;
    let (mut s, mut needed) = (0u32, 0u32);
    // SAFETY: level 6 is a single DWORD.
    (unsafe { GetPrinterW(p.0, 6, (&mut s as *mut u32).cast(), 4, &mut needed) } != 0).then_some(s)
}

/// One capability that is a number.
fn capability(name: &[u16], what: u16) -> i32 {
    // SAFETY: NUL-terminated name; without a buffer only the number comes back (-1 if it fails).
    unsafe { DeviceCapabilitiesW(name.as_ptr(), std::ptr::null(), what, std::ptr::null_mut(), std::ptr::null()) }
}
/// A capability that is a list of `each` words per item. The driver writes as many as it said,
/// with some room in case it now says more.
fn capability_list(name: &[u16], what: u16, each: usize) -> Vec<u16> {
    let n = capability(name, what).clamp(0, 1000) as usize;
    if n == 0 {
        return vec![];
    }
    let mut v = vec![0u16; (n + 64) * each];
    // SAFETY: room for more items than were announced.
    let r = unsafe { DeviceCapabilitiesW(name.as_ptr(), std::ptr::null(), what, v.as_mut_ptr(), std::ptr::null()) };
    v.truncate(r.clamp(0, n as i32) as usize * each);
    v
}
/// The paper trays, as the driver names them.
pub fn trays(printer: &str) -> Vec<Tray> {
    let n = wide(printer);
    let (ids, names) = (capability_list(&n, DC_BINS, 1), capability_list(&n, DC_BINNAMES, 24));
    ids.iter().zip(names.chunks_exact(24)).map(|(id, s)| Tray { id: id.to_string(), name: text(s).trim().to_string() }).filter(|t| !t.name.is_empty()).take(64).collect()
}

/// The DMPAPER_ number of a paper.
fn paper_number(p: Paper) -> i16 {
    match p {
        Paper::Letter => 1,
        Paper::Legal => 5,
        Paper::A3 => 8,
        Paper::A4 => 9,
        Paper::A5 => 11,
        // ISO B5 is only listed as an envelope (DMPAPER_ENV_B5); 13 is the Japanese one.
        Paper::B5 => 34,
    }
}

/// The settings of a job: the driver's own ones, with what was chosen on top.
struct Settings {
    /// Of eight-byte words, for the alignment.
    buf: Vec<u64>,
}
impl Settings {
    fn new(p: &Open, name: &[u16]) -> Result<Settings, String> {
        let null = std::ptr::null_mut();
        // SAFETY: mode 0 only asks for the size.
        let size = unsafe { DocumentPropertiesW(null, p.0, name.as_ptr(), std::ptr::null_mut(), std::ptr::null(), 0) };
        if size < std::mem::size_of::<DevMode>() as i32 {
            return Err(failure());
        }
        let mut s = Settings { buf: vec![0; size as usize / 8 + 1] };
        // SAFETY: the buffer has the size the driver asked for. 2 = DM_OUT_BUFFER, 1 = IDOK.
        if unsafe { DocumentPropertiesW(null, p.0, name.as_ptr(), s.buf.as_mut_ptr().cast(), std::ptr::null(), 2) } != 1 {
            return Err(failure());
        }
        Ok(s)
    }
    fn mode(&mut self) -> &mut DevMode {
        // SAFETY: at least as large as a DEVMODE (checked in `new`), aligned and initialised.
        unsafe { &mut *self.buf.as_mut_ptr().cast() }
    }
    fn ptr(&self) -> *const DevMode {
        self.buf.as_ptr().cast()
    }
    /// Lets the driver put its own part in agreement with what was changed.
    fn agree(&mut self, p: &Open, name: &[u16]) {
        let mut out = vec![0u64; self.buf.len()];
        // SAFETY: two buffers of the size the driver asked for. 8 | 2: from one to the other.
        if unsafe { DocumentPropertiesW(std::ptr::null_mut(), p.0, name.as_ptr(), out.as_mut_ptr().cast(), self.ptr(), 8 | 2) } == 1 {
            self.buf = out;
        }
    }
}
/// Writes the choices in the DEVMODE. `papers`: the ones the printer says it has.
fn choose(m: &mut DevMode, e: &Submission, papers: &[u16], copies: u32) {
    let n = paper_number(e.paper);
    // A form chosen by name in the driver would win over the paper.
    m.fields &= !DM_FORMNAME;
    m.fields |= DM_COPIES | DM_COLLATE | DM_COLOR | DM_DUPLEX;
    if papers.is_empty() || papers.contains(&(n as u16)) {
        m.fields = m.fields & !(DM_PAPERLENGTH | DM_PAPERWIDTH) | DM_PAPERSIZE;
        m.paper = n;
    } else {
        // By its size, in tenths of a millimetre, always in portrait.
        let (w, h) = e.paper.sizes();
        m.fields = m.fields & !DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH;
        m.paper = 0;
        (m.width, m.length) = ((w / 72. * 254.).round() as i16, (h / 72. * 254.).round() as i16);
    }
    m.copies = copies as i16;
    m.collate = e.interleaved as i16;
    m.color = if e.grey { 1 } else { 2 };
    m.duplex = match e.faces {
        Sides::OneCell => 1,
        // DMDUP_VERTICAL is by the long edge.
        Sides::LongEdge => 2,
        Sides::ShortEdge => 3,
    };
    if let Some(t) = e.tray.as_ref().and_then(|t| t.parse::<u16>().ok()) {
        m.fields |= DM_DEFAULTSOURCE;
        m.source = t as i16;
    }
}
/// Whether the settings still ask for those copies, once the driver has been through them.
fn takes_copies(m: &DevMode, copies: u32, collated: bool) -> bool {
    copies <= 1 || m.fields & DM_COPIES != 0 && m.copies as i64 == copies as i64 && (!collated || m.fields & DM_COLLATE != 0 && m.collate == 1)
}
fn turn(m: &mut DevMode, landscape: bool) {
    m.fields |= DM_ORIENTATION;
    m.orientation = if landscape { 2 } else { 1 };
}

/// A device context, deleted on drop.
struct Dc {
    h: Handle,
    /// What can be printed of the sheet, in dots.
    area: (i32, i32),
}
impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: made by us and deleted once.
        unsafe { DeleteDC(self.h) };
    }
}
impl Dc {
    fn paper(&mut self) -> strips::Paper {
        // SAFETY: plain questions about a valid context.
        let c = |i: i32| unsafe { GetDeviceCaps(self.h, i) };
        // HORZRES and VERTRES.
        let area = (c(8).max(1), c(10).max(1));
        // LOGPIXELSX/Y, PHYSICALWIDTH/HEIGHT and PHYSICALOFFSETX/Y.
        let (dpi, mut size) = ((c(88).max(36) as f32, c(90).max(36) as f32), (c(110), c(111)));
        if size.0 <= 0 || size.1 <= 0 {
            // Without a sheet, what can be printed.
            size = area;
        }
        let origin = (c(112).max(0), c(113).max(0));
        self.area = area;
        strips::Paper { dpi, size, origin }
    }
}
impl Sink for Dc {
    fn strip(&mut self, px: &[u8], w: usize, h: usize, at: [i32; 4]) -> Result<(), String> {
        assert!(px.len() >= ((w * 3 + 3) & !3) * h);
        // Nothing of it would be seen, and StretchDIBits says zero then as when it fails.
        if !strips::visible(at, self.area) {
            return Ok(());
        }
        // Negative height: the first row is the top one.
        let info = BitmapInfo { size: 40, width: w as i32, height: -(h as i32), planes: 1, bits: 24, compression: 0, image: 0, x_per_meter: 0, y_per_meter: 0, used: 0, important: 0 };
        // SAFETY: the rows are padded to four bytes, as GDI reads them, and the size was checked.
        // 3 = COLORONCOLOR, 0 = DIB_RGB_COLORS, 0xCC0020 = SRCCOPY.
        let r = unsafe {
            SetStretchBltMode(self.h, 3);
            StretchDIBits(self.h, at[0], at[1], at[2], at[3], 0, 0, w as i32, h as i32, px.as_ptr().cast(), &info, 0, 0x00CC_0020)
        };
        // Zero rows, or GDI_ERROR (-1). GDI does not always say why.
        if r > 0 {
            return Ok(());
        }
        Err(match std::io::Error::last_os_error() {
            e if e.raw_os_error() == Some(0) => "la impresora no ha aceptado la página".into(),
            e => e.to_string(),
        })
    }
}

/// Prints the pages, one per side of paper. `output`: to a file, for the printers that make one
/// ("Microsoft Print to PDF"), instead of asking where. Returns the number of the job.
pub fn print(e: &Submission, pages: &dyn layout::PageList, output: Option<&Path>, stop: &dyn Fn() -> bool) -> Result<String, Failure> {
    let before = Failure::Before;
    if pages.is_empty() {
        return Err(before("no hay nada que imprimir".into()));
    }
    let name = wide(&e.printer);
    let printer = Open::new(&name).ok_or_else(|| before(failure()))?;
    // Some drivers make many copies but do not know how to collate them.
    let makes = capability(&name, DC_COPIES).max(1) as u32;
    let own = e.copies <= makes && (!e.interleaved || e.copies <= 1 || capability(&name, DC_COLLATE) == 1);
    let share = |own| strips::copies(pages.len(), e.copies, e.interleaved, e.faces != Sides::OneCell, own);
    let (copies, mut order) = share(own);
    let mut settings = Settings::new(&printer, &name).map_err(before)?;
    let papers = capability_list(&name, DC_PAPERS, 1);
    choose(settings.mode(), e, &papers, copies);
    let landscape = |i: Option<usize>| i.and_then(|i| pages.size(i)).map(|p| p.0 > p.1);
    let mut turned = order.first().and_then(|i| landscape(*i)).unwrap_or(false);
    turn(settings.mode(), turned);
    settings.agree(&printer, &name);
    // What the driver said it does and what it accepts are not always the same: then the copies
    // are sent from here, one by one.
    if !takes_copies(settings.mode(), copies, e.interleaved) {
        let copies;
        (copies, order) = share(false);
        choose(settings.mode(), e, &papers, copies);
        turn(settings.mode(), turned);
        settings.agree(&printer, &name);
    }

    let title = wide(&e.title.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
    let file = output.map(|p| wide(&p.to_string_lossy()));
    // SAFETY: strings and settings outlive the calls; the context is checked, and deleted by `Dc`.
    unsafe {
        let dc = CreateDCW(wide("WINSPOOL").as_ptr(), name.as_ptr(), std::ptr::null(), settings.ptr());
        if dc.is_null() {
            return Err(before(failure()));
        }
        let mut dc = Dc { h: dc, area: (0, 0) };
        let info = DocInfo { size: std::mem::size_of::<DocInfo>() as i32, name: title.as_ptr(), output: file.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()), kind: std::ptr::null(), flags: 0 };
        let job = StartDocW(dc.h, &info);
        if job <= 0 {
            // ERROR_CANCELLED or ERROR_PRINT_CANCELLED: the driver asked for a file and the
            // answer was no.
            let cancelled = matches!(std::io::Error::last_os_error().raw_os_error(), Some(1223 | 63));
            return Err(if cancelled { Failure::Midway("cancelado".into()) } else { before(failure()) });
        }
        let mut painter = render::Painter::default();
        let mut all = || -> Result<(), String> {
            for &i in &order {
                // Each side turned as its page is.
                if let Some(l) = landscape(i).filter(|l| *l != turned) {
                    turned = l;
                    turn(settings.mode(), l);
                    if ResetDCW(dc.h, settings.ptr()).is_null() {
                        return Err(failure());
                    }
                }
                if StartPage(dc.h) <= 0 {
                    return Err(failure());
                }
                if let Some(p) = i.and_then(|i| pages.page(i)) {
                    let paper = dc.paper();
                    strips::page(&p, &paper, e.grey, &mut painter, &mut dc, stop)?;
                    // Pictures scaled to the size of the paper are large.
                    painter.clear_images();
                }
                if EndPage(dc.h) <= 0 {
                    return Err(failure());
                }
            }
            Ok(())
        };
        // A page that cannot be drawn must not leave the job open in the spooler.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut all)).unwrap_or_else(|_| Err("hay algo en el archivo que no se puede dibujar".into()));
        let r = r.and_then(|_| if EndDoc(dc.h) > 0 { Ok(job.to_string()) } else { Err(failure()) });
        r.map_err(|e| {
            AbortDoc(dc.h);
            Failure::Midway(e)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submission(printer: &str) -> Submission {
        Submission { printer: printer.into(), copies: 1, interleaved: true, faces: Sides::OneCell, paper: Paper::A4, tray: None, grey: false, title: "RustyOffice".into() }
    }

    #[test]
    fn layout_of_the_structures() {
        use std::mem::{offset_of, size_of};
        assert_eq!((offset_of!(DevMode, fields), offset_of!(DevMode, color), offset_of!(DevMode, form)), (72, 92, 102));
        assert_eq!(size_of::<BitmapInfo>(), 40);
        #[cfg(target_pointer_width = "64")]
        assert_eq!((size_of::<PrinterInfo4>(), size_of::<DocInfo>()), (24, 40));
    }
    #[test]
    fn choices_in_the_settings() {
        // SAFETY: only integers.
        let mut m: DevMode = unsafe { std::mem::zeroed() };
        let e = Submission { faces: Sides::ShortEdge, grey: true, tray: Some("260".into()), ..submission("x") };
        choose(&mut m, &e, &[1, 9], 3);
        assert_eq!((m.paper, m.copies, m.collate, m.color, m.duplex, m.source), (9, 3, 1, 1, 3, 260));
        assert_eq!(m.fields & (DM_PAPERSIZE | DM_PAPERWIDTH | DM_DEFAULTSOURCE), DM_PAPERSIZE | DM_DEFAULTSOURCE);
        assert!(takes_copies(&m, 3, true) && !takes_copies(&m, 4, false));
        m.collate = 0;
        assert!(!takes_copies(&m, 3, true) && takes_copies(&m, 3, false) && takes_copies(&m, 1, true));
        // A form by name does not get in the way.
        m.fields |= DM_FORMNAME;
        // A printer that does not list it takes it by its size.
        choose(&mut m, &Submission { paper: Paper::B5, tray: None, ..e }, &[1, 9], 1);
        assert_eq!((m.paper, m.width, m.length), (0, 1760, 2500));
        assert_eq!(m.fields & (DM_PAPERSIZE | DM_PAPERWIDTH | DM_PAPERLENGTH), DM_PAPERWIDTH | DM_PAPERLENGTH);
        assert_eq!(m.fields & DM_FORMNAME, 0);
        turn(&mut m, true);
        assert_eq!(m.orientation, 2);
        assert_eq!([state(0), state(0x400), state(0x480)], ["lista", "imprimiendo", "parada"]);
    }
    /// The spooler answers, whatever printers there are, and one that is not there prints nothing.
    #[cfg(windows)]
    #[test]
    fn the_spooler_answers() {
        let v = printers();
        for p in v.list.iter().take(3) {
            trays(&p.name);
        }
        assert!(v.default.is_none() || v.default.as_ref() == v.list.first().map(|p| &p.name));
        let r = print(&submission("No printer has this name"), &vec![strips::tests::sample()], None, &|| false);
        assert!(matches!(r, Err(Failure::Before(_))), "{r:?}");
    }
    /// The strips, on a memory bitmap: the same call as on paper.
    #[cfg(windows)]
    #[test]
    fn strips_on_a_bitmap() {
        #[link(name = "gdi32")]
        extern "system" {
            fn CreateCompatibleDC(dc: Handle) -> Handle;
            fn CreateDIBSection(dc: Handle, info: *const BitmapInfo, usage: u32, bits: *mut *mut u32, section: Handle, offset: u32) -> Handle;
            fn SelectObject(dc: Handle, o: Handle) -> Handle;
            fn DeleteObject(o: Handle) -> i32;
            fn GdiFlush() -> i32;
        }
        let (w, h) = (1240, 1754);
        let info = BitmapInfo { size: 40, width: w, height: -h, planes: 1, bits: 32, compression: 0, image: 0, x_per_meter: 0, y_per_meter: 0, used: 0, important: 0 };
        // SAFETY: a bitmap of our own, checked, read after flushing and deleted at the end.
        unsafe {
            let mut dc = Dc { h: CreateCompatibleDC(std::ptr::null_mut()), area: (w, h) };
            let mut bits = std::ptr::null_mut();
            let b = CreateDIBSection(dc.h, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            assert!(!dc.h.is_null() && !b.is_null() && !bits.is_null());
            let old = SelectObject(dc.h, b);
            let paper = strips::Paper { dpi: (150., 150.), size: (w, h), origin: (0, 0) };
            strips::page(&strips::tests::sample(), &paper, false, &mut render::Painter::default(), &mut dc, &|| false).unwrap();
            GdiFlush();
            let px = std::slice::from_raw_parts(bits, (w * h) as usize);
            assert_eq!(px[(200 * w + 200) as usize] & 0xFFFFFF, 0xFF0000);
            assert_eq!(px[(1718 * w + 600) as usize] & 0xFFFFFF, 0x0000FF);
            SelectObject(dc.h, old);
            DeleteObject(b);
        }
    }
    /// A whole job, where Windows has its PDF printer. It is the only one ever printed to.
    #[cfg(windows)]
    #[test]
    fn prints_to_pdf() {
        const PDF: &str = "Microsoft Print to PDF";
        if !printers().list.iter().any(|p| p.name == PDF) {
            eprintln!("there is no \"{PDF}\" here: not tested");
            return;
        }
        let tmp = testdir::TempDir::new("print-win");
        let f = tmp.join("out.pdf");
        let e = Submission { copies: 2, ..submission(PDF) };
        let job = print(&e, &vec![strips::tests::sample(), strips::tests::sample()], Some(&f), &|| false);
        assert!(job.is_ok(), "{job:?}");
        // The spooler writes it when it can.
        let whole = || std::fs::read(&f).is_ok_and(|b| b.starts_with(b"%PDF") && b.len() > 500);
        for _ in 0..300 {
            if whole() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(whole(), "the spooler did not write the file");
    }
}
