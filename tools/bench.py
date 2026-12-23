#!/usr/bin/env python3
"""RustyOffice performance bench. Run through bench.sh, which builds and creates the files.

Measures with generated files (never the user's documents) and keeps the median of
several runs. Every figure is "lower is better". See `bench.sh --help`.
"""
import os, re, statistics, subprocess, sys, tempfile, time

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = os.path.join(RAIZ, "tools", "baseline.txt")
ARCHIVOS = ["pequeno.xlsx", "grande.xlsx", "pequeno.csv", "grande.csv", "pequeno.docx", "grande.docx", "pequeno.pptx", "grande.pptx"]
# Keystrokes: a click in the text or on a cell, then single keys, each one drawn.
GUIONES = {
    "docx": "c:600,280|" + "|".join(f"t:{c}" for c in "escribiendo") + "|k:Intro|t:x",
    "xlsx": "c:300,300|" + "|".join(["t:1", "t:2", "t:3", "k:Intro"] * 3),
}
# Tolerated on top of the 10 %: the noise of a busy machine on small figures.
TOLERANCIA = {"ms": 5.0, "MB": 2.0, "ticks": 3.0, "KB": 0.0}
ROJO, VERDE, FIN = "\033[31m", "\033[32m", "\033[0m"


def unidad(m):
    return m.rsplit("_", 1)[-1]


def ms(texto):
    """'12.3ms', '850.1µs' or '1.2s' in milliseconds."""
    v = re.match(r"([\d.]+)\s*(µs|us|ms|s|ns)", texto)
    if not v:
        return None
    n = float(v.group(1))
    return n * {"ns": 1e-6, "µs": 1e-3, "us": 1e-3, "ms": 1.0, "s": 1e3}[v.group(2)]


def ejecutar(args, tiempo=300, entorno=None):
    """Output, wall milliseconds, exit code, CPU milliseconds and peak memory (MB) of the process."""
    import threading
    with tempfile.TemporaryFile("w+") as o:
        t = time.perf_counter()
        # Own process group: on timeout all of it goes, measure.sh's compositor included.
        p = subprocess.Popen(args, stdout=o, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, text=True, start_new_session=True, env=entorno)
        reloj_fin = threading.Timer(tiempo, lambda: os.killpg(p.pid, 9))
        reloj_fin.start()
        # wait4 gives the usage of this process alone, not of every child.
        _, estado, uso = os.wait4(p.pid, 0)
        reloj = (time.perf_counter() - t) * 1e3
        reloj_fin.cancel()
        p.returncode = os.waitstatus_to_exitcode(estado)
        o.seek(0)
        return o.read(), reloj, p.returncode, (uso.ru_utime + uso.ru_stime) * 1e3, uso.ru_maxrss / 1024


def captura(b, f, tmp, guion=None):
    # Old flag spellings: every version understands them, so --against works with older builds.
    a = [b, "--captura", f, os.path.join(tmp, "c.png")] + (["--guion", guion] if guion else [])
    # Every step too, to tell the first click (which prepares the editor) and Enter apart.
    out, reloj, rc, cpu, rss = ejecutar(a, entorno=dict(os.environ, RUSTYOFFICE_SCRIPT_STEPS="1", GUION_PASOS="1") if guion else None)
    r = {}
    if rc != 0:
        print(f"  warning: {os.path.basename(f)} failed: {out.strip()[-200:]}", file=sys.stderr)
        return r
    m = re.search(r"read (\S+), first draw (\S+)", out)
    if m and not guion:
        r["read_ms"], r["first_draw_ms"] = ms(m.group(1)), ms(m.group(2))
    m = re.search(r"(?:repetido|again) (\S+)", out)
    if m and not guion:
        r["redraw_ms"] = ms(m.group(1))
    m = re.search(r"steps \d+, mean ([\d.]+) ms, max ([\d.]+) ms", out)
    if m:
        r["key_mean_ms"], r["key_max_ms"] = float(m.group(1)), float(m.group(2))
    m = re.search(r"each step \(ms\): ([\d. ]+)", out)
    if m and guion:
        pasos = [float(x) for x in m.group(1).split()]
        nombres = guion.split("|")
        if len(pasos) == len(nombres):
            r["first_click_ms"] = pasos[0]
            r["enter_max_ms"] = max((x for x, n in zip(pasos, nombres) if n == "k:Intro"), default=0.)
            r["letter_max_ms"] = max((x for x, n in zip(pasos[1:], nombres[1:]) if n.startswith("t:")), default=0.)
    if not guion:
        r["capture_wall_ms"], r["capture_cpu_ms"], r["capture_peak_rss_MB"] = reloj, cpu, rss
    return r


def pdf(b, f, tmp):
    s = os.path.join(tmp, "s.pdf")
    if os.path.exists(s):
        os.remove(s)
    out, reloj, rc, _, _ = ejecutar([b, "--pdf", f, s])
    if rc != 0 or not os.path.exists(s):
        print(f"  warning: PDF of {os.path.basename(f)} failed: {out.strip()[-200:]}", file=sys.stderr)
        return {}
    return {"pdf_ms": reloj, "pdf_KB": os.path.getsize(s) / 1024}


# The launcher hands files over to the component process and exits: measure the component.
COMPONENTES = {"docx": "rustywriter", "xlsx": "rustycalc", "csv": "rustycalc", "pptx": "rustyimpress"}


def ventana(b, archivos):
    """Startup, memory and idle CPU with a window, in measure.sh's invisible weston."""
    r = {}
    for c in sorted(set(COMPONENTES.values())):
        grupo = [f for f in archivos if COMPONENTES[f.rsplit(".", 1)[1]] == c]
        if not grupo:
            continue
        out = ejecutar(["bash", os.path.join(RAIZ, "tools", "measure.sh"), b, "--component", c] + grupo, tiempo=120 * len(grupo))[0]
        for linea in out.splitlines():
            m = re.match(r"#(\d+) (.*)", linea)
            if not m or "CLOSED" in linea:
                if "CLOSED" in linea:
                    print(f"  warning: {c}: {linea}", file=sys.stderr)
                continue
            d = r.setdefault(grupo[int(m.group(1)) - 1], {})
            tiempos = re.findall(r"(\d+) ms \((primer contenido|completo)\)", linea)
            if tiempos:
                d.setdefault("window_first_ms", []).append(float(tiempos[0][0]))
                d.setdefault("window_done_ms", []).append(float(tiempos[-1][0]))
            if p := re.search(r"PSS (\d+) MB", linea):
                d.setdefault("pss_MB", []).append(float(p.group(1)))
            if t := re.search(r"CPU over 2 s: (\d+) ticks", linea):
                d.setdefault("idle_cpu_ticks", []).append(float(t.group(1)))
    return {f: {k: statistics.median(v) for k, v in d.items()} for f, d in r.items()}


def same_page_cache(bins):
    """Drops each binary from the page cache, so all of them come back through the same path.

    PSS and peak RSS count the pages of the binary that are mapped, and since Linux maps whole
    large folios on a fault, that depends on how the file got into the cache: a freshly linked
    or copied binary sits in big folios and showed up to 2 MB more PSS than the very same bytes
    read back through exec faults. Evicted, every binary is paged in by its own faults alike."""
    for b in bins:
        try:
            fd = os.open(b, os.O_RDONLY)
            try:
                os.fsync(fd)  # Dirty pages (a binary just linked) are not dropped.
                os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
            finally:
                os.close(fd)
        except (OSError, AttributeError) as e:
            print(f"  warning: could not drop {b} from the page cache: {e}", file=sys.stderr)


def medir(bins, carpeta, veces, rapido):
    """One {(file, metric): value} per binary, with the median of `veces` runs. With several
    binaries every single measurement alternates between them, so load swings hit all alike."""
    archivos = [a for a in ARCHIVOS if not (rapido and a.startswith("grande"))]
    res = [{} for _ in bins]
    same_page_cache(bins)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
        # A run of each, not counted: the disk reads after the eviction stay out of the timings.
        for b in bins:
            captura(b, os.path.join(carpeta, archivos[0]), tmp)
            pdf(b, os.path.join(carpeta, archivos[0]), tmp)
        for a in archivos:
            f = os.path.join(carpeta, a)
            print(f"  {a}", file=sys.stderr)
            v = [{} for _ in bins]
            g = GUIONES.get(a.rsplit(".", 1)[1])
            pasos = [lambda b: captura(b, f, tmp), lambda b: pdf(b, f, tmp)] + ([lambda b: captura(b, f, tmp, g)] if g else [])
            for _ in range(veces):
                for paso in pasos:
                    for i, b in enumerate(bins):
                        for k, x in paso(b).items():
                            v[i].setdefault(k, []).append(x)
            for i in range(len(bins)):
                for k, x in v[i].items():
                    res[i][(a, k)] = statistics.median(x)
        if not rapido:
            rutas = [os.path.join(carpeta, a) for a in archivos]
            v = [{} for _ in bins]
            # As many rounds as runs: one window start in a busy second is easily twice as slow.
            for _ in range(max(1, veces)):
                for i, b in enumerate(bins):
                    os.environ["VECES"] = "1"
                    for a, d in ventana(b, rutas).items():
                        for k, x in d.items():
                            v[i].setdefault((os.path.basename(a), k), []).append(x)
            for i in range(len(bins)):
                for k, x in v[i].items():
                    res[i][k] = statistics.median(x)
    for i, b in enumerate(bins):
        res[i][("binary", "size_KB")] = os.path.getsize(b) / 1024
    return res


def escribir(res, ruta, cabecera):
    with open(ruta, "w") as f:
        f.write(cabecera)
        for (a, m), v in sorted(res.items()):
            f.write(f"{a} {m} {v:.2f}\n")


def leer(ruta):
    r = {}
    for linea in open(ruta):
        if linea.startswith("#") or not linea.strip():
            continue
        a, m, v = linea.split()
        r[(a, m)] = float(v)
    return r


def comparar(antes, ahora, nombre_antes):
    """Table with the change; red is more than 10 % worse. Returns whether anything got worse."""
    peor = False
    print(f"\n{'file':14} {'metric':20} {nombre_antes:>10} {'now':>10}  change")
    for k in sorted(set(antes) | set(ahora)):
        a, n = antes.get(k), ahora.get(k)
        if a is None or n is None:
            print(f"{k[0]:14} {k[1]:20} {'-' if a is None else f'{a:.1f}':>10} {'-' if n is None else f'{n:.1f}':>10}")
            continue
        d = n - a
        pc = d / a * 100 if a else (0 if d == 0 else 100)
        tol = TOLERANCIA.get(unidad(k[1]), 0)
        color = ""
        if pc > 10 and d > tol:
            color, peor = ROJO, True
        elif pc < -10 and -d > tol:
            color = VERDE
        print(f"{color}{k[0]:14} {k[1]:20} {a:10.1f} {n:10.1f}  {pc:+5.0f} %{FIN if color else ''}")
    return peor


def main():
    a = sys.argv[1:]
    op = lambda n, d=None: a[a.index(n) + 1] if n in a and a.index(n) + 1 < len(a) else d
    b = os.path.abspath(op("--bin", os.path.join(RAIZ, "target", "release", "rustyoffice")))
    carpeta = op("--files", os.path.join(RAIZ, "target", "bench"))
    veces = int(op("--runs", "5"))
    rapido = "--quick" in a
    contra = op("--against")
    carga = os.getloadavg()[0]
    print(f"Measuring {b} ({veces} runs, load {carga:.1f} on {os.cpu_count()} cores)", file=sys.stderr)
    if contra:
        ra, rb = medir([os.path.abspath(contra), b], carpeta, veces, rapido)
        sys.exit(1 if comparar(ra, rb, "old") else 0)
    res = medir([b], carpeta, veces, rapido)[0]
    if "--save" in a:
        commit = subprocess.run(["git", "-C", RAIZ, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
        cab = (f"# Baseline of tools/bench.sh (lower is better). Rewrite with --save.\n"
               f"# {time.strftime('%Y-%m-%d %H:%M')}, commit {commit}, {veces} runs, load {carga:.1f}, {os.cpu_count()} cores\n")
        escribir(res, BASE, cab)
        print(f"Saved to {BASE}", file=sys.stderr)
    if "--compare" in a:
        ruta = op("--compare")
        ruta = ruta if ruta and not ruta.startswith("--") else BASE
        cab = "".join(l for l in open(ruta) if l.startswith("#"))
        if (m := re.search(r"load ([\d.]+)", cab)) and abs(float(m.group(1)) - carga) > 2:
            print(f"{ROJO}Load was {m.group(1)} for the baseline and is {carga:.1f} now: small timings will not compare well; "
                  f"use --against OLD_BINARY instead.{FIN}", file=sys.stderr)
        sys.exit(1 if comparar(leer(ruta), res, "base") else 0)
    if "--save" not in a:
        for (ar, m), v in sorted(res.items()):
            print(f"{ar} {m} {v:.2f}")


if __name__ == "__main__":
    main()
