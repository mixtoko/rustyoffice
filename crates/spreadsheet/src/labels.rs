//! Words the engine writes into the document (pivot and subtotal labels, new sheet
//! names), in the locale's language: they stay in the file, as in Excel and LibreOffice.
use ooxml::regional::Language;

/// Spanish label and its English, French, German, Italian, Portuguese, Brazilian, Catalan,
/// Galician, Basque, Dutch and Polish.
const LABELS: [(&str, [&str; 11]); 31] = [
    ("Total general", ["Grand Total", "Total général", "Gesamtergebnis", "Totale complessivo", "Total geral", "Total geral", "Total general", "Total xeral", "Guztira orokorra", "Eindtotaal", "Suma końcowa"]),
    ("Valores", ["Values", "Valeurs", "Werte", "Valori", "Valores", "Valores", "Valors", "Valores", "Balioak", "Waarden", "Wartości"]),
    // Of a timeline: the letter of the quarters, and everything chosen.
    ("T", ["Q", "T", "Q", "T", "T", "T", "T", "T", "H", "K", "K"]),
    ("Todos los periodos", ["All Periods", "Toutes les périodes", "Alle Zeiträume", "Tutti i periodi", "Todos os períodos", "Todos os períodos", "Tots els períodes", "Todos os períodos", "Aldi guztiak", "Alle perioden", "Wszystkie okresy"]),
    // Fields of dates in groups.
    ("Años", ["Years", "Années", "Jahre", "Anni", "Anos", "Anos", "Anys", "Anos", "Urteak", "Jaren", "Lata"]),
    ("Trimestres", ["Quarters", "Trimestres", "Quartale", "Trimestri", "Trimestres", "Trimestres", "Trimestres", "Trimestres", "Hiruhilekoak", "Kwartalen", "Kwartały"]),
    ("Meses", ["Months", "Mois", "Monate", "Mesi", "Meses", "Meses", "Mesos", "Meses", "Hilabeteak", "Maanden", "Miesiące"]),
    ("Días", ["Days", "Jours", "Tage", "Giorni", "Dias", "Dias", "Dies", "Días", "Egunak", "Dagen", "Dni"]),
    ("Horas", ["Hours", "Heures", "Stunden", "Ore", "Horas", "Horas", "Hores", "Horas", "Orduak", "Uren", "Godziny"]),
    ("Minutos", ["Minutes", "Minutes", "Minuten", "Minuti", "Minutos", "Minutos", "Minuts", "Minutos", "Minutuak", "Minuten", "Minuty"]),
    ("Segundos", ["Seconds", "Secondes", "Sekunden", "Secondi", "Segundos", "Segundos", "Segons", "Segundos", "Segundoak", "Seconden", "Sekundy"]),
    ("(vacío)", ["(blank)", "(vide)", "(Leer)", "(vuoto)", "(vazio)", "(vazio)", "(buit)", "(baleiro)", "(hutsik)", "(leeg)", "(puste)"]),
    ("(Todo)", ["(All)", "(Tous)", "(Alle)", "(Tutto)", "(Tudo)", "(Tudo)", "(Tot)", "(Todo)", "(Dena)", "(Alles)", "(Wszystko)"]),
    ("(Varios elementos)", ["(Multiple Items)", "(Plusieurs éléments)", "(Mehrere Elemente)", "(Più elementi)", "(Vários itens)", "(Vários itens)", "(Diversos elements)", "(Varios elementos)", "(Hainbat elementu)", "(Meerdere items)", "(Wiele elementów)"]),
    ("Hoja", ["Sheet", "Feuille", "Tabelle", "Foglio", "Folha", "Planilha", "Full", "Folla", "Orria", "Blad", "Arkusz"]),
    ("Hoja1", ["Sheet1", "Feuille1", "Tabelle1", "Foglio1", "Folha1", "Planilha1", "Full1", "Folla1", "Orria1", "Blad1", "Arkusz1"]),
    ("TablaDinámica", ["PivotTable", "TableDynamique", "PivotTabelle", "TabellaPivot", "TabelaDinâmica", "TabelaDinâmica", "TaulaDinàmica", "TáboaDinámica", "TaulaDinamikoa", "Draaitabel", "TabelaPrzestawna"]),
    ("Datos", ["Data", "Données", "Daten", "Dati", "Dados", "Dados", "Dades", "Datos", "Datuak", "Gegevens", "Dane"]),
    ("Suma", ["Sum", "Somme", "Summe", "Somma", "Soma", "Soma", "Suma", "Suma", "Batura", "Som", "Suma"]),
    ("Cuenta", ["Count", "Nombre", "Anzahl", "Conteggio", "Contagem", "Contagem", "Recompte", "Conta", "Kopurua", "Aantal", "Liczba"]),
    ("Promedio", ["Average", "Moyenne", "Mittelwert", "Media", "Média", "Média", "Mitjana", "Media", "Batezbestekoa", "Gemiddelde", "Średnia"]),
    ("Máx.", ["Max", "Max", "Max", "Max", "Máx.", "Máx.", "Màx.", "Máx.", "Max.", "Max.", "Maks."]),
    ("Mín.", ["Min", "Min", "Min", "Min", "Mín.", "Mín.", "Mín.", "Mín.", "Min.", "Min.", "Min."]),
    ("Producto", ["Product", "Produit", "Produkt", "Prodotto", "Produto", "Produto", "Producte", "Produto", "Biderkadura", "Product", "Iloczyn"]),
    ("Contar números", ["Count Numbers", "Nombre de nombres", "Anzahl Zahlen", "Conta numeri", "Contar números", "Contar números", "Compta nombres", "Contar números", "Zenbakien kopurua", "Aantal getallen", "Liczba liczb"]),
    ("DesvEst", ["StdDev", "Ecartype", "StdAbw", "Dev.st", "DesvPad", "DesvPad", "DesvEst", "DesvEst", "DesbEst", "StDev", "OdchStd"]),
    ("DesvEstP", ["StdDevp", "Ecartypep", "StdAbwN", "Dev.st.pop", "DesvPadP", "DesvPadP", "DesvEstP", "DesvEstP", "DesbEstP", "StDevP", "OdchStdP"]),
    ("Var", ["Var", "Var", "Varianz", "Var", "Var", "Var", "Var", "Var", "Bar", "Var", "War"]),
    ("VarP", ["Varp", "Varp", "VarianzN", "Var.pop", "VarP", "VarP", "VarP", "VarP", "BarP", "VarP", "WarP"]),
    ("Tabla", ["Table", "Tableau", "Tabelle", "Tabella", "Tabela", "Tabela", "Taula", "Táboa", "Taula", "Tabel", "Tabela"]),
    ("Columna", ["Column", "Colonne", "Spalte", "Colonna", "Coluna", "Coluna", "Columna", "Columna", "Zutabea", "Kolom", "Kolumna"]),
];

/// The text in the locale's language; the Spanish one in Spanish (and for unknown labels).
pub fn label(es: &'static str) -> &'static str {
    let k = match ooxml::regional::current().language {
        Language::Es => return es,
        Language::En => 0,
        Language::Fr => 1,
        Language::De => 2,
        Language::It => 3,
        Language::Pt => 4,
        Language::PtBr => 5,
        Language::Ca => 6,
        Language::Gl => 7,
        Language::Eu => 8,
        Language::Nl => 9,
        Language::Pl => 10,
    };
    LABELS.iter().chain(&crate::report_labels::LABELS).find(|l| l.0 == es).map_or(es, |l| l.1[k])
}
/// `Suma de Ventas`, `Sum of Ventas`, `Somme de Ventas`...
pub fn label_for(function: &'static str, field: &str) -> String {
    let f = label(function);
    let f = if f.ends_with("x.") || f.ends_with("n.") { f.trim_end_matches('.') } else { f };
    match ooxml::regional::current().language {
        Language::En => format!("{f} of {field}"),
        Language::De => format!("{f} von {field}"),
        Language::It => format!("{f} di {field}"),
        Language::Nl => format!("{f} van {field}"),
        Language::Pl => format!("{f} z {field}"),
        // The case endings of the field would depend on its name.
        Language::Eu => format!("{f} - {field}"),
        _ => format!("{f} de {field}"),
    }
}
/// Title of the total of a group: `Total Norte`, `Norte Total`, `Promedio Norte`...
pub fn subtotal(function: u8, group: &str) -> String {
    let l = ooxml::regional::current().language;
    let name = crate::subtotals::FUNCTIONS.iter().find(|x| x.0 == function && function != 9).map(|x| label(x.1));
    let word = name.unwrap_or(match l {
        Language::De => "Ergebnis",
        Language::It => "Totale",
        Language::Nl => "Totaal",
        Language::Pl => "Suma",
        Language::Eu => "guztira",
        _ => "Total",
    });
    match l {
        Language::En | Language::De | Language::Pl | Language::Eu => format!("{group} {word}"),
        _ => format!("{word} {group}"),
    }
}
/// Title of the last row of all.
pub fn grand_total(function: u8) -> String {
    let t = label("Total general");
    match crate::subtotals::FUNCTIONS.iter().find(|x| x.0 == function && function != 9) {
        Some(f) => format!("{t} ({})", label(f.1)),
        None => t.into(),
    }
}
