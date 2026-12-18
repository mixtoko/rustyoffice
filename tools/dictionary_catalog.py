#!/usr/bin/env python3
"""Regenerate crates/spellcheck/src/catalog.tsv: the dictionaries offered in
Tools > Languages and Dictionaries, pinned to one commit of the official LibreOffice
dictionaries repository (its GitHub mirror), with the size and SHA-256 of every file.

The app downloads each file from raw.githubusercontent.com at that commit and refuses it
unless its size and hash match the catalog. Nothing is bundled: the user downloads them.

Usage: tools/dictionary_catalog.py [COMMIT]   (default: the commit below)
Files are hashed while streaming; nothing is written to disk but the catalog.
"""
import hashlib
import json
import os
import sys
import urllib.request

COMMIT = sys.argv[1] if len(sys.argv) > 1 else '79195b017e6d70151337856c59e7d13d311d6630'
REPO = 'LibreOffice/dictionaries'
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates/spellcheck/src/catalog.tsv')

# code, folder, licences (spelling; hyphenation; thesaurus) as stated in the folder's README
# and licence files, then the files: (path in the folder, name once installed, kind).
# Kinds: spell (.aff/.dic), hyph, thes (.dat; the .idx is built when installing), doc.
def p(code, folder, lic, files):
    return (code, folder, lic, files)

ES_DOCS = [('LICENSE.md', 'LICENSE.md', 'doc'), ('README_hunspell_es.txt', 'README_hunspell_es.txt', 'doc'), ('README_hyph_es.txt', 'README_hyph_es.txt', 'doc'), ('README_th_es.txt', 'README_th_es.txt', 'doc')]
def es(code):
    return p(code, 'es', ('GPL-3.0+ / LGPL-3.0+ / MPL-1.1+', 'GPL-3.0+ / LGPL-3.0+ / MPL-1.1+', 'LGPL-2.1'),
             [(f'{code}.aff', f'{code}.aff', 'spell'), (f'{code}.dic', f'{code}.dic', 'spell'), ('hyph_es.dic', 'hyph_es.dic', 'hyph'), ('th_es_v2.dat', 'th_es_v2.dat', 'thes')] + ES_DOCS)
def en(code, hyph, readme, lic_spell):
    return p(code, 'en', (lic_spell, 'BSD-style', 'WordNet (BSD-style)'),
             [(f'{code}.aff', f'{code}.aff', 'spell'), (f'{code}.dic', f'{code}.dic', 'spell'), (f'hyph_{hyph}.dic', f'hyph_{hyph}.dic', 'hyph'), ('th_en_US_v2.dat', 'th_en_US_v2.dat', 'thes'),
              (readme, readme, 'doc'), (f'README_hyph_{hyph}.txt', f'README_hyph_{hyph}.txt', 'doc'), ('WordNet_license.txt', 'WordNet_license.txt', 'doc')])
def de(code, th):
    return p(code, 'de', ('GPL-2.0 / GPL-3.0 / OASIS', 'LGPL-2.0+', 'LGPL-2.1+'),
             [(f'{code}_frami.aff', f'{code}.aff', 'spell'), (f'{code}_frami.dic', f'{code}.dic', 'spell'), (f'hyph_{code}.dic', f'hyph_{code}.dic', 'hyph'), (f'th_{th}_v2.dat', f'th_{th}_v2.dat', 'thes'),
              ('README_de_DE_frami.txt', 'README_de_DE_frami.txt', 'doc'), ('README_hyph_de.txt', 'README_hyph_de.txt', 'doc'), ('README_thesaurus.txt', 'README_thesaurus.txt', 'doc')])
def simple(code, folder, lic, hyph=None, thes=None, docs=(), aff=None):
    stem = aff or code
    f = [(f'{stem}.aff', f'{code}.aff', 'spell'), (f'{stem}.dic', f'{code}.dic', 'spell')]
    if hyph:
        f.append((hyph, os.path.basename(hyph), 'hyph'))
    if thes:
        f.append((thes[0], thes[1], 'thes'))
    f += [(d, os.path.basename(d), 'doc') for d in docs]
    return p(code, folder, lic, f)

PACKAGES = [
    es('es_ES'), es('es_MX'), es('es_AR'), es('es_CO'), es('es_US'),
    simple('ca_ES', 'ca', ('GPL-2.0+ / LGPL-2.1+', 'GPL-3.0+ / LGPL-3.0+', 'CC-BY-4.0'), 'dictionaries/hyph_ca.dic', ('dictionaries/th_ca_ES_v3.dat', 'th_ca_ES.dat'),
           ['LICENSES-en.txt', 'README_ca.txt', 'README_hyph_ca.txt', 'README_thes_ca.txt'], aff='dictionaries/ca'),
    simple('gl_ES', 'gl', ('GPL-3.0', 'GPL-3.0', 'LGPL-2.1'), 'hyph_gl.dic', ('thesaurus_gl.dat', 'th_gl_ES.dat'), ['README', 'README_hyph-gl.txt', 'COPYING_th_gl']),
    simple('an_ES', 'an_ES', ('GPL-3.0+ / LGPL-3.0+ / MPL-1.1', '', ''), docs=['LICENSES-en.txt', 'README_an_ES.txt']),
    simple('oc_FR', 'oc_FR', ('GPL', '', ''), docs=['LICENSES-en.txt', 'README_oc_FR.txt']),
    en('en_US', 'en_US', 'README_en_US.txt', 'SCOWL (BSD-style)'),
    en('en_GB', 'en_GB', 'README_en_GB.txt', 'LGPL'),
    en('en_AU', 'en_GB', 'README_en_AU.txt', 'SCOWL (BSD-style)'),
    en('en_CA', 'en_US', 'README_en_CA.txt', 'SCOWL (BSD-style)'),
    simple('fr_FR', 'fr_FR', ('MPL-2.0', 'LGPL / MIT', 'LGPL-2.1+'), 'dictionaries/hyph_fr.dic', ('dictionaries/thes_fr.dat', 'th_fr_FR.dat'),
           ['dictionaries/README_dict_fr.txt', 'dictionaries/README_hyph_fr.txt', 'dictionaries/README_thes_fr.txt'], aff='dictionaries/fr'),
    de('de_DE', 'de_DE'), de('de_AT', 'de_DE'), de('de_CH', 'de_CH'),
    simple('it_IT', 'it_IT', ('GPL-3.0', 'LGPL', 'GPL-3.0'), 'hyph_it_IT.dic', ('th_it_IT_v2.dat', 'th_it_IT_v2.dat'), ['README_it_IT.txt', 'README_hyph_it_IT.txt', 'README_th_it_IT.txt']),
    simple('pt_PT', 'pt_PT', ('GPL-2.0 / LGPL-2.1 / MPL-1.1', 'GPL', 'CC-BY-3.0'), 'hyph_pt_PT.dic', ('th_pt_PT.dat', 'th_pt_PT.dat'), ['LICENSES.txt', 'README_pt_PT.txt', 'README_hyph_pt_PT.txt', 'README_th_pt_PT.txt']),
    simple('pt_BR', 'pt_BR', ('LGPL-3.0 / MPL', 'LGPL-3.0 / MPL', 'BSD-style'), 'hyph_pt_BR.dic', ('th_pt_BR.dat', 'th_pt_BR.dat'), ['README_en.txt', 'README_pt_BR.txt', 'README_hyph_pt_BR.txt', 'license-thes.readme']),
    simple('nl_NL', 'nl_NL', ('BSD-3-Clause / CC-BY-3.0', 'BSD-3-Clause / CC-BY-3.0', ''), 'hyph_nl_NL.dic', None, ['LICENSE.txt', 'README.md']),
    simple('pl_PL', 'pl_PL', ('GPL / LGPL / MPL / Apache-2.0 / CC-BY-SA', 'LGPL-2.1', 'LGPL-2.1'), 'hyph_pl_PL.dic', ('th_pl_PL_v2.dat', 'th_pl_PL_v2.dat'), ['README_en.txt', 'README_pl.txt', 'README_pl_PL.txt']),
    simple('ru_RU', 'ru_RU', ('BSD-style', 'LGPL', 'LGPL-2.1'), 'hyph_ru_RU.dic', ('th_ru_RU_M_aot_and_v2.dat', 'th_ru_RU.dat'), ['README_ru_RU.txt', 'README_thes_ru_RU_M_aot_and_v2.txt']),
    simple('uk_UA', 'uk_UA', ('MPL-1.1', 'GPL', 'GPL / LGPL / MPL'), 'hyph_uk_UA.dic', ('th_uk_UA.dat', 'th_uk_UA.dat'), ['README_uk_UA.txt', 'README_hyph_uk_UA.txt', 'README_th_uk_UA.txt']),
    simple('cs_CZ', 'cs_CZ', ('GPL', 'GPL', 'GPL'), 'hyph_cs_CZ.dic', ('thes_cs_CZ.dat', 'th_cs_CZ.dat'), ['README_en.txt']),
    simple('sk_SK', 'sk_SK', ('GPL-2.0 / LGPL-2.1 / MPL-1.1', 'GPL-2.0 / LGPL-2.1 / MPL-1.1', 'see README'), 'hyph_sk_SK.dic', ('th_sk_SK_v2.dat', 'th_sk_SK_v2.dat'), ['LICENSE.txt', 'README_en.txt', 'README_th_sk_SK_v2.txt']),
    simple('sl_SI', 'sl_SI', ('GPL / LGPL', 'LPPL', 'GPL / LGPL'), 'hyph_sl_SI.dic', ('th_sl_SI_v2.dat', 'th_sl_SI_v2.dat'), ['README_sl_SI.txt', 'README_hyph_sl_SI.txt', 'README_th_sl_SI.txt']),
    simple('hr_HR', 'hr_HR', ('GPL-2.0 / LGPL-2.1 / MPL-1.1', 'LGPL', ''), 'hyph_hr_HR.dic', None, ['README_hr_HR.txt', 'README_hyph_hr_HR.txt']),
    simple('ro_RO', 'ro', ('GPL-2.0+ / LGPL-2.1+ / MPL-1.1', 'GPL-2.0+ / LGPL-2.1+ / MPL-1.1', 'GPL-2.0+ / LGPL-2.1+ / MPL-1.1'), 'hyph_ro_RO.dic', ('th_ro_RO_v2.dat', 'th_ro_RO_v2.dat'), ['README_EN.txt']),
    simple('el_GR', 'el_GR', ('MPL-1.1 / GPL-2.0 / LGPL-2.1', 'LGPL', ''), 'hyph_el_GR.dic', None, ['README_el_GR.txt', 'README_hyph_el_GR.txt']),
    simple('da_DK', 'da_DK', ('GPL-2.0 / LGPL-2.1 / MPL-1.1', 'LGPL', 'GPL-2.0 / LGPL-2.1 / MPL-1.1'), 'hyph_da_DK.dic', ('th_da_DK.dat', 'th_da_DK.dat'), ['README_da_DK.txt', 'HYPH_da_DK_README.txt']),
    simple('sv_SE', 'sv_SE', ('LGPL-3.0', 'MPL / LGPL-3.0+', 'permissive (Synlex)'), 'hyph_sv.dic', ('th_sv_SE.dat', 'th_sv_SE.dat'), ['LICENSE_en_US.txt', 'README_hyph_sv.txt', 'README_th_sv_SE.txt'], aff='dictionaries/sv_SE'),
    simple('nb_NO', 'no', ('GPL-2.0 / CC-BY-4.0', 'GPL', 'GPL-2.0 / CC-BY-4.0'), 'hyph_nb_NO.dic', ('th_nb_NO_v2.dat', 'th_nb_NO_v2.dat'), ['README', 'README_hyph_NO.txt']),
    simple('hu_HU', 'hu_HU', ('MPL-2.0 / LGPL-3.0+', 'MPL / GPL / LGPL', 'GPL-2.0'), 'hyph_hu_HU.dic', ('th_hu_HU_v2.dat', 'th_hu_HU_v2.dat'), ['README_hu_HU.txt', 'README_hyph_hu_HU.txt', 'README_th_hu_HU_v2.txt']),
]


def fetch(url):
    req = urllib.request.Request(url, headers={'User-Agent': 'dictionary-catalog'})
    return urllib.request.urlopen(req, timeout=120)


def main():
    tree = json.load(fetch(f'https://api.github.com/repos/{REPO}/git/trees/{COMMIT}?recursive=1'))
    if tree.get('truncated'):
        sys.exit('tree truncated')
    sizes = {e['path']: e['size'] for e in tree['tree'] if e['type'] == 'blob'}
    blobs = {e['path']: e['sha'] for e in tree['tree'] if e['type'] == 'blob'}
    hashes = {}
    lines = [f'# Generated by tools/dictionary_catalog.py from {REPO} at this commit; do not edit by hand.', f'commit\t{COMMIT}']
    for code, folder, lic, files in PACKAGES:
        lines.append('package\t' + '\t'.join([code, folder, *lic]))
        for src, dst, kind in files:
            path = f'{folder}/{src}'
            if path not in sizes:
                sys.exit(f'missing {path}')
            if path not in hashes:
                # The download must be the very blob the commit's tree names: same size and the
                # same git object id (SHA-1 of "blob <size>\0" + data), or nothing is written.
                h = hashlib.sha256()
                g = hashlib.sha1(b'blob %d\0' % sizes[path])
                n = 0
                with fetch(f'https://raw.githubusercontent.com/{REPO}/{COMMIT}/{path}') as r:
                    while True:
                        b = r.read(1 << 20)
                        if not b:
                            break
                        h.update(b)
                        g.update(b)
                        n += len(b)
                if n != sizes[path] or g.hexdigest() != blobs[path]:
                    sys.exit(f'{path}: download does not match the git tree (size {n}, expected {sizes[path]})')
                hashes[path] = h.hexdigest()
                print(path, sizes[path], file=sys.stderr)
            lines.append('file\t' + '\t'.join([kind, src, dst, str(sizes[path]), hashes[path]]))
    with open(OUT, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
