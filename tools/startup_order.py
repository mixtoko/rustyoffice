#!/usr/bin/env python3
"""Puts the code that runs at startup together at the front of the binary.

Why: a component touches about 2.5 MB of its 17 MB of code to show a window, but that code was
spread over the whole binary, and Linux maps code in large folios (up to 128 KB and more) around
every page that runs: 7.5 MB of the binary ended up in memory, more than a third of the PSS.
Packed together it is about 3.5 MB.

How: builds the release binary with its symbols, opens each component (with and without a file)
in an invisible weston with tools/startup_order/pagetrace.c preloaded, which records the first
function to run on every code page, and writes the functions in crates/rustyoffice/startup.ld, which
crates/rustyoffice/build.rs gives to the linker. A page only shows its first function, so it does a few
passes, relinking in between. The script holds name patterns without crate hashes (`Cs*_`), so
it keeps working across compiler and dependency versions; a function it no longer names just
goes back to its usual place.

Run it after big changes to what happens at startup (a new toolbar, a new reader...), then
compare with `tools/bench.sh --against OLD_BINARY`. Needs weston, cc, nm and readelf.
    tools/startup_order.py [--passes 6] [--jobs 8]     (about 5 minutes a pass)
    tools/startup_order.py --continue [--passes 4]      more passes on top of the last run
"""
import os, re, shutil, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.path.join(ROOT, "target", "startup_order")
SCRIPT = os.path.join(ROOT, "crates", "rustyoffice", "startup.ld")
FILES = os.path.join(ROOT, "target", "bench")
# (component, file): what the user sees first. `-` is the component without a file.
SCENARIOS = [
    ("rustycalc", "pequeno.xlsx"), ("rustycalc", "pequeno.csv"), ("rustywriter", "pequeno.docx"),
    ("rustyimpress", "pequeno.pptx"), ("rustywriter", "-"), ("rustycalc", "-"), ("rustyimpress", "-"),
    ("rustydraw", "-"), ("rustyoffice", "-"),
]


def arg(name, default):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a and a.index(name) + 1 < len(a) else default


def run(cmd, **kw):
    print("  " + " ".join(cmd), file=sys.stderr)
    subprocess.run(cmd, check=True, **kw)


def build(jobs, plain):
    """The release binary as shipped, but with its symbol table (the layout does not change).
    `plain`: without the current script, the usual layout of the linker."""
    env = dict(os.environ, CARGO_PROFILE_RELEASE_STRIP="false")
    env.pop("RUSTYOFFICE_NO_STARTUP_ORDER", None)
    if plain:
        env["RUSTYOFFICE_NO_STARTUP_ORDER"] = "1"
    run(["cargo", "build", "--release", "-q", "-p", "rustyoffice", f"-j{jobs}"], cwd=ROOT, env=env)
    return os.path.join(ROOT, "target", "release", "rustyoffice")


def trace(binary, tracer, out):
    """Runs every scenario with the tracer; one trace file per scenario (and process)."""
    # In the system's temporary folder: a socket path must stay under 108 bytes.
    rt = tempfile.mkdtemp(prefix="rustyoffice-order-")
    os.chmod(rt, 0o700)
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY")}
    env.update(XDG_RUNTIME_DIR=rt, XDG_STATE_HOME=os.path.join(rt, "state"), XDG_CONFIG_HOME=os.path.join(rt, "config"),
               # No session bus: what is opened here must not reach the desktop of whoever runs this.
               DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent/bus")
    weston = subprocess.Popen(["timeout", "600", "weston", "--backend=headless", "--socket=order", "--width=1600",
                               "--height=1000", "--idle-time=0"], env=env, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        for _ in range(100):
            if os.path.exists(os.path.join(rt, "order")):
                break
            time.sleep(0.1)
        time.sleep(1)  # The socket is there a moment before weston answers.
        for i, (comp, f) in enumerate(SCENARIOS):
            a = [binary, "--component", comp] + ([] if f == "-" else [os.path.join(FILES, f)])
            e = dict(env, WAYLAND_DISPLAY="order", RUSTYOFFICE_MEASURE="1", LD_PRELOAD=tracer,
                     PAGETRACE_OUT=os.path.join(out, f"{i:02}"), PAGETRACE_ONLY=os.path.basename(binary))
            with tempfile.TemporaryFile("w+") as err:
                p = subprocess.Popen(a, env=e, stdout=subprocess.DEVNULL, stderr=err, start_new_session=True)
                print(f"  {comp} {f}", file=sys.stderr)
                # Until it says it is complete (the launcher never does), then a while idle: the
                # spelling dictionaries and other background loading also count.
                end = time.time() + 30
                while time.time() < end and p.poll() is None:
                    err.seek(0)
                    if "completo" in err.read():
                        break
                    time.sleep(0.05)
                time.sleep(1.5)
                if p.poll() is not None:
                    err.seek(0)
                    print(f"  warning: it closed: {err.read()[-300:]}", file=sys.stderr)
                p.kill()
                p.wait()
    finally:
        os.killpg(weston.pid, 9)
        weston.wait()
        shutil.rmtree(rt, ignore_errors=True)


def symbols(binary):
    """(address, size, name) of every function, by address, and the address of the code mapping."""
    s = []
    for l in subprocess.run(["nm", "-S", "--numeric-sort", binary], capture_output=True, text=True, check=True).stdout.splitlines():
        p = l.split()
        if len(p) == 4 and p[2] in "tTwW":
            s.append((int(p[0], 16), int(p[1], 16), p[3]))
    base = None
    for l in subprocess.run(["readelf", "-lW", binary], capture_output=True, text=True, check=True).stdout.splitlines():
        p = l.split()
        if p and p[0] == "LOAD" and "E" in p[6:-1]:
            base = int(p[2], 16) & ~0xFFF
            break
    if base is None:
        sys.exit("no executable segment in " + binary)
    return s, base


def functions(binary, folder, seen):
    """Adds to `seen[scenario]` the functions of each trace in first-run order."""
    import bisect
    s, base = symbols(binary)
    # Several names for one body (LLVM merges identical functions into aliases): the section is
    # named after one of them, unknown here, so all of them go in.
    names, starts, ends = {}, [], {}
    for a, size, n in s:
        if a not in names:
            names[a] = []
            starts.append(a)
        names[a].append(n)
        ends[a] = max(ends.get(a, a + 1), a + size)
    for f in sorted(os.listdir(folder)):
        k = int(f.split(".")[0])
        lst = seen.setdefault(k, [])
        have = set(lst)
        for l in open(os.path.join(folder, f)):
            va = base + int(l, 16)
            i = bisect.bisect_right(starts, va) - 1
            if i < 0 or not va < ends[starts[i]]:
                continue
            for n in names[starts[i]]:
                if n not in have:
                    have.add(n)
                    lst.append(n)


def pattern(name):
    """The input section of a function, without the hashes that change between builds: crate
    disambiguators (`Cs<hash>_`) and the back references whose offsets depend on their length."""
    p = re.sub(r"Cs[0-9A-Za-z]*_", "Cs*_", name)
    p = re.sub(r"B[0-9A-Za-z]*_", "B*_", p)
    # Functions LLVM finds cold (`#[cold]`, such as OnceLock's first initialisation) go in
    # `.text.unlikely.` sections.
    return f".text.{p} .text.unlikely.{p}"


def write(seen, keep=()):
    """Functions every scenario uses first, then those of fewer scenarios, each group in the order
    they first ran, so each component finds its own startup code next to the shared code."""
    count, first = {}, {}
    for k in sorted(seen):
        for i, n in enumerate(seen[k]):
            count[n] = count.get(n, 0) + 1
            first.setdefault(n, (k, i))
    order = sorted(count, key=lambda n: (-count[n], first[n]))
    pats, done = [f"{k} {k.replace('.text.', '.text.unlikely.', 1)}" for k in keep], set(keep)
    for n in order:
        p = pattern(n)
        if p.split()[0] not in done:
            done.add(p.split()[0])
            pats.append(p)
    with open(SCRIPT, "w") as f:
        f.write("/* Code that runs when a component starts, packed at the front of the binary so fewer pages\n"
                "   of it get mapped (less PSS, faster cold start). Written by tools/startup_order.py: do not\n"
                "   edit by hand. Used by build.rs for release builds on ELF targets; RUSTYOFFICE_NO_STARTUP_ORDER=1\n"
                "   turns it off. */\n")
        f.write("SECTIONS\n{\n  .text.startup_order :\n  {\n")
        for p in pats:
            f.write(f"    *({p})\n")
        f.write("  }\n}\nINSERT BEFORE .text;\n")
    return len(pats)


def main():
    if "--help" in sys.argv or "-h" in sys.argv:
        print(__doc__)
        return
    passes, jobs = int(arg("--passes", "6")), arg("--jobs", "8")
    os.makedirs(WORK, exist_ok=True)
    tracer = os.path.join(WORK, "pagetrace.so")
    run(["cc", "-O2", "-shared", "-fPIC", "-o", tracer, os.path.join(ROOT, "tools", "startup_order", "pagetrace.c")])
    run(["cargo", "run", "--release", "-q", f"-j{jobs}", "--example", "file_bench", "-p", "ooxml", "--", FILES], cwd=ROOT)
    # --continue keeps the current script as it is and adds what the new passes find after it.
    go_on = "--continue" in sys.argv and os.path.exists(SCRIPT)
    keep = re.findall(r"^    \*\((\S+) ", open(SCRIPT).read(), re.M) if go_on else []
    seen, before = {}, len(keep)
    for n in range(1, passes + 1):
        print(f"pass {n} of {passes}", file=sys.stderr)
        # The first pass starts from scratch, so functions that no longer run at startup drop out.
        b = build(jobs, n == 1 and not go_on)
        folder = os.path.join(WORK, f"pass{n}")
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(folder)
        trace(b, tracer, folder)
        functions(b, folder, seen)
        now = write(seen, keep)
        print(f"  {now} functions in {os.path.relpath(SCRIPT, ROOT)}", file=sys.stderr)
        # Each pass finds the functions that shared a page with another; stop when few are left.
        if n > 2 and now - before < 25:
            break
        before = now
    # The temporary folders of the traces: only the script matters.
    for n in range(1, passes + 1):
        shutil.rmtree(os.path.join(WORK, f"pass{n}"), ignore_errors=True)
    # The last script is built in by the next release build; the stripped one, as shipped.
    print("Done. Measure with tools/bench.sh --against OLD_BINARY.", file=sys.stderr)


if __name__ == "__main__":
    main()
