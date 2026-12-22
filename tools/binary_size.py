#!/usr/bin/env python3
"""What the release binary is made of: sections, code per crate and module, biggest functions,
and generic code repeated for many types.

  tools/binary_size.py [BINARY] [--top N] [--crate NAME]    (needs nm and size, from binutils)
  tools/binary_size.py NEW --against OLD                    code per crate, side by side

BINARY has to keep its symbols (by default target/release/rustyoffice):
  CARGO_PROFILE_RELEASE_STRIP=false cargo build --release -p rustyoffice
A function counts for the crate it is written in. With one codegen unit, code inlined from
another crate counts for the function that swallowed it, as in any tool of this kind.
"""
import collections, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def functions(binary):
    """[(size, demangled name)] of the functions, one per address."""
    out = subprocess.run(["nm", "-S", "-C", "--defined-only", binary], capture_output=True, text=True, check=True).stdout
    seen, r = set(), []
    for line in out.splitlines():
        p = line.split(None, 3)
        if len(p) == 4 and p[2] in "tTwW" and p[0] not in seen:
            seen.add(p[0])
            r.append((int(p[1], 16), re.sub(r"::h[0-9a-f]{16}$", "", p[3])))
    if not r:
        sys.exit(f"{binary} has no symbols: build it with CARGO_PROFILE_RELEASE_STRIP=false")
    return r


def path(name):
    """The path of the function: `<a::B as c::D>::e` belongs to `a::B`."""
    n = re.sub(r"\[[0-9a-f]{16}\]", "", name)
    while n.startswith("<"):
        n = n[1:]
        n = re.sub(r"^(&(mut )?|\*(const|mut) |\[|\(|dyn )+", "", n)
    return n


def crate(name):
    return re.split(r"[^A-Za-z0-9_]", path(name), maxsplit=1)[0] or "?"


def module(name):
    return "::".join(re.split(r"[<> ,]", path(name))[0].split("::")[:2])


def generic(name):
    """The function without its type arguments, to add up the copies of a generic."""
    n, depth, out = re.sub(r"\[[0-9a-f]{16}\]", "", name), 0, []
    for i, c in enumerate(n):
        if c == "<":
            depth += 1
            if depth == 1 and i:
                out.append("<_>")
        elif c == ">" and n[i - 1] != "-":
            depth -= 1
        elif depth == 0:
            out.append(c)
    s = "".join(out)
    return s if n[0] != "<" else "<" + n[1:].split(" as ")[-1].split("<")[0][:60] + ">" + s


def table(title, counter, top, total):
    print(f"\n{title}")
    for k, v in counter.most_common(top):
        print(f"{v / 1024:9.1f} KB {v * 100 / total:5.1f} %  {k[:140]}")


def main():
    a = sys.argv[1:]
    if "--help" in a or "-h" in a:
        return print(__doc__)
    opt = {}
    for k in ("--top", "--crate", "--against"):
        if k in a:
            i = a.index(k)
            opt[k] = a[i + 1]
            del a[i:i + 2]
    top = int(opt.get("--top", 30))
    binary = a[0] if a else os.path.join(ROOT, "target", "release", "rustyoffice")
    f = functions(binary)
    by = collections.Counter()
    for s, n in f:
        by[crate(n)] += s
    total = sum(by.values())
    if "--against" in opt:
        old = collections.Counter()
        for s, n in functions(opt["--against"]):
            old[crate(n)] += s
        print(f"{'crate':28}{'old KB':>10}{'new KB':>10}{'change':>10}")
        for k in sorted(set(by) | set(old), key=lambda k: -abs(by[k] - old[k]))[:top]:
            print(f"{k:28}{old[k] / 1024:10.1f}{by[k] / 1024:10.1f}{(by[k] - old[k]) / 1024:+10.1f}")
        print(f"{'total':28}{sum(old.values()) / 1024:10.1f}{total / 1024:10.1f}{(total - sum(old.values())) / 1024:+10.1f}")
        return
    print(subprocess.run(["size", "-A", "-d", binary], capture_output=True, text=True, check=True).stdout.rstrip())
    if "--crate" in opt:
        f = [(s, n) for s, n in f if crate(n) == opt["--crate"]]
    table("Code per crate", by, top, total)
    for title, key in (("Code per module", module), ("Biggest functions", lambda n: n)):
        c = collections.Counter()
        for s, n in f:
            c[key(n)] += s
        table(title, c, top, total)
    c, copies = collections.Counter(), collections.Counter()
    for s, n in f:
        g = generic(n)
        c[g] += s
        copies[g] += 1
    table("Generics by copies", collections.Counter({f"{k}  (x{copies[k]})": v for k, v in c.items() if copies[k] > 3}), top, total)


if __name__ == "__main__":
    try:
        main()
    except BrokenPipeError:
        pass
