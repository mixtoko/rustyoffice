//! What several crates need to know of the preset shapes.

/// Parts of the width and height that the text leaves free: left, top, right and bottom.
pub fn text_area(shape: &str) -> [f32; 4] {
    match shape {
        "ellipse" | "flowChartConnector" | "wedgeEllipseCallout" | "donut" | "cloud" | "cloudCallout" => [0.146; 4],
        "triangle" => [0.25, 0.5, 0.25, 0.],
        "rtTriangle" => [0.083, 0.583, 0.417, 0.083],
        "diamond" | "flowChartDecision" => [0.25; 4],
        "hexagon" | "octagon" => [0.1; 4],
        "star5" | "star4" | "star6" => [0.28, 0.35, 0.28, 0.25],
        "roundRect" => [0.029; 4],
        _ => [0.; 4],
    }
}
