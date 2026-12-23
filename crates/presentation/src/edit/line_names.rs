//! What a line can have: the name each choice has in the interface, and what the file says.
/// Arrowheads that can be put on a line end.
pub const ARROWHEADS: [(&str, &str); 6] = [("Sin punta", "none"), ("Triángulo", "triangle"), ("Flecha", "arrow"), ("Flecha fina", "stealth"), ("Círculo", "oval"), ("Rombo", "diamond")];
/// Line dashes: name and `prstDash`.
pub const DASHES: [(&str, &str); 5] = [("Continua", "solid"), ("Puntos", "sysDot"), ("Rayas", "dash"), ("Raya y punto", "dashDot"), ("Rayas largas", "lgDash")];

/// Ends and corners of a line, and sizes of its heads: name and what the file says.
pub const LINE_CAPS: [(&str, &str); 3] = [("Planos", "flat"), ("Redondos", "rnd"), ("Cuadrados", "sq")];
pub const LINE_JOINS: [(&str, &str); 3] = [("En punta", "miter"), ("Redondeadas", "round"), ("Biseladas", "bevel")];
pub const HEAD_SIZES: [(&str, &str); 3] = [("Pequeña", "sm"), ("Mediana", "med"), ("Grande", "lg")];
