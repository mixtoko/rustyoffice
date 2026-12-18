//! Words the engine writes into the document (pivot and subtotal labels, new sheet
//! names), in the locale's language: they stay in the file, as in Excel and LibreOffice.

/// The text in English when the locale is English; the Spanish one otherwise.
pub fn label(es: &'static str) -> &'static str {
    if !ooxml::regional::current().english {
        return es;
    }
    match es {
        "Total general" => "Grand Total",
        "Valores" => "Values",
        "(vacío)" => "(blank)",
        "(Todo)" => "(All)",
        "(Varios elementos)" => "(Multiple Items)",
        "Hoja" => "Sheet",
        "Hoja1" => "Sheet1",
        "TablaDinámica" => "PivotTable",
        "Datos" => "Data",
        "Suma" => "Sum",
        "Cuenta" => "Count",
        "Promedio" => "Average",
        "Máx." => "Max",
        "Mín." => "Min",
        "Producto" => "Product",
        "Contar números" => "Count Numbers",
        "DesvEst" => "StdDev",
        "DesvEstP" => "StdDevp",
        "Var" => "Var",
        "VarP" => "Varp",
        x => x,
    }
}
/// `Sum label_for Ventas` or `Sum of Ventas`.
pub fn label_for(function: &'static str, field: &str) -> String {
    let f = label(function).trim_end_matches('.');
    if ooxml::regional::current().english { format!("{f} of {field}") } else { format!("{f} de {field}") }
}
