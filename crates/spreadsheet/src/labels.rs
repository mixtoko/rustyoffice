//! Words the engine writes into the document (pivot and subtotal labels, new sheet
//! names), in the locale's language: they stay in the file, as in Excel and LibreOffice.
use ooxml::regional::Language;

/// Spanish label and its English, French, German, Italian, Portuguese, Brazilian and Catalan.
const LABELS: [(&str, [&str; 7]); 22] = [
    ("Total general", ["Grand Total", "Total général", "Gesamtergebnis", "Totale complessivo", "Total geral", "Total geral", "Total general"]),
    ("Valores", ["Values", "Valeurs", "Werte", "Valori", "Valores", "Valores", "Valors"]),
    ("(vacío)", ["(blank)", "(vide)", "(Leer)", "(vuoto)", "(vazio)", "(vazio)", "(buit)"]),
    ("(Todo)", ["(All)", "(Tous)", "(Alle)", "(Tutto)", "(Tudo)", "(Tudo)", "(Tot)"]),
    ("(Varios elementos)", ["(Multiple Items)", "(Plusieurs éléments)", "(Mehrere Elemente)", "(Più elementi)", "(Vários itens)", "(Vários itens)", "(Diversos elements)"]),
    ("Hoja", ["Sheet", "Feuille", "Tabelle", "Foglio", "Folha", "Planilha", "Full"]),
    ("Hoja1", ["Sheet1", "Feuille1", "Tabelle1", "Foglio1", "Folha1", "Planilha1", "Full1"]),
    ("TablaDinámica", ["PivotTable", "TableDynamique", "PivotTabelle", "TabellaPivot", "TabelaDinâmica", "TabelaDinâmica", "TaulaDinàmica"]),
    ("Datos", ["Data", "Données", "Daten", "Dati", "Dados", "Dados", "Dades"]),
    ("Suma", ["Sum", "Somme", "Summe", "Somma", "Soma", "Soma", "Suma"]),
    ("Cuenta", ["Count", "Nombre", "Anzahl", "Conteggio", "Contagem", "Contagem", "Recompte"]),
    ("Promedio", ["Average", "Moyenne", "Mittelwert", "Media", "Média", "Média", "Mitjana"]),
    ("Máx.", ["Max", "Max", "Max", "Max", "Máx.", "Máx.", "Màx."]),
    ("Mín.", ["Min", "Min", "Min", "Min", "Mín.", "Mín.", "Mín."]),
    ("Producto", ["Product", "Produit", "Produkt", "Prodotto", "Produto", "Produto", "Producte"]),
    ("Contar números", ["Count Numbers", "Nombre de nombres", "Anzahl Zahlen", "Conta numeri", "Contar números", "Contar números", "Compta nombres"]),
    ("DesvEst", ["StdDev", "Ecartype", "StdAbw", "Dev.st", "DesvPad", "DesvPad", "DesvEst"]),
    ("DesvEstP", ["StdDevp", "Ecartypep", "StdAbwN", "Dev.st.pop", "DesvPadP", "DesvPadP", "DesvEstP"]),
    ("Var", ["Var", "Var", "Varianz", "Var", "Var", "Var", "Var"]),
    ("VarP", ["Varp", "Varp", "VarianzN", "Var.pop", "VarP", "VarP", "VarP"]),
    ("Tabla", ["Table", "Tableau", "Tabelle", "Tabella", "Tabela", "Tabela", "Taula"]),
    ("Columna", ["Column", "Colonne", "Spalte", "Colonna", "Coluna", "Coluna", "Columna"]),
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
        _ => format!("{f} de {field}"),
    }
}
