//! What language a text without one is in, by the little words that no text can do without.

/// The language, the tag it goes by when there is nothing better to choose by, and its words.
const WORDS: [(&str, &str); 11] = [
    ("en-US", "the of and to in is are was were that it for on with as at by this be have has had not from or an but they which you we their will would there been its can about when what who into than them these some our your his her she he if all more after before"),
    ("es-ES", "el la los las de del y en que es son era fue un una unos unas por para con no se su sus al lo como más pero este esta estos estas ha han hay muy también sin sobre entre cuando porque desde hasta donde nos ser está están todo todos o si"),
    ("fr-FR", "le la les de des du et en est sont était un une dans que qui pour par sur avec ne pas au aux ce cette ces il elle ils nous vous se sa son ses leur leurs plus mais ou où été être fait comme tout tous sans à"),
    ("de-DE", "der die das den dem des und ist sind war ein eine einen einem einer eines in im zu zum zur mit von vom für auf nicht sich auch es an als bei nach aus wie oder aber wird werden wurde hat haben dass wenn nur noch über durch sie wir ich"),
    ("it-IT", "il lo la i gli le di del della dei delle degli e è in nel nella che un una uno per con non si da dal dalla al alla sono era come più ma questo questa questi anche sul sulla o ha hanno ci essere stato loro tra se quando"),
    ("pt-PT", "o a os as de do da dos das e é em no na nos nas que um uma para por com não se ao à pelo pela mais mas como são foi ser está também muito seu sua seus suas ou quando entre sem sobre até isso este esta tem"),
    ("ca-ES", "el la els les de del dels i és en que un una uns unes per amb no es se al als com més però aquest aquesta aquests aquestes ha han són era va van també molt seu seva sense sobre entre quan perquè fins ser està tot tots o si hi ho pel pels a"),
    ("gl-ES", "o a os as de do da dos das e é en no na nos nas que un unha uns unhas para por con non se ao á polo pola máis pero como son foi ser está tamén moi seu súa seus súas ou cando entre sen sobre ata isto este esta ten hai"),
    ("eu-ES", "eta da ez du bat dira dute izan baina ere hau hori den dela duen beste egin zen edo zuen dago daude behar dituzte ditu bere bezala gero oso baino arte bidez gabe duten diren zituen zuten egiten izango"),
    ("nl-NL", "de het een en van in is zijn was dat die op te voor met niet aan er om ook als bij naar uit maar door of wordt worden werd heeft hebben had dan nog wel wat we ze hij zij deze dit over tot geen kan je meer"),
    ("pl-PL", "i w z na do nie się jest są był była to że o od po za przez dla jak ale oraz lub który która które tego jego jej ich być przy tak już tylko co może pod czy tym także ze we a"),
];
/// Words that are read: those of a few pages.
const MOST: usize = 4000;

/// A place of the table: where the word begins in the list of the first language that has it, its length, and
/// the languages that have it, a bit for each.
#[derive(Clone, Copy)]
struct Entry {
    of: u16,
    first: u8,
    at: u16,
    len: u8,
}
const EMPTY: Entry = Entry { of: 0, first: 0, at: 0, len: 0 };
/// More than twice the words there are, and a power of two.
const PLACES: usize = 2048;
const fn place(w: &[u8], from: usize, len: usize) -> usize {
    let (mut h, mut i) = (0u32, 0);
    while i < len {
        h = (h ^ w[from + i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    (h ^ h >> 15) as usize % PLACES
}
const fn same(a: &[u8], from: usize, b: &[u8], begin: usize, len: usize) -> bool {
    let mut i = 0;
    while i < len {
        if a[from + i] != b[begin + i] {
            return false;
        }
        i += 1;
    }
    true
}
/// Where the word of `len` letters of `w` that begins at `from` is, or the empty place where it would go.
const fn find(t: &[Entry; PLACES], w: &[u8], from: usize, len: usize) -> usize {
    let mut k = place(w, from, len);
    while t[k].len != 0 && (t[k].len as usize != len || !same(WORDS[t[k].first as usize].1.as_bytes(), t[k].at as usize, w, from, len)) {
        k = (k + 1) % PLACES;
    }
    k
}
/// Made when it is compiled: making it when it is needed took longer than looking for the words of a short document.
static INDEX: [Entry; PLACES] = {
    let (mut t, mut i) = ([EMPTY; PLACES], 0);
    while i < WORDS.len() {
        let w = WORDS[i].1.as_bytes();
        let mut from = 0;
        while from < w.len() {
            let mut end = from;
            while end < w.len() && w[end] != b' ' {
                end += 1;
            }
            let k = find(&t, w, from, end - from);
            if t[k].len == 0 {
                t[k] = Entry { of: 0, first: i as u8, at: from as u16, len: (end - from) as u8 };
            }
            t[k].of |= 1 << i;
            from = end + 1;
        }
        i += 1;
    }
    t
};
/// The longest word looked for, in bytes; and that word in lower case, at most.
const LONGEST: usize = 12;

/// The language that most of a text is in, as `fr-FR`. Nothing if there is little text, if it may
/// be another one that is like it, or if it is none of those known here.
pub fn guess<'a>(texts: impl Iterator<Item = &'a str>) -> Option<&'static str> {
    let (mut found, mut words, mut different) = ([0usize; WORDS.len()], 0, [0usize; WORDS.len()]);
    let mut seen = [0u64; PLACES / 64];
    let mut lower = [0u8; LONGEST * 12];
    'all: for s in texts {
        let (b, mut i) = (s.as_bytes(), 0);
        while i < b.len() {
            // A word, in lower case while it is no longer than those of the list: of twelve bytes, each
            // letter gives three at most, of four bytes each.
            let (mut n, begin) = (0, i);
            while let Some(&x) = b.get(i) {
                let known = i - begin < LONGEST;
                if x.is_ascii_alphabetic() {
                    if known {
                        lower[n] = x | 0x20;
                        n += 1;
                    }
                    i += 1;
                } else if let Some(c) = (x >= 0x80).then(|| s[i..].chars().next()).flatten().filter(|c| c.is_alphabetic()) {
                    if known {
                        c.to_lowercase().for_each(|c| n += c.encode_utf8(&mut lower[n..]).len());
                    }
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            let len = i - begin;
            if len == 0 {
                i += 1;
                while !s.is_char_boundary(i) {
                    i += 1;
                }
                continue;
            }
            words += 1;
            // Those of the list are short.
            if len <= LONGEST {
                let k = find(&INDEX, &lower, 0, n);
                let mut of = INDEX[k].of;
                let new = usize::from(of != 0 && seen[k / 64] >> (k % 64) & 1 == 0);
                seen[k / 64] |= 1 << (k % 64);
                while of != 0 {
                    let i = of.trailing_zeros() as usize;
                    found[i] += 1;
                    different[i] += new;
                    of &= of - 1;
                }
            }
            if words == MOST {
                break 'all;
            }
        }
    }
    let best = (0..WORDS.len()).max_by_key(|i| found[*i])?;
    let second = (0..WORDS.len()).filter(|i| *i != best).map(|i| found[i]).max()?;
    let sure = found[best] >= 8 && different[best] >= 5 && found[best] * 8 >= words && found[best] >= second + 3 && found[best] * 5 >= second * 6;
    sure.then_some(WORDS[best].0)
}

/// The tag to check a text with, when it is not in the usual language: `usual` is that one, and
/// `installed` the dictionaries that there are, as `fr_CA`.
pub fn other_than(guessed: &str, usual: &str, installed: &[String]) -> Option<String> {
    let of = |s: &str| s.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    if of(guessed) == of(usual) {
        return None;
    }
    let own = guessed.replace('-', "_");
    let there = || installed.iter().find(|x| of(x) == of(guessed));
    let tag = if installed.contains(&own) { guessed.to_string() } else { there().map_or_else(|| guessed.to_string(), |x| x.replace('_', "-")) };
    Some(tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(s: &str) -> Option<&'static str> {
        guess(std::iter::once(s))
    }

    #[test]
    fn each_language() {
        for (tag, s) in [
            ("en-US", "The committee met on Tuesday to discuss the plans for the new school, and the members agreed that it would be better to wait."),
            ("es-ES", "El comité se reunió el martes para hablar de los planes de la nueva escuela, y los miembros acordaron que era mejor esperar hasta el final del mes."),
            ("fr-FR", "Le comité s'est réuni mardi pour discuter des projets de la nouvelle école, et les membres ont décidé qu'il était préférable d'attendre la fin du mois."),
            ("de-DE", "Der Ausschuss hat sich am Dienstag getroffen, um über die Pläne für die neue Schule zu sprechen, und es ist besser, bis zum Ende des Monats zu warten."),
            ("it-IT", "Il comitato si è riunito martedì per parlare dei progetti della nuova scuola, e i membri hanno deciso che era meglio aspettare la fine del mese."),
            ("pt-PT", "A comissão reuniu-se na terça-feira para falar dos planos da nova escola, e os membros acordaram que não era bom decidir sem uma reunião com os pais."),
            ("ca-ES", "El comitè es va reunir dimarts per parlar dels plans de la nova escola, i els membres van acordar que era millor esperar fins al final del mes amb més dades."),
            ("gl-ES", "O comité reuniuse o martes para falar dos plans da nova escola, e os membros acordaron que non era bo decidir sen unha reunión cos pais e con máis datos."),
            ("eu-ES", "Batzordea asteartean bildu zen eskola berriaren planez hitz egiteko, eta kideek erabaki zuten hobe dela itxarotea, baina ez dute data bat jarri eta hori ere egin behar da."),
            ("nl-NL", "Het comité kwam dinsdag bijeen om over de plannen voor de nieuwe school te praten, en de leden vonden dat het beter is om te wachten tot het einde van de maand."),
            ("pl-PL", "Komitet spotkał się we wtorek, aby porozmawiać o planach nowej szkoły, i członkowie uznali, że nie jest to dobry moment i że lepiej poczekać do końca miesiąca na decyzję."),
        ] {
            assert_eq!(of(s), Some(tag), "{s}");
            // As it comes in a table: each phrase in its cell.
            assert_eq!(guess(s.split(',')), Some(tag));
        }
    }
    /// Each word is where it is looked for, with all the languages that have it.
    #[test]
    fn the_table_has_every_word() {
        let mut all = std::collections::BTreeMap::<&str, u16>::new();
        WORDS.iter().enumerate().for_each(|(i, x)| x.1.split(' ').for_each(|w| *all.entry(w).or_default() |= 1 << i));
        for (w, of) in &all {
            assert_eq!(INDEX[find(&INDEX, w.as_bytes(), 0, w.len())].of, *of, "{w}");
        }
        assert_eq!(INDEX.iter().filter(|x| x.of != 0).count(), all.len());
        assert!(all.len() * 2 < PLACES && all.keys().all(|w| w.len() <= LONGEST));
    }
    #[test]
    fn only_when_it_is_sure() {
        for s in ["", "Madrid, Bilbao, Total 2026", "the the the the the the the the the the", "de la de la de la de la de la de la", "Styret møttes tirsdag for å diskutere planene om den nye skolen og medlemmene var enige", "x = foo(bar); if (a) { return b }"] {
            assert_eq!(of(s), None, "{s}");
        }
        // Half and half.
        assert_eq!(of("The committee met on Tuesday to discuss the plans for the new school with them. El comité se reunió el martes para hablar de los planes de la escuela."), None);
        // Whatever comes does not break it, and it does not read all of it.
        assert_eq!(guess(std::iter::repeat("\u{0}é\u{301}ß𝕏 İ")), None);
    }
    #[test]
    fn the_dictionary_for_it() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(other_than("en-US", "en-GB", &v(&["en_US"])), None);
        assert_eq!(other_than("en-US", "es-ES", &v(&["en_AU", "en_US"])).as_deref(), Some("en-US"));
        assert_eq!(other_than("en-US", "es_ES", &v(&["en_GB", "es_ES"])).as_deref(), Some("en-GB"));
        assert_eq!(other_than("fr-FR", "es-ES", &[]).as_deref(), Some("fr-FR"));
    }
}
