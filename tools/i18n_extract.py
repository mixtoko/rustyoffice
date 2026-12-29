#!/usr/bin/env python3
"""List the interface strings that still lack a translation.

Scans the Rust sources of the app (and a few UI tables in other crates) for
string literals that look like interface text, skips tests and developer
messages, and compares them with crates/app/i18n/en.tsv (Spanish<TAB>English).
Then checks every other language table (crates/app/i18n/<lang>.tsv, same
format, translating the Spanish keys of en.tsv): missing and extra keys,
placeholders and spaces that differ. A table named like `pt-BR.tsv` is a
regional overlay of `pt.tsv`: it only holds the lines that differ, so it is
never short of keys. The help of the spreadsheet functions
(crates/spreadsheet/src/help/<lang>.txt) is checked against the catalogue too:
functions without help or with other arguments. So is the guide of F1
(crates/app/i18n/guide/<lang>.txt): the same sentences, with the same gaps; and
the texts of the templates (crates/app/i18n/templates/<lang>.txt).

Usage:
  tools/i18n_extract.py            missing entries, ready to paste into en.tsv,
                                   then `lang<TAB>key<TAB>problem` for the others
  tools/i18n_extract.py --lang fr  keys fr.tsv lacks, as `Spanish<TAB>English` to translate
  tools/i18n_extract.py --todas    every UI-looking literal found
  tools/i18n_extract.py --sobran   entries in en.tsv no source uses any more
  tools/i18n_extract.py --templates   format!() strings with Spanish text (--plantillas also works)
                                          (candidates for trf!)
Exit status is always 0: the list is a to-do, not a failure.
"""
import os
import re
import sys

RAIZ = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
DIR_TABLAS = os.path.join(RAIZ, 'crates/app/i18n')
TABLA = os.path.join(DIR_TABLAS, 'en.tsv')
IGNORAR = os.path.join(RAIZ, 'crates/app/i18n/ignorar.txt')
FUENTES = ['crates/app/src']
# UI tables that live outside the app crate (chart types, paper sizes, margins...).
OTROS = ['crates/spreadsheet/src/objects.rs', 'crates/ooxml/src/paper.rs', 'crates/presentation/src/anim/presets.rs',
         'crates/presentation/src/transition.rs', 'crates/presentation/src/edit/line_names.rs', 'crates/presentation/src/edit/sounds.rs',
         'crates/presentation/src/edit/animations.rs', 'crates/ooxml/src/table_styles.rs', 'crates/presentation/src/link.rs',
         'crates/presentation/src/designs.rs', 'crates/presentation/src/edit/stroke.rs']

# Macros whose first literal is a format string, not text drawn as is.
FORMATO = {'format', 'write', 'writeln', 'format_args'}
# Developer output: never shown in the window.
NO_UI = {'println', 'eprintln', 'print', 'eprint', 'panic', 'assert', 'assert_eq', 'assert_ne', 'debug_assert',
         'debug_assert_eq', 'debug_assert_ne', 'unreachable', 'todo', 'unimplemented', 'include_str', 'include_bytes',
         'concat', 'env', 'matches', 'cfg', 'compile_error', 'expect', 'dbg'}
# These only with their `!`: a function that is called `say` is of the window.
NO_UI_MACROS = {'say!', 'say_raw!'}
SI_UI = {'tr', 'trf'}
# What the other crates write into documents in the language of the interface (`ooxml::word`).
PALABRAS = {'word', 'numbered'}
# Warnings and errors the other crates write in Spanish: `lang::message` translates them.
DIR_MOTORES = os.path.join(DIR_TABLAS, 'engine')
# `signatures` only writes developer errors: the app says what failed in its own words.
SIN_MENSAJES = ('app', 'fuzz', 'testdir', 'interop', 'signatures')
FRASE = re.compile(r'(?i:[áéíóúñ¿¡«]|\b(el|la|los|las|un|una|no|de|del|se|es|hay|que|con|en|para|son|ese|esa|esta|sin|tiene|tienen|falta|escribe|por)\b)')

# Key combinations: `lang::shortcut` translates them key by key (`tecla::Mayús`).
ATAJO = re.compile(r'((Ctrl|Mayús|Alt)\+)+\S+')
ESPANOL = re.compile(r'[A-Za-zÁÉÍÓÚÜÑáéíóúüñ]{2,}')


def literales(texto):
    """Yields (literal, macro or method before it, is_raw) for each string literal outside tests."""
    i, n = 0, len(texto)
    saltar_hasta = -1
    while i < n:
        c = texto[i]
        if texto.startswith('//', i):
            j = texto.find('\n', i)
            i = n if j < 0 else j
            continue
        if texto.startswith('/*', i):
            prof, i = 1, i + 2
            while i < n and prof:
                if texto.startswith('/*', i):
                    prof, i = prof + 1, i + 2
                elif texto.startswith('*/', i):
                    prof, i = prof - 1, i + 2
                else:
                    i += 1
            continue
        if texto.startswith('#[cfg(test)]', i) or texto.startswith('#[test]', i):
            i = fin_de_item(texto, i)
            continue
        m = re.match(r'(b?)r(#*)"', texto[i:i + 12]) if c in 'rb' and (i == 0 or not (texto[i - 1].isalnum() or texto[i - 1] == '_')) else None
        if m:
            cierre = '"' + m.group(2)
            ini = i + m.end()
            fin = texto.find(cierre, ini)
            fin = n if fin < 0 else fin
            if not m.group(1):
                yield texto[ini:fin], contexto(texto, i), True
            i = fin + len(cierre)
            continue
        if c == 'b' and texto.startswith('b"', i) and (i == 0 or not (texto[i - 1].isalnum() or texto[i - 1] == '_')):
            i = fin_cadena(texto, i + 2)
            continue
        if c == '"':
            fin = fin_cadena(texto, i + 1)
            yield desescapar(texto[i + 1:fin - 1]), contexto(texto, i), False
            i = fin
            continue
        if c == "'":
            # Char literal or lifetime.
            m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'])'", texto[i:i + 12])
            i += m.end() if m else 1
            continue
        i += 1


def fin_cadena(texto, i):
    while i < len(texto):
        if texto[i] == '\\':
            i += 2
            continue
        if texto[i] == '"':
            return i + 1
        i += 1
    return i


def desescapar(s):
    if '\\' not in s:
        return s
    s = re.sub(r'\\\n\s*', '', s)
    s = re.sub(r'\\u\{([0-9a-fA-F]+)\}', lambda m: chr(int(m.group(1), 16)), s)
    return s.replace('\\n', '\n').replace('\\t', '\t').replace('\\"', '"').replace("\\'", "'").replace('\\\\', '\\')


def fin_de_item(texto, i):
    """End of the item that follows an attribute: its `;` or its matching brace."""
    j = texto.find(']', i) + 1
    prof = 0
    while j < len(texto):
        c = texto[j]
        if c == '"':
            j = fin_cadena(texto, j + 1)
            continue
        if texto.startswith('//', j):
            j = texto.find('\n', j)
            if j < 0:
                return len(texto)
            continue
        if c == ';' and prof == 0:
            return j + 1
        if c == '{':
            prof += 1
        elif c == '}':
            prof -= 1
            if prof == 0:
                return j + 1
        j += 1
    return j


def contexto(texto, i):
    """Name of the macro or method whose argument list opens right before the literal."""
    previo = texto[max(0, i - 80):i].rstrip()
    m = re.search(r'([A-Za-z_][A-Za-z0-9_]*)\s*(!)?\s*\(\s*$', previo)
    if m:
        return m.group(1) + ('!' if m.group(2) else '')
    return ''


def parece_ui(s):
    t = s.strip()
    if len(t) < 2 or ATAJO.fullmatch(t) or not ESPANOL.search(t):
        return False
    # A sentence about formulas (a value or =$A$1), not markup.
    if len(FRASE.findall(t)) > 1 and ' ' in t and not re.search(r'</|/>|="|[\\|]', t) or re.fullmatch(r'\w+ \(Alt\+=\)', t):
        return True
    # ' > ' is a menu path (File > Save), not markup.
    if any(x in t.replace(' > ', ' ') for x in ('<', '>', '\\', '{', '}', '::', '=', '_', '#', '@')):
        return False
    if re.search(r'\w[:/.]\w', t) and ' ' not in t:
        return False  # paths, XML names, versions
    if t.startswith('.') or t.startswith('-') or t.startswith('Uso: '):
        return False  # file extensions, flags, the command-line help (printed, not drawn)
    if t.isupper() and ' ' not in t:
        return False  # formula functions, codes
    if t.isascii() and t.islower() and ' ' not in t:
        return False  # keys and identifiers
    if re.fullmatch(r'[A-Za-z]+[0-9]+', t):
        return False  # cell references
    if re.fullmatch(r'[a-z]+[A-Z][A-Za-z0-9]*', t) or (';' in t and ' ' not in t):
        return False  # OOXML names, desktop-file lists
    if re.fullmatch(r'((Ctrl|Alt|Mayús|Shift|Cmd|F[0-9]+|[A-Z0-9]|Intro|Supr|Inicio|Fin|Tab|Esc|RePág|AvPág|[+=\-,.])\+?)+', t) \
            and not re.search(r'Mayús|Intro|Supr|Inicio|Fin|RePág|AvPág', t):
        return False  # shortcuts that read the same in English
    return True


# Files with no interface text: package metadata (English already) and OS bindings, whose
# literals are registry keys, Objective-C selectors and folder names. Nor is what the fuzzer types, nor
# what is said to agents (mcp), in English for all of them.
SIN_INTERFAZ = ('crates/app/src/package.rs', 'crates/app/src/platform/', 'crates/app/src/ui/typing/', 'crates/app/src/mcp', 'crates/app/src/ui/agent.rs')


def rs_de(rutas):
    for r in rutas:
        r = os.path.join(RAIZ, r)
        if os.path.isfile(r):
            yield r
            continue
        for d, _, fs in os.walk(r):
            for f in sorted(fs):
                ruta = os.path.join(d, f)
                if f.endswith('.rs') and not (f == 'tests.rs' or f.endswith('_tests.rs')) and not os.path.relpath(ruta, RAIZ).startswith(SIN_INTERFAZ):
                    yield ruta


# Names that go through a function or a table before `word`.
NOMBRES = [('crates/presentation/src/template.rs', r'\b(?:ph|foot)\(\d, "([^"]+)"|=> "([^"]+)"|\("([A-ZÁ][^"]+)", "\w+"\)'),
           ('crates/odf/src/slides/write_pptx.rs', r'\("\w+", "([A-ZÁ][^"]+)"\)')]
# Lists of choices with words in lower case, which would pass for identifiers: only the first
# text of each pair is seen.
_PARES = r'const (?:OPERATORS|TEXTS|PERIODS|DUPLICATES|ENDS|EMPTY|SPECIAL_CHARS)\b[^=]*=(.*?)\n?\];'
MINUSCULAS = [('crates/app/src/ui/dialog/conditional.rs', _PARES), ('crates/app/src/ui/dialog/validation.rs', _PARES), ('crates/app/src/ui/writer.rs', _PARES)]


def extraer():
    """Returns (ui strings → first place, format templates → first place)."""
    ui, plantillas = {}, {}
    for ruta in rs_de(FUENTES + OTROS):
        texto = open(ruta, encoding='utf-8').read()
        rel = os.path.relpath(ruta, RAIZ)
        for s, ctx, _ in literales(texto):
            nombre = ctx.rstrip('!')
            if nombre in NO_UI or ctx in NO_UI_MACROS:
                continue
            if nombre == 'trf':
                ui.setdefault(s, rel)
                continue
            if nombre in FORMATO:
                if re.search(r'[A-Za-zÁÉÍÓÚÑáéíóúñ]{3,}(:? )', s) and not re.search(r'<|\[Desktop|oor:|--|=', s):
                    plantillas.setdefault(s, rel)
                continue
            if nombre == 'tr' or parece_ui(s):
                ui.setdefault(s, rel)
    for rel, patron in NOMBRES:
        for grupos in re.findall(patron, open(os.path.join(RAIZ, rel), encoding='utf-8').read()):
            ui.setdefault(''.join(grupos) if isinstance(grupos, tuple) else grupos, rel)
    for rel, tabla in MINUSCULAS:
        for bloque in re.findall(tabla, open(os.path.join(RAIZ, rel), encoding='utf-8').read(), re.S):
            for s in re.findall(r"""(?:\(|\[|', )"([^"]+)\"""", bloque):
                ui.setdefault(s, rel)
    for ruta in rs_de(['crates']):
        rel = os.path.relpath(ruta, RAIZ)
        if not rel.startswith(('crates/app/', 'crates/fuzz/')):
            for s, ctx, _ in literales(open(ruta, encoding='utf-8').read()):
                if ctx in PALABRAS and (s[:1] == '(' or s[:1].isupper() and not s.isupper()):
                    ui.setdefault(s, rel)
    return ui, plantillas


def extraer_motores():
    """Spanish sentences of the crates without interface, holes as `{}` → first place."""
    crates = os.path.join(RAIZ, 'crates')
    fuera = {'spreadsheet/src/catalog.rs', 'spreadsheet/src/labels.rs', 'ooxml/src/regional.rs', 'ooxml/src/paper.rs', 'ooxml/src/format.rs',
             'ooxml/src/table_styles.rs'}
    r = {}
    for c in sorted(os.listdir(crates)):
        if c in SIN_MENSAJES:
            continue
        for ruta in rs_de([f'crates/{c}/src']):
            rel = os.path.relpath(ruta, crates)
            if rel in fuera:
                continue
            for s, ctx, _ in literales(open(ruta, encoding='utf-8').read()):
                if ' ' not in s.strip() or ctx.rstrip('!') in NO_UI or ctx in NO_UI_MACROS or not FRASE.search(s) or re.search(r'^#|[<=|\n]', s):
                    continue
                r.setdefault(re.sub(r'\{[^{}]*\}', '{}', s), 'crates/' + rel)
    return r


def leer_tabla(ruta=TABLA):
    tabla = {}
    if os.path.exists(ruta):
        for l in open(ruta, encoding='utf-8'):
            l = l.rstrip('\n')
            if not l or l.startswith('#') or '\t' not in l:
                continue
            es, en = l.split('\t', 1)
            tabla[es.replace('\\\\', '\0').replace('\\n', '\n').replace('\0', '\\')] = en
    return tabla


def lineas_tabla(ruta):
    """(Spanish key, translation, line number) of each entry, escapes kept."""
    for n, l in enumerate(open(ruta, encoding='utf-8'), 1):
        l = l.rstrip('\n')
        if not l or l.startswith('#'):
            continue
        es, _, tr = l.partition('\t')
        yield es, tr, n


def huecos(s):
    """Placeholders of a template: `{}` in order, `{0}`... by number; `{{` `}}` are braces."""
    s = s.replace('{{', '').replace('}}', '')
    return sorted(re.findall(r'\{[0-9]*\}', s))


def otros_idiomas():
    """Language tables besides en.tsv, sorted: (code, path)."""
    for f in sorted(os.listdir(DIR_TABLAS)):
        if f.endswith('.tsv') and f != 'en.tsv':
            yield f[:-4], os.path.join(DIR_TABLAS, f)


def revisar_idioma(codigo, ruta, claves_en):
    """Problems of one language table against en.tsv: list of (key, problem)."""
    mal, vistas = [], set()
    superpuesta = '-' in codigo
    for es, tr, n in lineas_tabla(ruta):
        es = es.replace('\\\\', '\0').replace('\\n', '\n').replace('\0', '\\')  # same unescaping as leer_tabla
        if es in vistas:
            mal.append((es, f'line {n}: duplicate'))
        vistas.add(es)
        if es not in claves_en:
            mal.append((es, f'line {n}: extra (not in en.tsv)'))
            continue
        if not tr.strip():
            mal.append((es, f'line {n}: empty translation'))
            continue
        if '\t' in tr:
            mal.append((es, f'line {n}: more than one tab'))
        if huecos(es) != huecos(tr) and not (huecos(es) == ['{}'] * len(huecos(es)) and len(huecos(tr)) == len(huecos(es))):
            mal.append((es, f'line {n}: placeholders differ'))
        if tr.startswith(' ') != es.startswith(' ') or tr.endswith(' ') != es.endswith(' '):
            mal.append((es, f'line {n}: leading or trailing spaces differ'))
    if not superpuesta:
        mal.extend((es, 'missing') for es in claves_en if es not in vistas)
    return mal


# Help of the RustyCalc functions: `ENGLISH|arguments|help`, one line per function in the order of en.txt.
DIR_AYUDA = os.path.join(RAIZ, 'crates/spreadsheet/src/help')


def forma(argumentos):
    """Shape of an argument list: optional or not, where it repeats and the number each one ends in."""
    return [(a.startswith('['), a == '…', re.search(r'\d*$', a.strip('[]')).group()) for a in argumentos.split(';')] if argumentos else []


def revisar_ayuda():
    """Problems of the function help tables: list of (language, function, problem)."""
    mal = []

    def lee(codigo):
        r = {}
        for l in open(os.path.join(DIR_AYUDA, codigo + '.txt'), encoding='utf-8'):
            l = l.rstrip('\n')
            if not l or l.startswith('#'):
                continue
            c = l.split('|')
            if len(c) != 3 or not c[2].strip():
                mal.append((codigo, c[0], 'needs arguments and help'))
            elif c[0] in r:
                mal.append((codigo, c[0], 'duplicate'))
            else:
                r[c[0]] = (c[1], c[2])
        return r
    en = lee('en')
    # The catalogue has the Spanish texts and says which functions there are.
    fuente = open(os.path.join(RAIZ, 'crates/spreadsheet/src/catalog.rs'), encoding='utf-8').read()
    lineas = fuente.split('const TABLE: &str = "\\\n', 1)[1].split('";\n', 1)[0].split('\n')
    es = {c[0]: (c[7], c[8]) for c in (l.split('|') for l in lineas)}
    tablas = {f[:-4]: lee(f[:-4]) for f in sorted(os.listdir(DIR_AYUDA)) if f.endswith('.txt') and f != 'en.txt'}
    for codigo, t in [('en', en), *tablas.items()]:
        mal.extend((codigo, n, 'extra (not in the catalogue)') for n in t if n not in es)
        if '-' not in codigo:
            mal.extend((codigo, n, 'missing') for n in es if n not in t)
        mal.extend((codigo, n, 'arguments differ') for n, (a, _) in t.items() if n in es and forma(a) != forma(es[n][0]))
    return mal, len(es), 1 + len(tablas)


def leer_ignorar():
    if not os.path.exists(IGNORAR):
        return set()
    return {l.rstrip('\n').replace('\\n', '\n') for l in open(IGNORAR, encoding='utf-8') if l.strip() and not l.startswith('#')}


# The guide of F1: es.txt says how it is written.
DIR_GUIA = os.path.join(DIR_TABLAS, 'guide')


def revisar_guia():
    """Problems of the translations of the guide: list of (language, Spanish line, problem)."""
    def lineas(codigo):
        with open(os.path.join(DIR_GUIA, codigo + '.txt'), encoding='utf-8') as f:
            return [r.split('\t')[0] for r in f.read().splitlines() if r and not r.startswith(('#', '\t'))]
    es = lineas('es')
    mal = []
    codigos = sorted(f[:-4] for f in os.listdir(DIR_GUIA) if f.endswith('.txt') and f != 'es.txt')
    for codigo in codigos:
        otra = lineas(codigo)
        if len(otra) != len(es):
            mal.append((codigo, '', f'{len(otra)} lines instead of {len(es)}'))
        for a, b in zip(es, otra):
            if a[0] != b[0] and (a[0] in '=*' or b[0] in '=*') or a[0] == '=' and a != b:
                mal.append((codigo, a, f'other kind of line: {b}'))
                break
            if len(re.findall(r'\{[^}]*\}', a)) != len(re.findall(r'\{\d*\}', b)):
                mal.append((codigo, a, 'placeholders differ'))
    return mal, len(codigos)


# The texts of the built-in templates: es.txt says how they are written.
DIR_PLANTILLAS = os.path.join(DIR_TABLAS, 'templates')


def revisar_plantillas():
    """Problems of the texts of the templates: list of (language, section, problem)."""
    def secciones(codigo):
        r, actual = {}, None
        for l in open(os.path.join(DIR_PLANTILLAS, codigo + '.txt'), encoding='utf-8').read().splitlines():
            if l.startswith('='):
                actual = r.setdefault(l[1:], [])
            elif l and not l.startswith('#'):
                actual.append(l)
        return r
    es, mal = secciones('es'), []
    codigos = sorted(f[:-4] for f in os.listdir(DIR_PLANTILLAS) if f.endswith('.txt') and f != 'es.txt')
    for codigo in codigos:
        otra = secciones(codigo)
        for nombre, lineas in es.items():
            if nombre not in otra:
                # Only where that tax is known.
                if nombre != 'withholding':
                    mal.append((codigo, nombre, 'missing'))
            elif nombre != 'letter' and len(otra[nombre]) != len(lineas):
                mal.append((codigo, nombre, f'{len(otra[nombre])} lines instead of {len(lineas)}'))
    return mal, len(codigos)


def main():
    ui, plantillas = extraer()
    tabla, ignorar = leer_tabla(), leer_ignorar()
    if '--templates' in sys.argv or '--plantillas' in sys.argv:
        for s, r in sorted(plantillas.items(), key=lambda x: (x[1], x[0])):
            print(f'{r}\t{s!r}')
        return
    if '--sobran' in sys.argv:
        for s in sorted(set(tabla) - set(ui)):
            print(s.replace('\n', '\\n'))
        return
    if '--lang' in sys.argv:
        codigo = sys.argv[sys.argv.index('--lang') + 1]
        ruta = os.path.join(DIR_TABLAS, codigo + '.tsv')
        hay = {es for es, _, _ in lineas_tabla(ruta)} if os.path.exists(ruta) else set()
        for es, en, _ in lineas_tabla(TABLA):
            if es not in hay:
                print(f'{es}\t{en}')
        return
    todas = '--todas' in sys.argv
    motores = leer_tabla(os.path.join(DIR_MOTORES, 'en.tsv'))
    faltan = 0
    for s, r in sorted(ui.items(), key=lambda x: (x[1], x[0])):
        if not todas and (s in tabla or s in motores or s in ignorar):
            continue
        faltan += 1
        print(f'{s.replace(chr(10), "\\n")}\t\t# {r}')
    print(f'# {faltan} {"strings" if todas else "missing"}; {len(tabla)} in en.tsv, {len(ignorar)} ignored', file=sys.stderr)
    if todas:
        return
    n = 0
    for s, r in sorted(extraer_motores().items(), key=lambda x: (x[1], x[0])):
        if s not in motores and s not in tabla and s not in ignorar:
            n += 1
            print(f'engine\t{s}\t# {r}')
    print(f'# engine: {n} missing; {len(motores)} in engine/en.tsv', file=sys.stderr)
    for f in sorted(os.listdir(DIR_MOTORES)):
        if f != 'en.tsv':
            mal = revisar_idioma(f[:-4], os.path.join(DIR_MOTORES, f), set(motores))
            for es, problema in mal:
                print(f'engine/{f[:-4]}\t{es}\t# {problema}')
            print(f'# engine/{f[:-4]}: {len(mal)} problems', file=sys.stderr)
    mal, funciones, tablas = revisar_ayuda()
    for codigo, funcion, problema in mal:
        print(f'help/{codigo}\t{funcion}\t# {problema}')
    print(f'# function help: {len(mal)} problems; {funciones} functions, {tablas} tables', file=sys.stderr)
    mal, n = revisar_guia()
    for codigo, es, problema in mal:
        print(f'guide/{codigo}\t{es}\t# {problema}')
    print(f'# guide: {len(mal)} problems; {n} languages', file=sys.stderr)
    mal, n = revisar_plantillas()
    for codigo, nombre, problema in mal:
        print(f'templates/{codigo}\t{nombre}\t# {problema}')
    print(f'# templates: {len(mal)} problems; {n} languages', file=sys.stderr)
    claves_en = {es for es, _, _ in lineas_tabla(TABLA)}
    for codigo, ruta in otros_idiomas():
        mal = revisar_idioma(codigo, ruta, claves_en)
        for es, problema in mal:
            print(f'{codigo}\t{es}\t# {problema}')
        faltan_aqui = sum(1 for _, p in mal if p == 'missing')
        print(f'# {codigo}: {faltan_aqui} missing, {len(mal) - faltan_aqui} other problems', file=sys.stderr)


if __name__ == '__main__':
    main()
