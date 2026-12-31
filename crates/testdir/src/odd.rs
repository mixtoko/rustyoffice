//! Texts that somebody may write or bring from elsewhere and that files, or the ones who read them, have trouble with:
//! characters that XML does not have, line ends, escapes, scripts, things that look like something else and long ones.

pub fn texts() -> Vec<String> {
    let mut v: Vec<String> = [
        "\u{1}x", "a\rb", "a\r\nb", "\r", "a\u{b}b", "\u{c}", "\u{0}", "a\tb", "\t", "\n", "a\n", "\n\na", " ", "  a  b  ", "\u{a0}", "\u{fffe}", "x\u{ffff}", "\u{fffd}", "\u{feff}a", "\u{7f}", "\u{85}", "\u{2028}a\u{2029}", "\u{200b}", "\u{202e}abc",
        "_x0041_", "_x000D_", "_x005F_x0041_", "_x", "_x00", "a&b<c>\"d'", "]]>", "a]b", "[a", "a'#b", "<!--", "&#13;", "&amp;", "😀", "👨‍👩‍👧‍👦", "e\u{301}", "שלום a", "日本語", "ﬁ", "'", "''a", "=", "=)", "=1+", "+", "-", "@", "#N/A", "#REF!", "TRUE", "VERDADERO", "-0", "1E308", "1E309", "-1E400",
        "1E-320", "5E-324", "99999999999999999999", "0,1", "31/12/9999", "1/1/1900", "29/2/1900", "25:00", "1/2", "100%", "5 €", "[Rojo]", "{1;2}", "A1", "R1C1", "Hoja1!A1", "a;b", "a|b", "a/b\\c", "*?~", "&P", "&&", "&\"x", "https://e.org/?a=1&b=<2>", "%00%zz", "..", "C:\\x",
    ].map(String::from).to_vec();
    v.push("x".repeat(255));
    v.push("ß".repeat(32_767));
    v.push("😀".repeat(20_000));
    v.push("a\n".repeat(16_383));
    v
}
