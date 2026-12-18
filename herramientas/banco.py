#!/usr/bin/env python3
"""Banco de medidas de Oficina. Se lanza desde banco.sh, que compila y crea los archivos.

Mide con archivos generados (nunca documentos del usuario) y da la mediana de varias
repeticiones. Todo es "menos es mejor". Ver `banco.sh --ayuda`.
"""
import os, re, statistics, subprocess, sys, tempfile, time

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = os.path.join(RAIZ, "herramientas", "linea_base.txt")
ARCHIVOS = ["pequeno.xlsx", "grande.xlsx", "pequeno.csv", "grande.csv", "pequeno.docx", "grande.docx", "pequeno.pptx", "grande.pptx"]
# Pulsaciones: clic en el texto o en una celda y teclas sueltas, cada una dibujada.
GUIONES = {
    "docx": "c:600,280|" + "|".join(f"t:{c}" for c in "escribiendo") + "|k:Intro|t:x",
    "xlsx": "c:300,300|" + "|".join(["t:1", "t:2", "t:3", "k:Intro"] * 3),
}
# Lo que se tolera además del 10 %: el ruido de una máquina cargada en cifras pequeñas.
TOLERANCIA = {"ms": 3.0, "MB": 2.0, "tics": 3.0, "KB": 0.0}
ROJO, VERDE, FIN = "\033[31m", "\033[32m", "\033[0m"


def unidad(m):
    return m.rsplit("_", 1)[-1]


def ms(texto):
    """'12.3ms', '850.1µs' o '1.2s' en milisegundos."""
    v = re.match(r"([\d.]+)\s*(µs|us|ms|s|ns)", texto)
    if not v:
        return None
    n = float(v.group(1))
    return n * {"ns": 1e-6, "µs": 1e-3, "us": 1e-3, "ms": 1.0, "s": 1e3}[v.group(2)]


def ejecutar(args, tiempo=300):
    """Salida, milisegundos de reloj, código, milisegundos de CPU y memoria máxima (MB) del proceso."""
    import threading
    with tempfile.TemporaryFile("w+") as o:
        t = time.perf_counter()
        # Grupo propio: si se pasa de tiempo cae entero, compositor de medir.sh incluido.
        p = subprocess.Popen(args, stdout=o, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, text=True, start_new_session=True)
        reloj_fin = threading.Timer(tiempo, lambda: os.killpg(p.pid, 9))
        reloj_fin.start()
        # wait4 da el uso de este proceso solo, no el de todos los hijos.
        _, estado, uso = os.wait4(p.pid, 0)
        reloj = (time.perf_counter() - t) * 1e3
        reloj_fin.cancel()
        p.returncode = os.waitstatus_to_exitcode(estado)
        o.seek(0)
        return o.read(), reloj, p.returncode, (uso.ru_utime + uso.ru_stime) * 1e3, uso.ru_maxrss / 1024


def captura(b, f, tmp, guion=None):
    a = [b, "--captura", f, os.path.join(tmp, "c.png")] + (["--guion", guion] if guion else [])
    out, reloj, rc, cpu, rss = ejecutar(a)
    r = {}
    if rc != 0:
        print(f"  aviso: {os.path.basename(f)} falló: {out.strip()[-200:]}", file=sys.stderr)
        return r
    m = re.search(r"lectura (\S+), primer dibujo (\S+)", out)
    if m and not guion:
        r["lectura_ms"], r["primer_dibujo_ms"] = ms(m.group(1)), ms(m.group(2))
    m = re.search(r"repetido (\S+)", out)
    if m and not guion:
        r["redibujo_ms"] = ms(m.group(1))
    m = re.search(r"pasos \d+, media ([\d.]+) ms, máximo ([\d.]+) ms", out)
    if m:
        r["tecla_media_ms"], r["tecla_max_ms"] = float(m.group(1)), float(m.group(2))
    if not guion:
        r["captura_total_ms"], r["captura_cpu_ms"], r["captura_rss_MB"] = reloj, cpu, rss
    return r


def pdf(b, f, tmp):
    s = os.path.join(tmp, "s.pdf")
    if os.path.exists(s):
        os.remove(s)
    out, reloj, rc, _, _ = ejecutar([b, "--pdf", f, s])
    if rc != 0 or not os.path.exists(s):
        print(f"  aviso: PDF de {os.path.basename(f)} falló: {out.strip()[-200:]}", file=sys.stderr)
        return {}
    return {"pdf_ms": reloj, "pdf_KB": os.path.getsize(s) / 1024}


def ventana(b, archivos):
    """Arranque, memoria y CPU en reposo con ventana, en el weston invisible de medir.sh."""
    out = ejecutar(["bash", os.path.join(RAIZ, "herramientas", "medir.sh"), b] + archivos, tiempo=120 * len(archivos))[0]
    r = {}
    for linea in out.splitlines():
        m = re.match(r"#(\d+) (.*)", linea)
        if not m or "CERRADO" in linea:
            if "CERRADO" in linea:
                print(f"  aviso: {linea}", file=sys.stderr)
            continue
        d = r.setdefault(int(m.group(1)) - 1, {})
        tiempos = re.findall(r"(\d+) ms \((primer contenido|completo)\)", linea)
        if tiempos:
            d.setdefault("ventana_primero_ms", []).append(float(tiempos[0][0]))
            d.setdefault("ventana_completo_ms", []).append(float(tiempos[-1][0]))
        if p := re.search(r"PSS (\d+) MB", linea):
            d.setdefault("pss_MB", []).append(float(p.group(1)))
        if c := re.search(r"CPU en 2 s: (\d+) tics", linea):
            d.setdefault("cpu_reposo_tics", []).append(float(c.group(1)))
    return {archivos[i]: {k: statistics.median(v) for k, v in d.items()} for i, d in r.items()}


def medir(b, carpeta, veces, rapido):
    """{(archivo, métrica): valor} con la mediana de `veces` repeticiones."""
    archivos = [a for a in ARCHIVOS if not (rapido and a.startswith("grande"))]
    res = {}
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
        for a in archivos:
            f = os.path.join(carpeta, a)
            print(f"  {a}", file=sys.stderr)
            v = {}
            for _ in range(veces):
                for k, x in captura(b, f, tmp).items():
                    v.setdefault(k, []).append(x)
                for k, x in pdf(b, f, tmp).items():
                    v.setdefault(k, []).append(x)
                g = GUIONES.get(a.rsplit(".", 1)[1])
                if g:
                    for k, x in captura(b, f, tmp, g).items():
                        v.setdefault(k, []).append(x)
            for k, x in v.items():
                res[(a, k)] = statistics.median(x)
        if not rapido:
            os.environ["VECES"] = str(max(1, min(veces, 3)))
            for a, d in ventana(b, [os.path.join(carpeta, a) for a in archivos]).items():
                for k, x in d.items():
                    res[(os.path.basename(a), k)] = x
    res[("binario", "tam_KB")] = os.path.getsize(b) / 1024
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
    """Tabla con el cambio; en rojo lo que empeora más de un 10 %. Devuelve si algo empeoró."""
    peor = False
    print(f"\n{'archivo':14} {'métrica':20} {nombre_antes:>10} {'ahora':>10}  cambio")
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
    b = os.path.abspath(op("--bin", os.path.join(RAIZ, "target", "release", "oficina")))
    carpeta = op("--archivos", os.path.join(RAIZ, "target", "banco"))
    veces = int(op("--veces", "5"))
    rapido = "--rapido" in a
    contra = op("--contra")
    carga = os.getloadavg()[0]
    print(f"Midiendo {b} ({veces} veces, carga {carga:.1f} con {os.cpu_count()} núcleos)", file=sys.stderr)
    if contra:
        # Los dos binarios en las mismas condiciones: uno tras otro, varias rondas.
        contra = os.path.abspath(contra)
        ra, rb = {}, {}
        for i in range(veces):
            print(f" ronda {i + 1}: anterior", file=sys.stderr)
            for k, v in medir(contra, carpeta, 1, rapido).items():
                ra.setdefault(k, []).append(v)
            print(f" ronda {i + 1}: nuevo", file=sys.stderr)
            for k, v in medir(b, carpeta, 1, rapido).items():
                rb.setdefault(k, []).append(v)
        med = lambda r: {k: statistics.median(v) for k, v in r.items()}
        sys.exit(1 if comparar(med(ra), med(rb), "anterior") else 0)
    res = medir(b, carpeta, veces, rapido)
    if "--guardar" in a:
        commit = subprocess.run(["git", "-C", RAIZ, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
        cab = (f"# Línea base de herramientas/banco.sh (menos es mejor). Rehacer con --guardar.\n"
               f"# {time.strftime('%Y-%m-%d %H:%M')}, commit {commit}, {veces} veces, carga {carga:.1f}, {os.cpu_count()} núcleos\n")
        escribir(res, BASE, cab)
        print(f"Guardada en {BASE}", file=sys.stderr)
    if "--comparar" in a:
        ruta = op("--comparar")
        ruta = ruta if ruta and not ruta.startswith("--") else BASE
        sys.exit(1 if comparar(leer(ruta), res, "base") else 0)
    if "--guardar" not in a:
        for (ar, m), v in sorted(res.items()):
            print(f"{ar} {m} {v:.2f}")


if __name__ == "__main__":
    main()
