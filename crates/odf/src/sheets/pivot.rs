//! What both directions of the pivot tables (`table:data-pilot-table` and `pivotTableDefinition`)
//! share: tables of equal names and the mark that keeps what OOXML has no place for.

/// OOXML and ODF names of the functions.
pub(super) const FUNCTIONS: &[(&str, &str)] = &[
    ("sum", "sum"),
    ("count", "count"),
    ("average", "average"),
    ("max", "max"),
    ("min", "min"),
    ("product", "product"),
    ("countNums", "countnums"),
    ("stdDev", "stdev"),
    ("stdDevp", "stdevp"),
    ("var", "var"),
    ("varp", "varp"),
];
/// The same functions as subtotals of a field: attribute of `pivotField` and `t` of its item.
pub(super) const SUBTOTALS: &[(&str, &str, &str)] = &[
    ("sumSubtotal", "sum", "sum"),
    ("countASubtotal", "countA", "count"),
    ("avgSubtotal", "avg", "average"),
    ("maxSubtotal", "max", "max"),
    ("minSubtotal", "min", "min"),
    ("productSubtotal", "product", "product"),
    ("countSubtotal", "count", "countnums"),
    ("stdDevSubtotal", "stdDev", "stdev"),
    ("stdDevPSubtotal", "stdDevP", "stdevp"),
    ("varSubtotal", "var", "var"),
    ("varPSubtotal", "varP", "varp"),
];
/// `showDataAs` and `table:type` of the reference of a value.
pub(super) const REFERENCES: &[(&str, &str)] = &[
    ("difference", "member-difference"),
    ("percent", "member-percentage"),
    ("percentDiff", "member-percentage-difference"),
    ("runTotal", "running-total"),
    ("percentOfRow", "row-percentage"),
    ("percentOfCol", "column-percentage"),
    ("percentOfTotal", "total-percentage"),
    ("index", "index"),
];
/// Those that compare with an item of a field.
pub(super) const BASED: &[&str] = &["difference", "percent", "percentDiff", "runTotal"];
/// `baseItem` of the previous and the next item.
pub(super) const PREVIOUS: u32 = 1_048_828;
pub(super) const NEXT: u32 = 1_048_829;
/// Extension of `pivotTableDefinition` with what only OpenDocument says (Excel skips it).
pub(super) const EXT: &str = "{5B0C6E0D-6E0B-4B63-9B0E-3C1F8D8E5A11}";
pub(super) const EXT_NS: &str = "urn:rustyoffice:pivot";
/// Extension of `pivotField` of Excel 2010, with the repeated labels.
pub(super) const X14_EXT: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
/// The one of the table, with the row over several values.
pub(super) const TABLE_EXT: &str = "{962EF5D1-5CA2-4c93-8EF4-DBF5C05439D2}";
pub(super) const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";

/// Excel's own limit of items per field is a million; a file does not need to make us write them.
pub(super) const MAX_ITEMS: usize = 100_000;
pub(super) const MAX_TABLES: usize = 500;
pub(super) const MAX_FIELDS: usize = 4096;

pub(super) fn number(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
