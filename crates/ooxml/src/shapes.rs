//! What several crates need to know of the preset shapes.

/// Parts of the width and height that the text leaves free: left, top, right and bottom.
pub fn text_area(shape: &str) -> [f32; 4] {
    match shape {
        "ellipse" | "flowChartConnector" | "smileyFace" | "wedgeEllipseCallout" | "donut" | "cloud" | "cloudCallout" => [0.146; 4],
        "triangle" => [0.25, 0.5, 0.25, 0.],
        "rtTriangle" => [0.083, 0.583, 0.417, 0.083],
        "diamond" | "flowChartDecision" => [0.25; 4],
        "hexagon" | "octagon" => [0.1; 4],
        "star5" | "star4" | "star6" => [0.28, 0.35, 0.28, 0.25],
        "roundRect" => [0.029; 4],
        "flowChartTerminator" => [0.047, 0.146, 0.047, 0.146],
        "flowChartInputOutput" | "flowChartPreparation" => [0.2, 0., 0.2, 0.],
        "flowChartPredefinedProcess" => [0.125, 0., 0.125, 0.],
        "flowChartDocument" => [0., 0., 0., 0.198],
        "flowChartManualInput" => [0., 0.2, 0., 0.],
        "flowChartMerge" => [0.25, 0., 0.25, 0.5],
        "flowChartExtract" => [0.25, 0.5, 0.25, 0.],
        "foldedCorner" => [0., 0., 0., 0.167],
        "heart" => [0.167, 0.25, 0.167, 0.333],
        _ => [0.; 4],
    }
}
