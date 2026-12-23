//! Numbers of lists in words (`ordinalText`, `cardinalText`): "First", "Primero", "Uno".

/// From one to twenty in each language: ordinals, then cardinals.
const WORDS: &[(&str, &str, &str)] = &[
    ("es", "primero segundo tercero cuarto quinto sexto séptimo octavo noveno décimo undécimo duodécimo decimotercero decimocuarto decimoquinto decimosexto decimoséptimo decimoctavo decimonoveno vigésimo", "uno dos tres cuatro cinco seis siete ocho nueve diez once doce trece catorce quince dieciséis diecisiete dieciocho diecinueve veinte"),
    ("en", "first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth sixteenth seventeenth eighteenth nineteenth twentieth", "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty"),
    ("ca", "primer segon tercer quart cinquè sisè setè vuitè novè desè onzè dotzè tretzè catorzè quinzè setzè dissetè divuitè dinovè vintè", "u dos tres quatre cinc sis set vuit nou deu onze dotze tretze catorze quinze setze disset divuit dinou vint"),
    ("fr", "premier deuxième troisième quatrième cinquième sixième septième huitième neuvième dixième onzième douzième treizième quatorzième quinzième seizième dix-septième dix-huitième dix-neuvième vingtième", "un deux trois quatre cinq six sept huit neuf dix onze douze treize quatorze quinze seize dix-sept dix-huit dix-neuf vingt"),
    ("de", "erste zweite dritte vierte fünfte sechste siebte achte neunte zehnte elfte zwölfte dreizehnte vierzehnte fünfzehnte sechzehnte siebzehnte achtzehnte neunzehnte zwanzigste", "eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn siebzehn achtzehn neunzehn zwanzig"),
    ("it", "primo secondo terzo quarto quinto sesto settimo ottavo nono decimo undicesimo dodicesimo tredicesimo quattordicesimo quindicesimo sedicesimo diciassettesimo diciottesimo diciannovesimo ventesimo", "uno due tre quattro cinque sei sette otto nove dieci undici dodici tredici quattordici quindici sedici diciassette diciotto diciannove venti"),
    ("pt", "primeiro segundo terceiro quarto quinto sexto sétimo oitavo nono décimo décimo_primeiro décimo_segundo décimo_terceiro décimo_quarto décimo_quinto décimo_sexto décimo_sétimo décimo_oitavo décimo_nono vigésimo", "um dois três quatro cinco seis sete oito nove dez onze doze treze catorze quinze dezasseis dezassete dezoito dezanove vinte"),
];
/// The tens from twenty on, in the languages that go on to ninety-nine: ordinals, cardinals and
/// what goes between the tens and the units of each.
const TENS: &[(&str, &str, &str, [&str; 2])] = &[
    ("es", "vigésimo trigésimo cuadragésimo quincuagésimo sexagésimo septuagésimo octogésimo nonagésimo", "veinte treinta cuarenta cincuenta sesenta setenta ochenta noventa", [" ", " y "]),
    ("en", "twentieth thirtieth fortieth fiftieth sixtieth seventieth eightieth ninetieth", "twenty thirty forty fifty sixty seventy eighty ninety", ["-", "-"]),
];
const TWENTIES: &str = "veintiuno veintidós veintitrés veinticuatro veinticinco veintiséis veintisiete veintiocho veintinueve";

/// The number in words, with a capital, or nothing if they are not known: the caller has digits.
pub fn in_words(n: i64, ordinal: bool, language: &str) -> Option<String> {
    let n = usize::try_from(n).ok().filter(|n| (1..100).contains(n))?;
    let l = language.split(['-', '_']).next()?.to_ascii_lowercase();
    let word = |s: &'static str, i: usize| s.split(' ').nth(i);
    let one = |n: usize| WORDS.iter().find(|w| w.0 == l).and_then(|w| word(if ordinal { w.1 } else { w.2 }, n - 1));
    let s = if n <= 20 {
        one(n)?.replace('_', " ")
    } else if let (false, "es", 21..=29) = (ordinal, l.as_str(), n) {
        word(TWENTIES, n - 21)?.into()
    } else {
        let t = TENS.iter().find(|t| t.0 == l)?;
        let units = n % 10;
        // In English only the last word is an ordinal: "twenty-first".
        let tens = word(if ordinal && (units == 0 || l == "es") { t.1 } else { t.2 }, n / 10 - 2)?;
        if units == 0 { tens.into() } else { format!("{tens}{}{}", t.3[!ordinal as usize], one(units)?) }
    };
    let mut c = s.chars();
    Some(c.next()?.to_uppercase().chain(c).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_of_each_language() {
        let w = |n, o, l| in_words(n, o, l).unwrap_or_default();
        assert_eq!([w(1, true, "es-ES"), w(12, true, "es"), w(20, true, "es"), w(21, true, "es")], ["Primero", "Duodécimo", "Vigésimo", "Vigésimo primero"]);
        assert_eq!([w(16, false, "es-ES"), w(22, false, "es"), w(30, false, "es"), w(45, false, "es")], ["Dieciséis", "Veintidós", "Treinta", "Cuarenta y cinco"]);
        assert_eq!([w(1, true, "en-US"), w(21, true, "en"), w(40, true, "en"), w(99, false, "en")], ["First", "Twenty-first", "Fortieth", "Ninety-nine"]);
        assert_eq!([w(11, true, "pt-PT"), w(2, false, "de-DE")], ["Décimo primeiro", "Zwei"]);
        for (n, l) in [(0, "es"), (-3, "es"), (100, "es"), (i64::MAX, "en"), (21, "fr"), (1, "ja"), (1, "")] {
            assert_eq!(in_words(n, true, l), None);
        }
        for l in WORDS {
            assert_eq!((l.1.split(' ').count(), l.2.split(' ').count()), (20, 20), "{}", l.0);
        }
    }
}
