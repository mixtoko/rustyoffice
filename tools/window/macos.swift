// Opens the real window of RustyOffice on a macOS runner and uses it as a person would: opens
// files as the Finder does, types with the keyboard of the system, saves, copies and pastes,
// resizes, prints and quits; then looks at what was left in the files. Nothing is installed.
// Every step is tried even if another failed; the failures are listed at the end.
// ONLY FOR A MACHINE THAT IS THROWN AWAY. Without asking, it
//   - closes by force the RustyOffice it was given, with what it has unsaved;
//   - deletes the settings and the recovery copies of RustyOffice;
//   - changes the clipboard;
//   - adds a printer, "Window_test", makes it the default one and then removes it;
//   - moves the mouse and types.
// So it only starts on GitHub Actions, or with --this-machine-is-disposable.
// Usage: swiftc -O tools/window/macos.swift -o drive && ./drive RustyOffice.app SAMPLES_DIR OUT_DIR [ONLY] [--this-machine-is-disposable]
//   OUT_DIR gets a screenshot of each step. ONLY: just the steps whose name has that text.
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

setvbuf(stdout, nil, _IOLBF, 0)
let disposable = "--this-machine-is-disposable"
let args = CommandLine.arguments.filter { $0 != disposable }
if ProcessInfo.processInfo.environment["GITHUB_ACTIONS"] != "true" && !CommandLine.arguments.contains(disposable) {
    print("This closes programs without saving, deletes the settings of RustyOffice and changes those of the machine (see the top of macos.swift). Nothing was done. On a machine that does not matter: \(disposable)")
    exit(2)
}
guard args.count >= 4 else {
    print("usage: drive RustyOffice.app SAMPLES_DIR OUT_DIR [ONLY] [\(disposable)]")
    exit(2)
}
let files = FileManager.default
let app = URL(fileURLWithPath: args[1]).standardizedFileURL.path
let program = app + "/Contents/MacOS/rustyoffice"
let samples = URL(fileURLWithPath: args[2]).path
let out = URL(fileURLWithPath: args[3]).path
let only = args.count > 4 ? args[4] : ""
try! files.createDirectory(atPath: out, withIntermediateDirectories: true)
// With a space and an accent, as the folders of people have.
let work = NSTemporaryDirectory() + "window tést \(getpid())"
try! files.createDirectory(atPath: work, withIntermediateDirectories: true)

struct Failure: Error, CustomStringConvertible {
    let description: String
    init(_ s: String) { description = s }
}
var failures: [String] = []
var step = ""
var shots = 0

/// Runs a program to its end and returns what it wrote.
@discardableResult
func run(_ path: String, _ a: [String], input: String? = nil) -> (code: Int32, text: String) {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: path)
    p.arguments = a
    // A pasteboard in UTF-8 for pbcopy and pbpaste.
    p.environment = ProcessInfo.processInfo.environment.merging(["LC_ALL": "en_US.UTF-8"]) { $1 }
    let o = Pipe()
    p.standardOutput = o
    p.standardError = o
    let i = Pipe()
    p.standardInput = i
    do { try p.run() } catch { return (-1, "\(error)") }
    if let s = input { i.fileHandleForWriting.write(s.data(using: .utf8)!) }
    i.fileHandleForWriting.closeFile()
    let d = o.fileHandleForReading.readDataToEndOfFile()
    p.waitUntilExit()
    return (p.terminationStatus, String(decoding: d, as: UTF8.self))
}
func pause(_ s: Double) { RunLoop.current.run(until: Date(timeIntervalSinceNow: s)) }
func wait(_ seconds: Double = 20, _ what: () -> Bool) -> Bool {
    let end = Date(timeIntervalSinceNow: seconds)
    repeat {
        if what() { return true }
        pause(0.1)
    } while Date() < end
    return false
}
@discardableResult
func shot(_ name: String) -> NSBitmapImageRep? {
    shots += 1
    let clean = String(name.map { $0.isLetter || $0.isNumber ? $0 : "-" })
    let f = String(format: "%@/%02d-%@.png", out, shots, clean)
    let r = run("/usr/sbin/screencapture", ["-x", "-m", f])
    guard let d = files.contents(atPath: f), let b = NSBitmapImageRep(data: d) else {
        print("  no screenshot: \(r.text)")
        return nil
    }
    return b
}
func check(_ ok: Bool, _ what: String) {
    if ok {
        print("  ok \(what)")
    } else {
        print("::error::\(step): \(what)")
        failures.append("\(step): \(what)")
        shot("FAILED \(step)")
    }
}

// MARK: windows

struct Window {
    let id: Int
    let pid: pid_t
    let title: String
    let frame: CGRect
    let layer: Int
}
func ours() -> [pid_t] {
    // By its path: a process started by hand has it too.
    run("/usr/bin/pgrep", ["-f", program]).text.split(separator: "\n").compactMap { pid_t($0) }.filter { $0 != getpid() }
}
/// The windows of the program on the screen, front to back.
func windows(_ part: String = "") -> [Window] {
    let mine = Set(ours())
    let v = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    return v.compactMap { d in
        guard let pid = d[kCGWindowOwnerPID as String] as? pid_t, mine.contains(pid),
              let b = d[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b as CFDictionary) else { return nil }
        return Window(id: d[kCGWindowNumber as String] as? Int ?? 0, pid: pid, title: d[kCGWindowName as String] as? String ?? "", frame: r, layer: d[kCGWindowLayer as String] as? Int ?? 0)
    }.filter { $0.layer == 0 && (part.isEmpty || $0.title.contains(part)) }
}
func window(_ part: String, _ seconds: Double = 40) throws -> Window {
    var w: Window?
    _ = wait(seconds) { w = windows(part).first; return w != nil }
    guard let w else { throw Failure("no window «\(part)»; there are: \(windows().map(\.title)) of \(ours())") }
    return w
}
func front() -> pid_t? { NSWorkspace.shared.frontmostApplication?.processIdentifier }
/// Opens files as the Finder does, and waits for their window.
func open(_ f: [String], _ part: String) throws -> Window {
    let r = run("/usr/bin/open", ["-a", app] + f)
    if r.code != 0 { throw Failure("open: \(r.text)") }
    return try settled(part)
}
func settled(_ part: String) throws -> Window {
    let w = try window(part)
    // What is read in another thread, and the dictionaries.
    pause(2)
    if !wait(5, { front() == w.pid }) {
        check(false, "it comes to the front by itself (it is \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "nobody"))")
        NSRunningApplication(processIdentifier: w.pid)?.activate(options: [])
        click(CGPoint(x: w.frame.midX, y: w.frame.minY + 10))
        pause(1)
    }
    return try window(part)
}
func gone(_ seconds: Double = 20) -> Bool { wait(seconds) { ours().isEmpty } }

// MARK: keyboard and mouse

let source = CGEventSource(stateID: .hidSystemState)
func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    // The modifiers go down and up as keys of their own too.
    let mods: [(CGEventFlags, CGKeyCode)] = [(.maskCommand, 55), (.maskShift, 56), (.maskAlternate, 58), (.maskControl, 59)]
    var held: CGEventFlags = []
    func send(_ c: CGKeyCode, _ down: Bool, _ f: CGEventFlags) {
        let e = CGEvent(keyboardEventSource: source, virtualKey: c, keyDown: down)
        e?.flags = f
        e?.post(tap: .cghidEventTap)
        usleep(12_000)
    }
    for (f, c) in mods where flags.contains(f) { held.insert(f); send(c, true, held) }
    send(code, true, held)
    send(code, false, held)
    for (f, c) in mods.reversed() where flags.contains(f) { held.remove(f); send(c, false, held) }
}
/// Where each character is on a US keyboard, which is the one of the runners.
let plain: [Character: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
    "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "=": 24, "9": 25, "7": 26, "-": 27, "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33,
    "i": 34, "p": 35, "l": 37, "j": 38, "'": 39, "k": 40, ";": 41, "\\": 42, ",": 43, "/": 44, "n": 45, "m": 46, ".": 47, "`": 50, " ": 49, "\n": 36, "\t": 48,
]
let shifted: [Character: Character] = ["!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0", "_": "-", "+": "=", ":": ";", "\"": "'", "<": ",", ">": ".", "?": "/"]
/// Whether ours is the program in front. The machine may open windows of its own over it, with
/// questions that a key would answer.
func mayType() -> Bool {
    let id = Bundle(path: app)?.bundleIdentifier
    if wait(3, { NSWorkspace.shared.frontmostApplication?.bundleIdentifier == id }) { return true }
    check(false, "nothing is typed: in front there is \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "nobody")")
    return false
}
func type(_ s: String) {
    guard mayType() else { return }
    for c in s {
        if let k = plain[c] {
            key(k)
        } else if let k = plain[shifted[c] ?? Character(c.lowercased())] {
            key(k, .maskShift)
        } else {
            print("  there is no key for «\(c)»")
        }
    }
    pause(0.3)
}
func command(_ c: Character, _ more: CGEventFlags = []) {
    guard mayType() else { return }
    key(plain[c]!, more.union(.maskCommand))
    pause(0.4)
}
let (enter, escape, tab, left, right, down, up, home): (CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode) = (36, 53, 48, 123, 124, 125, 126, 115)
func press(_ k: CGKeyCode, _ f: CGEventFlags = []) {
    guard mayType() else { return }
    key(k, f)
    pause(0.2)
}
func click(_ p: CGPoint) {
    for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: source, mouseType: t, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
        usleep(60_000)
    }
}

// MARK: checks

/// The window is painted whole: something other than a flat colour, and not black.
func painted(_ part: String, _ name: String) {
    guard let b = shot(name), let w = windows(part).first else { return check(false, "\(name): nothing to look at") }
    let scale = CGFloat(b.pixelsWide) / CGDisplayBounds(CGMainDisplayID()).width
    var colours = Set<Int>(), black = 0, n = 0
    for i in 0..<80 {
        for j in 0..<60 {
            let x = Int((w.frame.minX + (CGFloat(i) + 0.5) * w.frame.width / 80) * scale)
            let y = Int((w.frame.minY + (CGFloat(j) + 0.5) * w.frame.height / 60) * scale)
            guard x >= 0, y >= 0, x < b.pixelsWide, y < b.pixelsHigh, let c = b.colorAt(x: x, y: y) else { continue }
            let v = Int(c.redComponent * 255) << 16 | Int(c.greenComponent * 255) << 8 | Int(c.blueComponent * 255)
            colours.insert(v)
            n += 1
            if v == 0 { black += 1 }
        }
    }
    check(colours.count >= 5 && black < n / 4, "\(name): painted (\(colours.count) colours, \(black) of \(n) points black)")
}
/// The window is on the screen, below the menu bar and above the Dock.
func inside(_ w: Window) {
    guard let s = NSScreen.main else { return }
    let v = s.visibleFrame
    let free = CGRect(x: v.minX, y: s.frame.height - v.maxY, width: v.width, height: v.height)
    check(free.insetBy(dx: -1, dy: -1).contains(w.frame), "all of it on the screen: \(w.frame) in \(free)")
}
func modified(_ name: String) -> Bool { windows(name).contains { $0.title.hasPrefix("•") } }
func save(_ name: String) {
    command("s")
    check(wait(10) { !windows(name).isEmpty && !modified(name) }, "Command-S saves (the mark of the title goes)")
}
func quit() {
    command("q")
    check(gone(), "Command-Q quits and no process is left: \(ours())")
}
func sample(_ name: String, _ to: String? = nil) throws -> String {
    let f = work + "/" + (to ?? name)
    try? files.removeItem(atPath: f)
    try files.copyItem(atPath: samples + "/" + name, toPath: f)
    return f
}
/// The text of a document, by way of the program itself.
func read(_ f: String, _ kind: String) throws -> String {
    let to = work + "/read-\(UUID().uuidString).\(kind)"
    let r = run(program, ["--convert", f, to])
    if r.code != 0 { throw Failure("--convert: \(r.text)") }
    if kind == "odp" { return run("/usr/bin/unzip", ["-p", to, "content.xml"]).text }
    return try String(contentsOfFile: to, encoding: .utf8).replacingOccurrences(of: "\r", with: "")
}
func paste() -> String { run("/usr/bin/pbpaste", []).text }
/// The seconds of processor that the program has used.
func used() -> Double {
    ours().reduce(0) { sum, p in
        // Minutes, seconds and hundredths.
        let v = run("/bin/ps", ["-o", "cputime=", "-p", "\(p)"]).text.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: ":").map { Double($0) ?? 0 }
        return sum + v.reduce(0) { $0 * 60 + $1 }
    }
}
func run(_ name: String, _ what: () throws -> Void) {
    if !only.isEmpty && !name.contains(only) { return }
    step = name
    print("::group::\(name)")
    let t = Date()
    do { try what() } catch { check(false, "\(error)") }
    // The next one starts clean, and does not offer to recover what this one left.
    let left = ours()
    if !left.isEmpty {
        left.forEach { kill($0, SIGKILL) }
        pause(1)
        try? files.removeItem(atPath: NSHomeDirectory() + "/Library/Application Support/rustyoffice")
    }
    print(String(format: "  %.1f s", Date().timeIntervalSince(t)))
    print("::endgroup::")
}

let bounds = CGDisplayBounds(CGMainDisplayID())
print("Screen \(bounds.width)x\(bounds.height), scale \(NSScreen.main?.backingScaleFactor ?? 0), \(ProcessInfo.processInfo.operatingSystemVersionString)")
print("Allowed: accessibility \(AXIsProcessTrusted()), keyboard \(CGPreflightPostEventAccess()), screen \(CGPreflightScreenCaptureAccess())")
print("In front: \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "nobody")")
shot("desktop")

run("launcher") {
    let w = try open([], "RustyOffice")
    // The title bar is part of it.
    check(w.frame.width == 760 && w.frame.height > 480 && w.frame.height < 520, "size \(w.frame.size)")
    painted("RustyOffice", "launcher")
    inside(w)
    quit()
}
run("writer") {
    let f = try sample("report.docx")
    let w = try open([f], "report.docx")
    check(wait(5) { windows().count == 1 && ours().count == 1 }, "only its window: \(windows().map(\.title)) of \(ours())")
    check(w.title.contains("RustyWriter"), "title «\(w.title)»")
    check(w.frame.width == min(1180, bounds.width), "size \(w.frame.size)")
    inside(w)
    painted("report.docx", "writer opened")
    // Nothing to do: no processor.
    let a = used()
    pause(4)
    let b = used()
    check(b - a < 0.1, "at rest uses \(Int((b - a) * 1000)) ms of processor in 4 s")
    // Command-Down goes to the end, as in any Mac editor.
    press(down, .maskCommand)
    press(enter)
    type("Typed by hand in a Real Window: 1 + 1 = 2.")
    check(wait(5) { modified("report.docx") }, "the title says it has changes")
    painted("report.docx", "writer typed")
    save("report.docx")
    quit()
    check(try read(f, "txt").contains("Typed by hand in a Real Window: 1 + 1 = 2."), "the file has what was typed")
}
run("calc") {
    let f = try sample("budget.xlsx")
    _ = try open([f], "budget.xlsx")
    painted("budget.xlsx", "calc opened")
    press(home, .maskCommand)
    type("Real window\n=20*3+4\n")
    painted("budget.xlsx", "calc typed")
    save("budget.xlsx")
    quit()
    let t = try read(f, "csv")
    check(t.contains("Real window") && t.contains("\n64"), "the file has what was typed: \(t.prefix(80))")
}
run("impress") {
    let f = try sample("pitch.pptx")
    let w = try open([f], "pitch.pptx")
    painted("pitch.pptx", "impress opened")
    // The first shape, its text whole, and another one.
    press(tab)
    press(enter)
    type("Titled by hand")
    press(escape)
    painted("pitch.pptx", "impress typed")
    save("pitch.pptx")
    // The slide show takes the whole screen and gives it back.
    press(96)
    pause(3)
    check(windows().contains { $0.frame.size == bounds.size }, "F5 takes the whole screen: \(windows().map(\.frame))")
    shot("impress show")
    press(escape)
    pause(3)
    let v = try window("pitch.pptx")
    check(v.frame.size == w.frame.size, "after the show, its size: \(v.frame.size)")
    painted("pitch.pptx", "impress after show")
    quit()
    check(try read(f, "odp").contains("Titled by hand"), "the file has what was typed")
}
run("accents and symbols") {
    let f = try sample("report.docx", "keys.docx")
    _ = try open([f], "keys.docx")
    press(down, .maskCommand)
    press(enter)
    type("Keys x ")
    // Option-E is the dead key of the accent; then a vowel, a capital, and the accent twice.
    key(14, .maskAlternate); type("a")
    key(14, .maskAlternate); type("E")
    key(45, .maskAlternate); type("n")
    // Option types symbols: the euro, the inverted question mark and the c with cedilla.
    key(19, [.maskAlternate, .maskShift]); key(44, [.maskAlternate, .maskShift]); key(8, .maskAlternate)
    type(".")
    painted("keys.docx", "accents")
    save("keys.docx")
    quit()
    let t = try read(f, "txt")
    check(t.contains("Keys x áÉñ€¿ç."), "accents and symbols: \(t.split(separator: "\n").last ?? "")")
}
run("emoji panel") {
    let f = try sample("report.docx", "emoji.docx")
    _ = try open([f], "emoji.docx")
    press(down, .maskCommand)
    press(enter)
    type("Face ")
    press(49, [.maskControl, .maskCommand])
    pause(4)
    shot("emoji panel")
    type("grinning")
    pause(2)
    shot("emoji panel searched")
    // The panel belongs to another program. Its first emoji is under the search field.
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    let frames = all.compactMap { d -> (String, CGRect)? in
        guard let b = d[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b as CFDictionary) else { return nil }
        return (d[kCGWindowOwnerName as String] as? String ?? "", r)
    }
    if let p = frames.first(where: { (250...420).contains($0.1.width) && (300...480).contains($0.1.height) }) {
        print("  the panel: \(p)")
        click(CGPoint(x: p.1.minX + 37, y: p.1.minY + 70))
    } else { print("  no panel in \(frames)") }
    pause(2)
    painted("emoji.docx", "emoji")
    press(escape)
    command("s")
    pause(1)
    let t = try read(f, "txt")
    let line = String(t.split(separator: "\n").last ?? "")
    // The panel belongs to the system and changes: if it did not open, this says nothing.
    if line.unicodeScalars.contains(where: { $0.value > 0x1F000 }) { print("  ok the emoji arrived: \(line)") } else { print("::warning::no emoji arrived (look at the screenshots): \(line)") }
}
run("clipboard and save as") {
    run("/usr/bin/pbcopy", [], input: "From pbcopy: café 12")
    let p = Process()
    p.executableURL = URL(fileURLWithPath: program)
    p.arguments = ["--component", "rustywriter", "--new"]
    try p.run()
    _ = try settled("RustyWriter")
    command("v")
    press(enter)
    type("Copied from RustyWriter")
    press(left, [.maskCommand, .maskShift])
    command("c")
    check(paste() == "Copied from RustyWriter", "another program reads the text: \(paste())")
    let types = NSPasteboard.general.types?.map(\.rawValue) ?? []
    check(types.contains("public.html"), "and with its format: \(types)")
    let html = NSPasteboard.general.string(forType: .html) ?? ""
    check(html.contains("Copied from RustyWriter"), "the HTML is whole (\(html.count))")
    // The first time it is saved the system asks where.
    press(right)
    command("s")
    pause(3)
    shot("save panel")
    let name = "saved by hand \(getpid())"
    command("a")
    type(name)
    // Command-D: the desktop.
    command("d")
    pause(1)
    shot("save panel filled")
    press(enter)
    check(wait(15) { !windows(name).isEmpty }, "the panel of the system saves: \(windows().map(\.title))")
    let f = NSHomeDirectory() + "/Desktop/\(name).docx"
    check(files.fileExists(atPath: f), "where it was told: \(f)")
    // What is on the pasteboard outlives the program.
    command("a")
    command("c")
    quit()
    check(paste().contains("Copied from RustyWriter"), "what was copied is still there when it has quit")
    let t = try read(f, "txt")
    check(t.contains("From pbcopy: café 12") && t.contains("Copied from RustyWriter"), "the file has what was pasted and typed: \(t)")
    try? files.removeItem(atPath: f)
}
run("asks before closing") {
    let f = try sample("report.docx", "unsaved.docx")
    let w = try open([f], "unsaved.docx")
    type("Never saved")
    // The red button of the title bar.
    click(CGPoint(x: w.frame.minX + 14, y: w.frame.minY + 14))
    pause(1)
    check(!ours().isEmpty && !windows("unsaved.docx").isEmpty, "it does not close")
    painted("unsaved.docx", "asks before closing")
    press(escape)
    check(modified("unsaved.docx"), "Escape leaves everything as it was")
    // Quit from the Dock or the end of the session: it asks too.
    NSRunningApplication(processIdentifier: w.pid)?.terminate()
    pause(1.5)
    check(!ours().isEmpty, "asked to quit, it does not without asking")
    shot("asked to quit")
    // From Save to Don't save.
    press(right)
    press(enter)
    check(gone(), "without saving, it quits")
    check(try !read(f, "txt").contains("Never saved"), "and the file is as it was")
}
run("menu bar and sizes") {
    let f = try sample("budget.xlsx", "sizes.xlsx")
    let w = try open([f], "sizes.xlsx")
    let ax = AXUIElementCreateApplication(w.pid)
    func attribute(_ e: AXUIElement, _ a: String) -> CFTypeRef? {
        var v: CFTypeRef?
        return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? v : nil
    }
    let bar = attribute(ax, kAXMenuBarAttribute).map { $0 as! AXUIElement }
    let titles = (bar.flatMap { attribute($0, kAXChildrenAttribute) } as? [AXUIElement] ?? []).compactMap { attribute($0, kAXTitleAttribute) as? String }
    check(titles.count >= 6 && titles.contains("File"), "the menu bar is its own: \(titles)")
    guard let window0 = (attribute(ax, kAXWindowsAttribute) as? [AXUIElement])?.first else { throw Failure("its window cannot be reached") }
    for s in [CGSize(width: 700, height: 500), CGSize(width: 1000, height: 650), CGSize(width: 200, height: 100)] {
        var z = s
        AXUIElementSetAttributeValue(window0, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &z)!)
        pause(1)
        painted("sizes.xlsx", "size \(Int(s.width))x\(Int(s.height))")
    }
    let small = try window("sizes.xlsx")
    check(small.frame.width >= 420 && small.frame.height >= 300, "no smaller than it can be: \(small.frame.size)")
    // The green button, and the yellow one.
    if let b = attribute(window0, "AXFullScreenButton") { AXUIElementPerformAction(b as! AXUIElement, kAXPressAction as CFString) }
    pause(3)
    painted("sizes.xlsx", "full screen")
    check(windows("sizes.xlsx").contains { $0.frame.width == bounds.width }, "the green button takes the whole screen: \(windows().map(\.frame))")
    AXUIElementSetAttributeValue(window0, "AXFullScreen" as CFString, kCFBooleanFalse)
    pause(3)
    shot("back from full screen")
    // With the pointer over the green button, macOS 15 opens a menu of its own, and until a menu
    // closes no program is told of the files to open.
    CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: bounds.midX, y: bounds.midY), mouseButton: .left)?.post(tap: .cghidEventTap)
    press(escape)
    pause(1)
    shot("before minimising")
    AXUIElementSetAttributeValue(window0, kAXMinimizedAttribute as CFString, kCFBooleanTrue)
    check(wait(5) { windows("sizes.xlsx").isEmpty }, "minimised")
    // Opening another file brings it back, in the same window.
    let g = try sample("budget.xlsx", "second.xlsx")
    _ = try open([g], "second.xlsx")
    check(wait(5) { windows().count == 1 && ours().count == 1 }, "the second file goes to the same window: \(windows().map(\.title)) of \(ours())")
    painted("second.xlsx", "second file")
    // Command-W closes the tab; the red button, the window and the program with it.
    command("w")
    let v = try window("sizes.xlsx", 5)
    click(CGPoint(x: v.frame.minX + 14, y: v.frame.minY + 14))
    check(gone(), "the red button closes and no process is left")
}
run("print") {
    // A queue that keeps what it gets.
    let q = "Window_test"
    let made = run("/usr/bin/sudo", ["-n", "/usr/sbin/lpadmin", "-p", q, "-E", "-v", "socket://127.0.0.1:9", "-m", "drv:///sample.drv/generic.ppd"])
    if made.code != 0 {
        print("::warning::no printer could be added: not tested. \(made.text)")
        return
    }
    defer { run("/usr/bin/sudo", ["-n", "/usr/sbin/lpadmin", "-x", q]) }
    run("/usr/bin/sudo", ["-n", "/usr/sbin/cupsdisable", q])
    run("/usr/bin/lpoptions", ["-d", q])
    _ = try open([try sample("report.docx", "print.docx")], "print.docx")
    command("p")
    pause(4)
    painted("print.docx", "print dialog")
    press(enter)
    check(wait(40) { run("/usr/bin/lpstat", ["-o", q]).text.contains(q + "-") }, "the queue got it: \(run("/usr/bin/lpstat", ["-o", q]).text)")
    shot("printed")
    quit()
}

try? files.removeItem(atPath: work)
if !failures.isEmpty {
    print("\n\(failures.count) FAILED:")
    failures.forEach { print("  \($0)") }
    exit(1)
}
print("WINDOW TEST OK")
