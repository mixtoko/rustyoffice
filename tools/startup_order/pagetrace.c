// Records which code pages of a program run, in the order they are first used.
//
// Loaded with LD_PRELOAD by tools/startup_order.py. Before main, it takes away access to the
// executable's code; the first instruction fetched on each page then faults, the handler writes
// the address (as an offset into the code mapping) to $PAGETRACE_OUT.<pid> and gives that page
// back. Only the first function to run on each page is seen, which is why the script runs a few
// passes, relinking in between. Rust's own SIGSEGV handler (stack overflow) stays out: std only
// installs it where there is none. Linux only; for developers, never shipped.
#define _GNU_SOURCE
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

static unsigned long lo, hi;
static int out = -1;

static void put(unsigned long a) {
    char b[24], t[20];
    int n = 0, k = 0;
    do { t[k++] = "0123456789abcdef"[a & 15]; a >>= 4; } while (a);
    while (k) b[n++] = t[--k];
    b[n++] = '\n';
    (void)!write(out, b, n);
}

static void handler(int sig, siginfo_t *si, void *uc) {
    (void)uc;
    unsigned long a = (unsigned long)si->si_addr;
    if (a >= lo && a < hi) {
        mprotect((void *)(a & ~4095UL), 4096, PROT_READ | PROT_EXEC);
        put(a - lo);
        return;
    }
    // A real crash: let it happen.
    signal(sig, SIG_DFL);
}

__attribute__((constructor)) static void start(void) {
    const char *o = getenv("PAGETRACE_OUT");
    if (!o) return;
    char exe[4096];
    ssize_t n = readlink("/proc/self/exe", exe, sizeof exe - 1);
    if (n <= 0) return;
    exe[n] = 0;
    // Only the program itself, not helpers it runs (they inherit LD_PRELOAD).
    const char *only = getenv("PAGETRACE_ONLY");
    if (only && !strstr(exe, only)) return;
    FILE *m = fopen("/proc/self/maps", "r");
    if (!m) return;
    char line[8192];
    while (fgets(line, sizeof line, m)) {
        unsigned long a, b, off;
        char perm[8];
        size_t l = strlen(line);
        if (l && line[l - 1] == '\n') line[--l] = 0;
        if (sscanf(line, "%lx-%lx %7s %lx", &a, &b, perm, &off) == 4 && perm[2] == 'x' && l >= (size_t)n &&
            strcmp(line + l - n, exe) == 0) {
            lo = a;
            hi = b;
            break;
        }
    }
    fclose(m);
    if (!lo) return;
    char path[4200];
    snprintf(path, sizeof path, "%s.%d", o, getpid());
    out = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
    if (out < 0) return;
    struct sigaction sa;
    memset(&sa, 0, sizeof sa);
    sa.sa_sigaction = handler;
    sa.sa_flags = SA_SIGINFO | SA_NODEFER;
    sigaction(SIGSEGV, &sa, 0);
    sigaction(SIGBUS, &sa, 0);
    mprotect((void *)lo, hi - lo, PROT_NONE);
}
