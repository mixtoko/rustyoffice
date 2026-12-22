#!/usr/bin/env python3
"""Measures RustyOffice and LibreOffice the same way, for the README comparison.

  compare_libreoffice.py RUSTYOFFICE_BINARY FILE... [--runs N]

Each app opens each file in an invisible Weston (headless backend, 1600x1000, with a fake
seat, without which LibreOffice Impress aborts) with its protocol log on (`weston --debug`
+ `weston-debug proto`). "Window" runs from the exec to
the first frame (buffer attached and committed) of the toplevel whose title holds the file
name. Both apps show that window before the document is ready, so "Ready" runs until, after
the window, the app's process uses no CPU (at most one 10 ms tick) for 300 ms: the file is
loaded and drawn. For RustyOffice its own "completo" mark (RUSTYOFFICE_MEASURE=1) is printed too,
as a check. Three seconds after that, the PSS of the app (soffice.bin for LibreOffice) is
read from /proc/PID/smaps_rollup, and the CPU it uses over the next two seconds. The RustyOffice
binary is evicted from the page cache first, so it is paged in the way an installed one is.

Nothing of the user's is touched: both apps run on a private D-Bus session that cannot start
any service (LibreOffice's GTK window does not appear without a bus), with throwaway XDG
folders (XDG_RUNTIME_DIR too) and, for LibreOffice, a throwaway profile (-env:UserInstallation). One
unmeasured warm-up run per app and file comes first (LibreOffice creates its profile then);
the figures are the median of the measured runs. Everything is killed on exit.
"""
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from datetime import datetime

# Weston 16 adds its own number to surfaces: `wl_surface@18,4-2.commit()`.
LINEA = re.compile(r"^\[(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3})\]\[proto\] client \S+ \(PID (\d+)\) rq (\w+)@(\d+)(?:,[\d-]+)?\.(\w+)\((.*)\)$")


class Registro(threading.Thread):
    """Reads the protocol log and notes when each titled toplevel shows its first frame."""

    def __init__(self, flujo):
        super().__init__(daemon=True)
        self.flujo = flujo
        self.lock = threading.Lock()
        self.superficie = {}   # (pid, xdg_surface) -> wl_surface
        self.toplevel = {}     # (pid, xdg_toplevel) -> wl_surface
        self.titulo = {}       # (pid, wl_surface) -> title
        self.adjunto = set()   # (pid, wl_surface) with a buffer attached and not yet committed
        self.mapas = []        # (time, pid, title)

    def run(self):
        for b in self.flujo:
            m = LINEA.match(b.decode("utf-8", "replace").rstrip("\n"))
            if not m:
                continue
            t = datetime.strptime(m[1], "%Y-%m-%d %H:%M:%S.%f").timestamp()
            pid, clase, obj, metodo, args = int(m[2]), m[3], int(m[4]), m[5], m[6]
            with self.lock:
                if clase == "xdg_wm_base" and metodo == "get_xdg_surface":
                    n = re.findall(r"@(\d+)", args)
                    if len(n) == 2:
                        self.superficie[(pid, int(n[0]))] = int(n[1])
                elif clase == "xdg_surface" and metodo == "get_toplevel":
                    n = re.findall(r"@(\d+)", args)
                    if n and (pid, obj) in self.superficie:
                        self.toplevel[(pid, int(n[0]))] = self.superficie[(pid, obj)]
                elif clase == "xdg_toplevel" and metodo == "set_title":
                    s = self.toplevel.get((pid, obj))
                    if s is not None:
                        self.titulo[(pid, s)] = args.strip('"')
                elif clase == "wl_surface" and metodo == "attach" and "wl_buffer@" in args:
                    self.adjunto.add((pid, obj))
                elif clase == "wl_surface" and metodo == "commit" and (pid, obj) in self.adjunto:
                    self.adjunto.discard((pid, obj))
                    titulo = self.titulo.get((pid, obj))
                    if titulo is not None:
                        self.mapas.append((t, pid, titulo))

    def primer_mapa(self, desde, nombre):
        with self.lock:
            for t, pid, titulo in self.mapas:
                if t >= desde - 0.002 and nombre in titulo:
                    return t
        return None

    def pid_del_mapa(self, desde, nombre):
        """The client that mapped that window, as weston saw it."""
        with self.lock:
            for t, pid, titulo in self.mapas:
                if t >= desde - 0.002 and nombre in titulo:
                    return pid
        return None


def hijos():
    """pid -> list of child pids, from /proc."""
    h = {}
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                with open(f"/proc/{d}/stat") as f:
                    ppid = int(f.read().rsplit(")", 1)[1].split()[1])
                h.setdefault(ppid, []).append(int(d))
            except (OSError, ValueError, IndexError):
                pass
    return h


def arbol(pid):
    h, v, pila = hijos(), [], [pid]
    while pila:
        p = pila.pop()
        v.append(p)
        pila.extend(h.get(p, []))
    return v


def nombre(pid):
    try:
        with open(f"/proc/{pid}/comm") as f:
            return f.read().strip()
    except OSError:
        return ""


def pss_mb(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            for l in f:
                if l.startswith("Pss:"):
                    return int(l.split()[1]) / 1024
    except OSError:
        pass
    return 0.0


def tics(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            c = f.read().rsplit(")", 1)[1].split()
        return int(c[11]) + int(c[12])
    except (OSError, ValueError, IndexError):
        return 0


def out_of_page_cache(path):
    """Evicts a binary from the page cache, as tools/bench.py does: a freshly built or copied
    binary sits there in large folios that are mapped whole on a fault, and showed up to 5 MB
    more PSS than the same bytes paged in by the program's own faults (LibreOffice's
    installed files always come in the second way)."""
    try:
        fd = os.open(path, os.O_RDONLY)
        try:
            os.fsync(fd)  # Dirty pages (a binary just linked) are not dropped.
            os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
        finally:
            os.close(fd)
    except (OSError, AttributeError) as e:
        print(f"warning: could not drop {path} from the page cache: {e}", file=sys.stderr)


def medir(cmd, env, archivo, registro, es_lo, tope=120):
    """One run: (seconds to first frame, to ready, to RustyOffice's own mark or None, PSS MB, CPU ticks in 2 s)."""
    t0 = time.time()
    p = subprocess.Popen(cmd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                         stderr=subprocess.PIPE, start_new_session=True)
    completo = []
    principal = None

    def leer_err():
        for b in p.stderr:
            # RUSTYOFFICE_MEASURE=1: RustyOffice says when the document is fully drawn.
            if b"completo" in b and not completo:
                completo.append(time.time())
    threading.Thread(target=leer_err, daemon=True).start()
    try:
        base = os.path.basename(archivo)
        mapa = None
        while time.time() - t0 < tope and p.poll() is None:
            mapa = registro.primer_mapa(t0, base)
            if mapa is not None:
                break
            time.sleep(0.01)
        # The process that owns the window: not LibreOffice's oosplash launcher, and
        # LibreOffice sometimes restarts soffice.bin outside the launcher's tree.
        quien = "soffice.bin" if es_lo else os.path.basename(cmd[3])[:15]
        principal = registro.pid_del_mapa(t0, base) if mapa is not None else None
        if principal is None or nombre(principal) != quien:
            principal = next((q for q in arbol(p.pid) if nombre(q) == quien), p.pid)
        # Ready: 300 ms in a row with at most one tick of CPU.
        muestras = [(time.time(), tics(principal))]
        listo_t = None
        while mapa is not None and time.time() - t0 < tope:
            time.sleep(0.05)
            muestras.append((time.time(), tics(principal)))
            viejas = [m for m in muestras if m[0] <= muestras[-1][0] - 0.3]
            if viejas and muestras[-1][1] - viejas[-1][1] <= 1:
                listo_t = viejas[-1][0]
                break
        if mapa is None:
            if os.environ.get("COMPARAR_DEPURAR"):
                print(registro.mapas[-5:], registro.titulo, file=sys.stderr)
            return None
        time.sleep(3)
        pss = pss_mb(principal)
        a = tics(principal)
        time.sleep(2)
        cpu = tics(principal) - a
        marca = (completo[0] - t0) if completo else None
        return mapa - t0, max(listo_t, mapa) - t0 if listo_t else None, marca, pss, cpu
    finally:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        # A soffice.bin that left the launcher's group goes too (only if it is ours).
        for q in [principal] + [m[1] for m in registro.mapas if m[0] >= t0]:
            if q and q != p.pid and nombre(q) == "soffice.bin":
                try:
                    os.kill(q, signal.SIGKILL)
                except ProcessLookupError:
                    pass
        p.wait()


def compositor(env, procesos):
    """An invisible weston and the reader of its protocol log, for one run: weston 16.0.93 ends
    when the client it was showing is killed. Adds them to `procesos`, for `cerrar`."""
    weston = subprocess.Popen(["weston", "--backend=headless", "--socket=comparar", "--width=1600", "--height=1000", "--fake-seat",
                               "--idle-time=0", "--debug"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                              start_new_session=True)
    procesos.append(weston)
    for _ in range(100):
        if os.path.exists(os.path.join(env["XDG_RUNTIME_DIR"], "comparar")):
            break
        time.sleep(0.05)
    depurador = subprocess.Popen(["stdbuf", "-oL", "weston-debug", "proto"], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                 start_new_session=True)
    procesos.append(depurador)
    registro = Registro(depurador.stdout)
    registro.start()
    time.sleep(0.5)  # The socket is there a moment before weston answers.
    return registro


def cerrar(procesos):
    while procesos:
        p = procesos.pop()
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        p.wait()


def main():
    # A plain kill must still go through the cleanup below.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    a = sys.argv[1:]
    veces = 5
    if "--runs" in a:
        i = a.index("--runs")
        veces = int(a[i + 1])
        del a[i:i + 2]
    if len(a) < 2:
        sys.exit(__doc__)
    binario, archivos = os.path.realpath(a[0]), [os.path.realpath(x) for x in a[1:]]
    out_of_page_cache(binario)
    soffice = shutil.which("soffice")
    tmp = tempfile.mkdtemp(prefix="comparar-", dir=os.environ.get("TMPDIR"))
    os.chmod(tmp, 0o700)
    procesos = []
    try:
        rt = os.path.join(tmp, "rt")
        os.mkdir(rt, 0o700)
        env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS")}
        env.update(XDG_RUNTIME_DIR=rt, WAYLAND_DISPLAY="comparar", XDG_CONFIG_HOME=f"{tmp}/config", XDG_STATE_HOME=f"{tmp}/state",
                   XDG_CACHE_HOME=f"{tmp}/cache", XDG_DATA_HOME=f"{tmp}/data", NO_AT_BRIDGE="1", GTK_A11Y="none",
                   SAL_USE_VCLPLUGIN="gtk3", GDK_BACKEND="wayland", RUSTYOFFICE_MEASURE="1", TMPDIR=tmp,
                   LANG="en_US.UTF-8", LC_ALL="en_US.UTF-8")
        perfil = f"file://{tmp}/lo-profile"
        # A session bus with no service directories: nothing gets activated (gvfs, portals...).
        with open(f"{tmp}/bus.conf", "w") as f:
            # tmpdir= gives an abstract socket on Linux: no file, and no path length limit.
            f.write('<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>'
                    '<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/>'
                    '<allow own="*"/></policy></busconfig>')
        bus = ["dbus-run-session", f"--config-file={tmp}/bus.conf", "--"]
        # The component directly, as its desktop file does: `rustyoffice FILE` would hand the
        # file to a new process and exit.
        componente = {".docx": "rustywriter", ".xlsx": "rustycalc", ".csv": "rustycalc", ".pptx": "rustyimpress", ".odg": "rustydraw"}
        apps = [("RustyOffice", lambda f: bus + [binario, "--component", componente.get(os.path.splitext(f)[1].lower(), "rustywriter"), f], False)]
        if soffice:
            apps.append(("LibreOffice", lambda f: bus + [soffice, f"-env:UserInstallation={perfil}",
                                                    "--norestore", "--nologo", "--nodefault", f], True))
        print(f"# {datetime.now():%Y-%m-%d %H:%M}, load average {os.getloadavg()[0]:.2f}, {os.cpu_count()} CPUs, {veces} runs + 1 warm-up")
        print("| File | App | Window (s) | Ready (s) | RustyOffice's own mark (s) | PSS (MB) | CPU ticks in 2 s idle |")
        print("|---|---|---|---|---|---|---|")
        os.mkdir(f"{tmp}/files")
        for original in archivos:
            # A copy, so LibreOffice's lock files (left behind when it is killed) stay in tmp.
            archivo = shutil.copy(original, f"{tmp}/files/")
            for app, cmd, es_lo in apps:
                r = []
                for k in range(veces + 1):
                    for x in ("comparar", "comparar.lock"):
                        if os.path.exists(os.path.join(rt, x)):
                            os.remove(os.path.join(rt, x))
                    registro = compositor(env, procesos)
                    x = medir(cmd(archivo), env, archivo, registro, es_lo)
                    cerrar(procesos)
                    for f in os.listdir(f"{tmp}/files"):
                        if f.startswith(".~lock."):
                            os.remove(f"{tmp}/files/{f}")
                    if x is None:
                        print(f"<!-- {app} {os.path.basename(archivo)} run {k}: no window -->", file=sys.stderr)
                        continue
                    if k:
                        r.append(x)
                if not r:
                    print(f"| {os.path.basename(archivo)} | {app} | failed | | | | |")
                    continue
                med = lambda i: statistics.median(v[i] for v in r if v[i] is not None) if any(v[i] is not None for v in r) else None
                f3 = lambda v: "-" if v is None else f"{v:.3f}"
                print(f"| {os.path.basename(archivo)} | {app} | {f3(med(0))} | {f3(med(1))} | {f3(med(2))} | "
                      f"{med(3):.0f} | {med(4):.0f} |", flush=True)
        print(f"# load average after: {os.getloadavg()[0]:.2f}")
    finally:
        cerrar(procesos)
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
