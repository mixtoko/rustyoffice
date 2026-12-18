//! Paper sizes and margins on offer, the same for Word and Excel.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pagina {
    Girada(bool),
    /// Index into `PAPELES`.
    Papel(u8),
    /// Index into `MARGENES`.
    Margenes(u8),
    /// Excel only: pages wide and tall to fit into; zero means no limit.
    Ajustar(Option<(u32, u32)>),
    /// Excel only: gridlines are printed.
    Cuadricula(bool),
}

/// Name, width and height in twentieths of a point, Windows paper number.
pub const PAPELES: [(&str, u32, u32, u32); 5] =
    [("A4", 11906, 16838, 9), ("A3", 16838, 23811, 8), ("A5", 8391, 11906, 11), ("Carta", 12240, 15840, 1), ("Oficio", 12240, 20160, 5)];

/// Name and, in twentieths of a point, top and bottom, then left and right.
pub const MARGENES: [(&str, u32, u32); 3] = [("Márgenes normales (2,5 cm)", 1417, 1417), ("Márgenes estrechos (1,27 cm)", 720, 720), ("Márgenes anchos (5 cm a los lados)", 1417, 2880)];

/// Paper that matches some measurements in points, in either orientation.
pub fn papel(ancho: f32, alto: f32) -> Option<u8> {
    let (a, b) = (ancho.min(alto) * 20., ancho.max(alto) * 20.);
    PAPELES.iter().position(|p| (p.1 as f32 - a).abs() < 30. && (p.2 as f32 - b).abs() < 30.).map(|i| i as u8)
}
/// Preset that matches some margins in points: top, right, bottom, left.
pub fn margenes(m: [f32; 4]) -> Option<u8> {
    let es = |a: f32, b: u32| (a * 20. - b as f32).abs() < 30.;
    MARGENES.iter().position(|p| es(m[0], p.1) && es(m[2], p.1) && es(m[1], p.2) && es(m[3], p.2)).map(|i| i as u8)
}
