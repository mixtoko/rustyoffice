//! The effects the editor offers, with PowerPoint's preset numbers and the behaviours it writes
//! for them. An exit is its entrance played backwards.
use crate::animation::{Call, Effect};
use crate::transition::Direction;

/// An option of a preset: its `presetSubtype` (or an amount) and its name.
pub type Choice = (u16, &'static str);

const SIDES: &[Choice] = &[(4, "Desde abajo"), (8, "Desde la izquierda"), (2, "Desde la derecha"), (1, "Desde arriba")];
const SIDES8: &[Choice] = &[
    (4, "Desde abajo"),
    (8, "Desde la izquierda"),
    (2, "Desde la derecha"),
    (1, "Desde arriba"),
    (12, "Desde abajo a la izquierda"),
    (6, "Desde abajo a la derecha"),
    (9, "Desde arriba a la izquierda"),
    (3, "Desde arriba a la derecha"),
];
const IN_OUT: &[Choice] = &[(16, "Hacia dentro"), (32, "Hacia fuera")];
const LINES: &[Choice] = &[(10, "Horizontal"), (5, "Vertical")];
const SPLITS: &[Choice] = &[(26, "Horizontal hacia dentro"), (42, "Horizontal hacia fuera"), (21, "Vertical hacia dentro"), (37, "Vertical hacia fuera")];
const DIAGONALS: &[Choice] = &[(12, "Hacia abajo a la izquierda"), (6, "Hacia abajo a la derecha"), (9, "Hacia arriba a la izquierda"), (3, "Hacia arriba a la derecha")];
const SPOKES: &[Choice] = &[(1, "1 radio"), (2, "2 radios"), (3, "3 radios"), (4, "4 radios"), (8, "8 radios")];
const ZOOMS: &[Choice] = &[(16, "Hacia dentro"), (272, "Un poco hacia dentro"), (528, "Desde el centro de la pantalla"), (32, "Hacia fuera"), (288, "Un poco hacia fuera")];
const STRETCH: &[Choice] = &[(10, "Horizontal"), (4, "Desde abajo"), (8, "Desde la izquierda"), (2, "Desde la derecha"), (1, "Desde arriba")];
const SIZES: &[Choice] = &[(25, "25 %"), (50, "50 %"), (75, "75 %"), (110, "110 %"), (125, "125 %"), (150, "150 %"), (200, "200 %"), (400, "400 %")];
const TURNS: &[Choice] = &[(90, "Un cuarto de vuelta"), (180, "Media vuelta"), (360, "Una vuelta"), (720, "Dos vueltas")];
const SEE_THROUGH: &[Choice] = &[(25, "25 %"), (50, "50 %"), (75, "75 %"), (90, "90 %")];

/// Entrances and exits: preset number, name, name of the exit when it is another, options.
pub const IN_OUTS: &[(u16, &str, &str, &[Choice])] = &[
    (1, "Aparecer", "Desaparecer", &[]),
    (10, "Desvanecer", "", &[]),
    (2, "Volar", "", SIDES8),
    (22, "Barrido", "", SIDES),
    (53, "Zoom", "", &[]),
    (42, "Ascender", "", &[]),
    (47, "Descender", "", &[]),
    (12, "Asomar", "", SIDES),
    (16, "División", "", SPLITS),
    (21, "Rueda", "", SPOKES),
    (20, "Cuña", "", &[]),
    (4, "Cuadro", "", IN_OUT),
    (6, "Círculo", "", IN_OUT),
    (8, "Rombo", "", IN_OUT),
    (13, "Cruz", "", IN_OUT),
    (3, "Persianas", "", LINES),
    (5, "Damero", "", LINES),
    (14, "Barras aleatorias", "", LINES),
    (18, "Escalera diagonal", "", DIAGONALS),
    (9, "Disolver", "", &[]),
    (23, "Zoom básico", "", ZOOMS),
    (31, "Crecer y girar", "", &[]),
    (49, "Remolino", "", &[]),
    (45, "Girar sobre su eje", "", &[]),
    (17, "Estirar", "", STRETCH),
    (55, "Expandir", "Contraer", &[]),
    (50, "Comprimir", "", &[]),
    (37, "Subir", "Hundir", &[]),
    (30, "Flotar", "", &[]),
    (26, "Rebotar", "", &[]),
    (15, "Espiral", "", &[]),
    (7, "Volar despacio", "", SIDES),
    (28, "Créditos", "", &[]),
    (19, "Giro básico", "", LINES),
    (25, "Bumerán", "", &[]),
    (35, "Molinete", "", &[]),
    (38, "Caer", "", &[]),
    (41, "Latigazo", "", &[]),
    (43, "Giro alrededor del centro", "", &[]),
    (52, "Curva hacia arriba", "Curva hacia abajo", &[]),
    (56, "Voltereta", "", &[]),
];
/// Emphasis effects without colours: preset number, name and options (an amount of its own, not
/// the subtype).
pub const EMPHASES: &[(u16, &str, &[Choice])] = &[
    (26, "Pulso", &[]),
    (8, "Girar", TURNS),
    (6, "Crecer o encoger", SIZES),
    (32, "Balancear", &[]),
    (35, "Parpadear", &[]),
    (9, "Transparencia", SEE_THROUGH),
    (24, "Oscurecer", &[]),
    (30, "Aclarar", &[]),
    (25, "Desaturar", &[]),
    (21, "Color complementario", &[]),
    (22, "Color complementario 2", &[]),
    (23, "Color de contraste", &[]),
    (34, "Ola", &[]),
    (36, "Brillo", &[]),
    (10, "Destello en negrita", &[]),
    (15, "Aparición de la negrita", &[]),
    (18, "Subrayado letra a letra", &[]),
];
/// Emphasis effects that take a colour.
pub const COLOURS: &[(u8, &str)] = &[(1, "Color de relleno"), (3, "Color del texto"), (7, "Color de la línea"), (19, "Cambiar de color"), (27, "Pulso de color"), (28, "Crecer con color"), (16, "Color de pincel")];
/// Straight paths: preset number, name and end in thousandths of the slide.
pub const LINES_OUT: &[(u16, &str, (i16, i16))] = &[
    (63, "Trayectoria a la derecha", (250, 0)),
    (35, "Trayectoria a la izquierda", (-250, 0)),
    (42, "Trayectoria hacia abajo", (0, 250)),
    (64, "Trayectoria hacia arriba", (0, -250)),
    (49, "Trayectoria en diagonal hacia abajo", (250, 250)),
    (56, "Trayectoria en diagonal hacia arriba", (250, -250)),
];
/// Other paths. Sizes are in fractions of the slide, wider than high on purpose: a slide is too.
pub const PATHS: &[(u16, &str, &str)] = &[
    (37, "Arco hacia abajo", "M 0 0 C 0 0.11 0.056 0.2 0.125 0.2 C 0.194 0.2 0.25 0.11 0.25 0 E"),
    (44, "Arco hacia arriba", "M 0 0 C 0 -0.11 0.056 -0.2 0.125 -0.2 C 0.194 -0.2 0.25 -0.11 0.25 0 E"),
    (51, "Arco a la izquierda", "M 0 0 C -0.062 0 -0.112 0.1 -0.112 0.222 C -0.112 0.345 -0.062 0.444 0 0.444 E"),
    (58, "Arco a la derecha", "M 0 0 C 0.062 0 0.112 0.1 0.112 0.222 C 0.112 0.345 0.062 0.444 0 0.444 E"),
    (50, "Giro hacia abajo", "M 0 0 L 0.125 0 C 0.194 0 0.25 0.1 0.25 0.222 L 0.25 0.444 E"),
    (43, "Giro hacia arriba", "M 0 0 L 0.125 0 C 0.194 0 0.25 -0.1 0.25 -0.222 L 0.25 -0.444 E"),
    (59, "Curva en S", "M 0 0 C 0.14 0 0.11 0.3 0.25 0.3 E"),
    (40, "Onda", "M 0 0 C 0.02 -0.15 0.043 -0.15 0.063 0 C 0.083 0.15 0.105 0.15 0.125 0 C 0.145 -0.15 0.168 -0.15 0.188 0 C 0.208 0.15 0.23 0.15 0.25 0 E"),
    (38, "Zigzag", "M 0 0 L 0.042 -0.111 L 0.083 0 L 0.125 -0.111 L 0.167 0 L 0.208 -0.111 L 0.25 0 E"),
    (62, "Escalera", "M 0 0 L 0.062 0 L 0.062 0.111 L 0.125 0.111 L 0.125 0.222 L 0.188 0.222 L 0.188 0.333 L 0.25 0.333 E"),
    (54, "Botes a la derecha", "M 0 0 C 0.02 -0.22 0.07 -0.22 0.09 0 C 0.105 -0.15 0.145 -0.15 0.16 0 C 0.17 -0.09 0.2 -0.09 0.21 0 C 0.217 -0.04 0.243 -0.04 0.25 0 E"),
    (1, "Círculo", "M 0 0 C 0.069 0 0.125 0.099 0.125 0.222 C 0.125 0.345 0.069 0.444 0 0.444 C -0.069 0.444 -0.125 0.345 -0.125 0.222 C -0.125 0.099 -0.069 0 0 0 Z"),
    (7, "Cuadrado", "M 0 0 L 0.2 0 L 0.2 0.356 L 0 0.356 L 0 0 Z"),
    (3, "Rombo", "M 0 0 L 0.125 0.222 L 0 0.444 L -0.125 0.222 L 0 0 Z"),
    (13, "Triángulo", "M 0 0 L 0.125 0.385 L -0.125 0.385 L 0 0 Z"),
    (4, "Hexágono", "M 0 0 L 0.062 -0.192 L 0.188 -0.192 L 0.25 0 L 0.188 0.192 L 0.062 0.192 L 0 0 Z"),
    (5, "Estrella", "M 0 0 L 0.028 0.154 L 0.119 0.154 L 0.045 0.249 L 0.073 0.403 L 0 0.308 L -0.073 0.403 L -0.045 0.249 L -0.119 0.154 L -0.028 0.154 L 0 0 Z"),
    (9, "Corazón", "M 0 0 C 0.02 -0.1 0.125 -0.12 0.125 0.02 C 0.125 0.14 0.05 0.22 0 0.33 C -0.05 0.22 -0.125 0.14 -0.125 0.02 C -0.125 -0.12 -0.02 -0.1 0 0 Z"),
    (26, "Ocho horizontal", "M 0 0 C 0.04 -0.2 0.125 -0.2 0.125 0 C 0.125 0.2 0.04 0.2 0 0 C -0.04 -0.2 -0.125 -0.2 -0.125 0 C -0.125 0.2 -0.04 0.2 0 0 Z"),
    (22, "Ocho vertical", "M 0 0 C -0.11 0.07 -0.11 0.222 0 0.222 C 0.11 0.222 0.11 0.07 0 0 C -0.11 -0.07 -0.11 -0.222 0 -0.222 C 0.11 -0.222 0.11 -0.07 0 0 Z"),
    (46, "Espiral", "M 0 0 C 0 -0.055 0.05 -0.055 0.05 0 C 0.05 0.11 -0.05 0.11 -0.05 0 C -0.05 -0.166 0.1 -0.166 0.1 0 C 0.1 0.222 -0.1 0.222 -0.1 0 C -0.1 -0.277 0.15 -0.277 0.15 0 E"),
    (15, "Pentágono", "M 0 0 L 0.119 0.154 L 0.073 0.402 L -0.073 0.402 L -0.119 0.154 L 0 0 Z"),
    (10, "Octógono", "M 0 0 L 0.096 0 L 0.163 0.12 L 0.163 0.29 L 0.096 0.411 L 0 0.411 L -0.068 0.29 L -0.068 0.12 L 0 0 Z"),
    (16, "Estrella de 4 puntas", "M 0 0 L 0.035 0.159 L 0.125 0.222 L 0.035 0.285 L 0 0.444 L -0.035 0.285 L -0.125 0.222 L -0.035 0.159 L 0 0 Z"),
    (11, "Estrella de 6 puntas", "M 0 0 L 0.036 0.111 L 0.108 0.111 L 0.072 0.222 L 0.108 0.333 L 0.036 0.333 L 0 0.444 L -0.036 0.333 L -0.108 0.333 L -0.072 0.222 L -0.108 0.111 L -0.036 0.111 L 0 0 Z"),
    (17, "Estrella de 8 puntas", "M 0 0 L 0.036 0.066 L 0.088 0.065 L 0.088 0.158 L 0.125 0.222 L 0.088 0.287 L 0.088 0.379 L 0.036 0.378 L 0 0.444 L -0.036 0.378 L -0.088 0.379 L -0.088 0.287 L -0.125 0.222 L -0.088 0.158 L -0.088 0.065 L -0.036 0.066 L 0 0 Z"),
    (12, "Óvalo", "M 0 0 C 0.065 0 0.125 0.053 0.125 0.111 C 0.125 0.169 0.065 0.222 0 0.222 C -0.065 0.222 -0.125 0.169 -0.125 0.111 C -0.125 0.053 -0.065 0 0 0 Z"),
    (2, "Triángulo rectángulo", "M 0 0 L 0 0.356 L 0.2 0.356 L 0 0 Z"),
    (33, "Triángulo invertido", "M 0 0 L -0.125 -0.385 L 0.125 -0.385 L 0 0 Z"),
    (14, "Paralelogramo", "M 0 0 L 0.2 0 L 0.14 0.249 L -0.06 0.249 L 0 0 Z"),
    (8, "Trapecio", "M 0 0 L 0.12 0 L 0.18 0.267 L -0.06 0.267 L 0 0 Z"),
    (6, "Luna creciente", "M 0 0 C -0.039 -0.04 -0.086 -0.04 -0.125 0 C -0.164 0.04 -0.188 0.113 -0.188 0.192 C -0.188 0.272 -0.164 0.345 -0.125 0.385 C -0.086 0.425 -0.039 0.425 0 0.385 C -0.042 0.349 -0.068 0.275 -0.068 0.192 C -0.068 0.11 -0.042 0.035 0 0 Z"),
    (18, "Lágrima", "M 0 0 C 0 0 0.047 0.093 0.064 0.196 C 0.08 0.298 0.047 0.391 0 0.391 C -0.047 0.391 -0.08 0.298 -0.064 0.196 C -0.047 0.093 0 0 0 0 Z"),
    (24, "Rizo", "M 0 0 C 0.04 0 0.08 -0.021 0.107 -0.053 C 0.134 -0.086 0.147 -0.128 0.148 -0.16 C 0.149 -0.192 0.137 -0.213 0.125 -0.213 C 0.113 -0.213 0.101 -0.192 0.102 -0.16 C 0.103 -0.128 0.116 -0.086 0.143 -0.053 C 0.17 -0.021 0.21 0 0.25 0 E"),
    (53, "Muelle", "M 0 0 C 0.029 0 0.055 -0.03 0.061 -0.062 C 0.066 -0.095 0.05 -0.124 0.031 -0.124 C 0.013 -0.124 -0.003 -0.095 0.002 -0.062 C 0.007 -0.03 0.034 0 0.062 0 C 0.091 0 0.118 -0.03 0.123 -0.062 C 0.128 -0.095 0.112 -0.124 0.094 -0.124 C 0.075 -0.124 0.059 -0.095 0.064 -0.062 C 0.07 -0.03 0.096 0 0.125 0 C 0.154 0 0.18 -0.03 0.186 -0.062 C 0.191 -0.095 0.175 -0.124 0.156 -0.124 C 0.138 -0.124 0.122 -0.095 0.127 -0.062 C 0.132 -0.03 0.159 0 0.187 0 C 0.216 0 0.243 -0.03 0.248 -0.062 C 0.253 -0.095 0.237 -0.124 0.219 -0.124 C 0.2 -0.124 0.184 -0.095 0.189 -0.062 C 0.195 -0.03 0.221 0 0.25 0 E"),
    (60, "Onda que se apaga", "M 0 0 C 0.008 -0.112 0.017 -0.196 0.025 -0.187 C 0.033 -0.179 0.042 -0.085 0.05 0 C 0.058 0.085 0.067 0.146 0.075 0.139 C 0.083 0.131 0.092 0.061 0.1 0 C 0.108 -0.061 0.117 -0.102 0.125 -0.095 C 0.133 -0.088 0.142 -0.039 0.15 0 C 0.158 0.039 0.167 0.063 0.175 0.057 C 0.183 0.052 0.192 0.021 0.2 0 C 0.208 -0.021 0.217 -0.031 0.225 -0.027 C 0.233 -0.022 0.242 -0.008 0.25 0 C 0.258 0.008 0.267 0.008 0.275 0.005 C 0.283 0.003 0.292 0 0.3 0 E"),
    (45, "Latido", "M 0 0 L 0.08 0 L 0.1 -0.036 L 0.12 0 L 0.135 0.036 L 0.155 -0.196 L 0.175 0.089 L 0.19 0 L 0.27 0 E"),
    (41, "Botes a la izquierda", "M 0 0 C -0.02 -0.22 -0.07 -0.22 -0.09 0 C -0.105 -0.15 -0.145 -0.15 -0.16 0 C -0.17 -0.09 -0.2 -0.09 -0.21 0 C -0.217 -0.04 -0.243 -0.04 -0.25 0 E"),
    (34, "Cuadrado invertido", "M 0 0 L 0 -0.356 L 0.2 -0.356 L 0.2 0 L 0 0 Z"),
];

/// Name of an effect of the catalogue; `None` for any other.
pub fn name(e: Effect, output: bool) -> Option<&'static str> {
    let in_out = |id: u16| IN_OUTS.iter().find(|p| p.0 == id).map(|p| if output && !p.2.is_empty() { p.2 } else { p.1 });
    match e {
        Effect::Pulse => EMPHASES.first().map(|p| p.1),
        Effect::Rotate => Some("Girar"),
        Effect::Emphasis(id, _) => EMPHASES.iter().find(|p| p.0 == id).map(|p| p.1),
        Effect::Color(id, _) => COLOURS.iter().find(|p| p.0 == id).map(|p| p.1),
        Effect::MotionPath(x, y) => LINES_OUT.iter().find(|l| (x.signum(), y.signum()) == (l.2 .0.signum(), l.2 .1.signum())).map(|l| l.1).or(Some("Trayectoria recta")),
        Effect::Path(0) => Some("Trayectoria dibujada a mano"),
        Effect::Path(id) => PATHS.iter().find(|p| p.0 == id).map(|p| p.1),
        Effect::Media(Call::Play) => Some("Reproducir"),
        Effect::Media(Call::Toggle) => Some("Reproducir o parar"),
        Effect::Media(Call::Stop) => Some("Parar"),
        e => in_out(in_out_of(e)?.0),
    }
}
/// Options of an effect: directions, spokes, amounts.
pub fn choices(e: Effect) -> &'static [Choice] {
    match e {
        Effect::Rotate => TURNS,
        Effect::Emphasis(id, _) => EMPHASES.iter().find(|p| p.0 == id).map_or(&[], |p| p.2),
        e => in_out_of(e).and_then(|(id, _)| IN_OUTS.iter().find(|p| p.0 == id)).map_or(&[], |p| p.3),
    }
}
/// The option an effect has.
pub fn choice(e: Effect) -> u16 {
    match e {
        Effect::Rotate => 360,
        Effect::Emphasis(_, k) => k,
        e => in_out_of(e).map_or(0, |x| x.1),
    }
}
/// The same effect with another option.
pub fn with_choice(e: Effect, sub: u16) -> Effect {
    match e {
        Effect::Rotate | Effect::Emphasis(8, _) => emphasis(8, sub),
        Effect::Emphasis(id, _) => emphasis(id, sub),
        e => in_out_of(e).map_or(e, |(id, _)| in_out(id, sub)),
    }
}
/// Preset number and subtype of an entrance or exit.
pub fn in_out_of(e: Effect) -> Option<(u16, u16)> {
    let side = |d| match d {
        Direction::Up => 1,
        Direction::Right => 2,
        Direction::Down => 4,
        Direction::Left => 8,
    };
    Some(match e {
        Effect::Appear => (1, 0),
        Effect::Fade => (10, 0),
        Effect::FlyIn(d) => (2, side(d)),
        Effect::Wipe(d) => (22, side(d)),
        Effect::Zoom => (53, 16),
        Effect::InOut(id, sub) => (id, sub),
        _ => return None,
    })
}
/// The entrance or exit of a preset number and subtype.
pub fn in_out(id: u16, sub: u16) -> Effect {
    let side = |default| match sub {
        1 => Some(Direction::Up),
        2 => Some(Direction::Right),
        4 => Some(Direction::Down),
        8 => Some(Direction::Left),
        0 => Some(default),
        _ => None,
    };
    match id {
        1 => Effect::Appear,
        10 => Effect::Fade,
        2 => side(Direction::Down).map_or(Effect::InOut(2, sub), Effect::FlyIn),
        22 => side(Direction::Left).map_or(Effect::InOut(22, sub), Effect::Wipe),
        53 => Effect::Zoom,
        _ => Effect::InOut(id, sub),
    }
}
pub fn emphasis(id: u16, amount: u16) -> Effect {
    match (id, amount) {
        (26, _) => Effect::Pulse,
        (8, 360) => Effect::Rotate,
        _ => Effect::Emphasis(id, amount),
    }
}
/// The first option of a preset, for when it is chosen.
pub fn first_choice(e: Effect) -> Effect {
    let c = choices(e);
    match e {
        Effect::Emphasis(6, _) => Effect::Emphasis(6, 150),
        Effect::Emphasis(9, _) => Effect::Emphasis(9, 50),
        Effect::Emphasis(8, _) | Effect::Rotate => Effect::Rotate,
        e => c.first().map_or(e, |c| with_choice(e, c.0)),
    }
}
/// How long a new effect lasts, in milliseconds.
pub fn default_length(id: u16) -> u32 {
    match id {
        6 | 8 | 13 | 20 | 21 | 26 | 35 | 45 => 2000,
        7 | 19 | 28 => 5000,
        15 | 25 | 30 | 31 | 37 | 38 | 42 | 43 | 47 | 50 | 52 | 55 | 56 => 1000,
        _ => 500,
    }
}

/// A behaviour of an entrance, before it is written.
#[derive(Clone, Debug)]
enum Piece {
    Mask(String),
    /// Attribute, values at times (thousandths) and formula.
    Keys(&'static str, Vec<(u32, String)>, &'static str),
}
/// When it begins and how long it lasts (thousandths of the effect), and its smooth ends.
type Timed = (Piece, (u32, u32), (u32, u32));

fn mask(f: impl Into<String>) -> Timed {
    (Piece::Mask(f.into()), (0, 1000), (0, 0))
}
fn from_to(attr: &'static str, a: &str, b: &str) -> Timed {
    (Piece::Keys(attr, vec![(0, a.into()), (1000, b.into())], ""), (0, 1000), (0, 0))
}
const X: &str = "ppt_x";
const Y: &str = "ppt_y";
const W: &str = "ppt_w";
const H: &str = "ppt_h";
const R: &str = "style.rotation";

/// The behaviours of an entrance.
fn entrance(id: u16, sub: u16) -> Vec<Timed> {
    let still = |a: &'static str| from_to(a, &format!("#{a}"), &format!("#{a}"));
    let fade = || mask("fade");
    let grow = || vec![from_to(W, "0", "#ppt_w"), from_to(H, "0", "#ppt_h")];
    let inout = |n: &str| mask(format!("{n}({})", if sub == 32 { "out" } else { "in" }));
    // From 0 to 1, what the formula makes of it.
    let by = |a: &'static str, f: &'static str| (Piece::Keys(a, vec![(0, "0".into()), (1000, "1".into())], f), (0, 1000), (0, 0));
    let line = |n: &str, h: &str, v: &str| mask(format!("{n}({})", if sub == 5 { v } else { h }));
    match id {
        1 => vec![],
        2 | 7 => {
            let x = if sub & 8 != 0 { "0-#ppt_w/2" } else if sub & 2 != 0 { "1+#ppt_w/2" } else { "#ppt_x" };
            let y = if sub & 1 != 0 { "0-#ppt_h/2" } else if sub & 4 != 0 { "1+#ppt_h/2" } else { "#ppt_y" };
            vec![from_to(X, x, "#ppt_x"), from_to(Y, y, "#ppt_y")]
        }
        3 => vec![line("blinds", "horizontal", "vertical")],
        4 => vec![inout("box")],
        5 => vec![line("checkerboard", "across", "down")],
        6 => vec![inout("circle")],
        8 => vec![inout("diamond")],
        9 => vec![mask("dissolve")],
        12 => vec![mask(match sub {
            8 => "slide(fromLeft)",
            2 => "slide(fromRight)",
            1 => "slide(fromTop)",
            _ => "slide(fromBottom)",
        })],
        13 => vec![inout("plus")],
        14 => vec![line("randombar", "horizontal", "vertical")],
        15 => {
            let mut v = grow();
            for (a, f) in [(X, "#ppt_x+(cos(-2*pi*(1-$))*-#ppt_x-sin(-2*pi*(1-$))*(1-#ppt_y))*(1-$)"), (Y, "#ppt_y+(sin(-2*pi*(1-$))*-#ppt_x+cos(-2*pi*(1-$))*(1-#ppt_y))*(1-$)")] {
                v.push((Piece::Keys(a, vec![(0, "0".into()), (1000, "1".into())], f), (0, 1000), (0, 0)));
            }
            v
        }
        16 => vec![mask(match sub {
            42 => "barn(outHorizontal)",
            21 => "barn(inVertical)",
            37 => "barn(outVertical)",
            _ => "barn(inHorizontal)",
        })],
        17 => {
            let mut v = vec![];
            match sub {
                8 => v.push(from_to(X, "#ppt_x-#ppt_w/2", "#ppt_x")),
                2 => v.push(from_to(X, "#ppt_x+#ppt_w/2", "#ppt_x")),
                1 => v.push(from_to(Y, "#ppt_y-#ppt_h/2", "#ppt_y")),
                4 => v.push(from_to(Y, "#ppt_y+#ppt_h/2", "#ppt_y")),
                _ => {}
            }
            if matches!(sub, 1 | 4) {
                v.extend([still(W), from_to(H, "0", "#ppt_h")]);
            } else {
                v.extend([from_to(W, "0", "#ppt_w"), still(H)]);
            }
            v
        }
        18 => vec![mask(match sub {
            6 => "strips(downRight)",
            9 => "strips(upLeft)",
            3 => "strips(upRight)",
            _ => "strips(downLeft)",
        })],
        19 if sub == 5 => vec![by(H, "#ppt_h*sin(2.5*pi*$)"), still(W)],
        19 => vec![by(W, "#ppt_w*sin(2.5*pi*$)"), still(H)],
        20 => vec![mask("wedge")],
        21 => vec![mask(format!("wheel({})", sub.max(1)))],
        22 => vec![mask(match sub {
            2 => "wipe(right)",
            1 => "wipe(up)",
            4 => "wipe(down)",
            _ => "wipe(left)",
        })],
        23 => {
            let k = match sub {
                32 => "4*",
                272 => "2/3*",
                288 => "4/3*",
                _ => "0*",
            };
            let mut v = vec![from_to(W, &format!("{k}#ppt_w"), "#ppt_w"), from_to(H, &format!("{k}#ppt_h"), "#ppt_h")];
            if sub == 528 {
                v.extend([from_to(X, "0.5", "#ppt_x"), from_to(Y, "0.5", "#ppt_y")]);
            }
            v
        }
        // It comes edge on from a side, and opens in its place.
        25 => vec![
            (Piece::Mask("fade".into()), (0, 1000), (0, 500)),
            still(H),
            (from_to(R, "-90", "0").0, (0, 500), (0, 500)),
            (from_to(W, "#ppt_w", "#ppt_w*.05").0, (0, 500), (0, 500)),
            (from_to(X, "#ppt_x+.4", "#ppt_x").0, (0, 500), (0, 500)),
            (from_to(Y, "#ppt_y-.2", "#ppt_y+.1").0, (0, 500), (0, 500)),
            (from_to(W, "#ppt_w*.05", "#ppt_w").0, (500, 500), (500, 0)),
            (from_to(Y, "#ppt_y+.1", "#ppt_y").0, (500, 500), (500, 0)),
        ],
        26 => {
            let mut v = vec![(Piece::Mask("wipe(down)".into()), (0, 290), (0, 0)), (from_to(X, "#ppt_x-0.25", "#ppt_x").0, (0, 911), (0, 0))];
            // Falls, and then three bounces, each a third as high.
            for (b, d, f, a) in [(0, 332, "#ppt_y-sin(pi*$)/3", "0.5"), (332, 332, "#ppt_y-sin(pi*$)/9", "0"), (662, 166, "#ppt_y-sin(pi*$)/27", "0"), (828, 82, "#ppt_y-sin(pi*$)/81", "0")] {
                v.push((Piece::Keys(Y, vec![(0, a.into()), (1000, "1".into())], f), (b, d), (0, 0)));
            }
            v
        }
        28 => vec![still(X), from_to(Y, "1+#ppt_h/2", "0-#ppt_h/2")],
        30 => vec![
            (Piece::Mask("fade".into()), (0, 800), (0, 1000)),
            (from_to(R, "-90", "0").0, (0, 800), (0, 1000)),
            (from_to(X, "#ppt_x+0.4", "#ppt_x-0.05").0, (0, 800), (0, 1000)),
            (from_to(Y, "#ppt_y-0.4", "#ppt_y+0.1").0, (0, 800), (0, 1000)),
            (from_to(X, "#ppt_x-0.05", "#ppt_x").0, (800, 200), (1000, 0)),
            (from_to(Y, "#ppt_y+0.1", "#ppt_y").0, (800, 200), (1000, 0)),
        ],
        31 => {
            let mut v = grow();
            v.extend([from_to(R, "90", "0"), fade()]);
            v
        }
        35 => {
            let mut v = grow();
            v.extend([from_to(R, "720", "0"), fade()]);
            v
        }
        // It falls on a corner, bounces to the other one and lies down.
        38 => vec![
            (from_to(R, "-45", "-45").0, (0, 455), (0, 0)),
            (from_to(Y, "#ppt_y-1", "#ppt_y-(0.354*#ppt_w-0.172*#ppt_h)").0, (0, 455), (0, 0)),
            (Piece::Keys(R, vec![(0, "-45".into()), (699, "45".into()), (1000, "0".into())], ""), (455, 455), (0, 0)),
            (by(Y, "#ppt_y-(0.354*#ppt_w-0.172*#ppt_h)-sin(pi*$)*#ppt_h/2").0, (455, 400), (0, 0)),
            (from_to(Y, "#ppt_y-(0.354*#ppt_w-0.172*#ppt_h)", "#ppt_y").0, (855, 145), (0, 0)),
        ],
        41 => {
            let past = |a: &'static str, from: &str, over: &str| (Piece::Keys(a, vec![(0, from.into()), (500, over.into()), (1000, format!("#{a}"))], ""), (0, 1000), (0, 0));
            vec![past(X, "#ppt_x", "#ppt_x+.1"), still(Y), past(W, "#ppt_w/10", "#ppt_w+.01"), past(H, "#ppt_h/10", "#ppt_h+.01"), fade()]
        }
        // Half a turn around a point under it.
        43 => vec![
            (Piece::Mask("fade".into()), (0, 100), (0, 0)),
            (from_to(Y, "#ppt_y+0.31", "#ppt_y+0.31").0, (0, 400), (0, 0)),
            (by(X, "#ppt_x+0.155*sin(pi*$)").0, (400, 600), (0, 500)),
            (by(Y, "#ppt_y+0.155*(1+cos(pi*$))").0, (400, 600), (0, 500)),
        ],
        37 => vec![fade(), still(X), (from_to(Y, "#ppt_y+1", "#ppt_y-0.03").0, (0, 900), (0, 1000)), (from_to(Y, "#ppt_y-0.03", "#ppt_y").0, (900, 100), (1000, 0))],
        42 => vec![fade(), still(X), from_to(Y, "#ppt_y+0.1", "#ppt_y")],
        45 => vec![fade(), (Piece::Keys(W, vec![(0, "0".into()), (1000, "1".into())], "#ppt_w*sin(2.5*pi*$)"), (0, 1000), (0, 0)), still(H)],
        47 => vec![fade(), still(X), from_to(Y, "#ppt_y-0.1", "#ppt_y")],
        49 => {
            let mut v = grow();
            v.extend([from_to(R, "360", "0"), fade()]);
            v
        }
        50 => vec![from_to(W, "#ppt_w+.3", "#ppt_w"), still(H), fade()],
        52 => vec![
            fade(),
            (from_to(W, "#ppt_w*2.5", "#ppt_w").0, (0, 1000), (0, 500)),
            (from_to(H, "#ppt_h*2.5", "#ppt_h").0, (0, 1000), (0, 500)),
            (by(X, "#ppt_x+(1-$)*(1.7*$-0.46)").0, (0, 1000), (0, 500)),
            (by(Y, "#ppt_y+0.93*(1-$)*(1-$)").0, (0, 1000), (0, 500)),
        ],
        56 => vec![by(W, "#ppt_w*cos(2*pi*$)"), by(X, "#ppt_x+sin(pi*$)*#ppt_w/2"), from_to(Y, "0-#ppt_h/2", "#ppt_y"), from_to(R, "0", "360")],
        53 => {
            let mut v = grow();
            v.push(fade());
            v
        }
        55 => vec![from_to(W, "#ppt_w*0.70", "#ppt_w"), still(H), fade()],
        _ => vec![fade()],
    }
}

/// Behaviours of an effect as XML. `tgt`: its target; `next` gives `cTn` ids.
pub(crate) fn behaviours(p: &str, tgt: &str, e: Effect, output: bool, next: &mut dyn FnMut() -> u32) -> String {
    let attr = |n: &str| format!("<{p}:attrNameLst><{p}:attrName>{n}</{p}:attrName></{p}:attrNameLst>");
    let when = |b: u32| if b > 0 { format!("><{p}:stCondLst><{p}:cond delay=\"{b}\"/></{p}:stCondLst></{p}:cTn>") } else { "/>".into() };
    let set = |id: u32, a: &str, v: &str, dur: &str, delay: Option<u32>| {
        let d = delay.map_or("/>".into(), |d| format!("><{p}:stCondLst><{p}:cond delay=\"{d}\"/></{p}:stCondLst></{p}:cTn>"));
        format!("<{p}:set><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"{dur}\" fill=\"hold\"{d}{tgt}{}</{p}:cBhvr><{p}:to><{p}:strVal val=\"{v}\"/></{p}:to></{p}:set>", attr(a))
    };
    if let Some((id, sub)) = in_out_of(e) {
        let total = default_length(id);
        let mut v = entrance(id, sub);
        if output {
            // Backwards: the last piece first, each from its end to its beginning.
            for (piece, (b, d), (acc, dec)) in &mut v {
                *b = 1000 - *b - *d;
                std::mem::swap(acc, dec);
                if let Piece::Keys(_, k, _) = piece {
                    k.reverse();
                    k.iter_mut().for_each(|x| x.0 = 1000 - x.0);
                }
            }
        }
        let ms = |k: u32| k * total / 1000;
        let mut body = String::new();
        for (piece, (b, d), (acc, dec)) in v {
            let smooth = |k: &str, v: u32| if v > 0 { format!(" {k}=\"{}\"", v * 100) } else { String::new() };
            let c = format!("<{p}:cTn id=\"{}\" dur=\"{}\"{}{}", next(), ms(d).max(1), smooth("accel", acc), smooth("decel", dec));
            match piece {
                Piece::Mask(f) => body += &format!("<{p}:animEffect transition=\"{}\" filter=\"{f}\"><{p}:cBhvr>{c}{}{tgt}</{p}:cBhvr></{p}:animEffect>", if output { "out" } else { "in" }, when(ms(b))),
                Piece::Keys(a, keys, f) => {
                    let fm = if f.is_empty() { String::new() } else { format!(" fmla=\"{f}\"") };
                    let tavs: String = keys.iter().map(|(t, v)| format!("<{p}:tav tm=\"{}\"{fm}><{p}:val><{p}:{} val=\"{v}\"/></{p}:val></{p}:tav>", t * 100, if v.parse::<f32>().is_ok() { "fltVal" } else { "strVal" })).collect();
                    // Only what lasts to the end is kept there.
                    let hold = if b + d == 1000 { " fill=\"hold\"" } else { "" };
                    body += &format!("<{p}:anim calcmode=\"lin\" valueType=\"num\"><{p}:cBhvr additive=\"base\">{c}{hold}{}{tgt}{}</{p}:cBhvr><{p}:tavLst>{tavs}</{p}:tavLst></{p}:anim>", when(ms(b)), attr(a));
                }
            }
        }
        // An entrance shows the shape at the start; an exit hides it at the end.
        let vis = set(next(), "style.visibility", if output { "hidden" } else { "visible" }, "1", Some(if output && id != 1 { total - 1 } else { 0 }));
        return if output { body + &vis } else { vis + &body };
    }
    let turn = |id: u32, by: i32, dur: u32, b: u32| format!("<{p}:animRot by=\"{}\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"{dur}\" fill=\"hold\"{}{tgt}{}</{p}:cBhvr></{p}:animRot>", by * 60_000, when(b), attr("r"));
    let hsl = |ids: [u32; 4], h: i32, s: i32, l: i32| {
        let c = |id: u32, a: &str| format!("<{p}:animClr clrSpc=\"hsl\" dir=\"cw\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"500\" fill=\"hold\"/>{tgt}{}</{p}:cBhvr><{p}:by><{p}:hsl h=\"{h}\" s=\"{s}\" l=\"{l}\"/></{p}:by></{p}:animClr>", attr(a));
        format!("{}{}{}{}", c(ids[0], "style.color"), c(ids[1], "fillcolor"), c(ids[2], "stroke.color"), set(ids[3], "fill.type", "solid", "500", None))
    };
    let motion = |id: u32, d: &str, dur: u32, back: bool| format!("<{p}:animMotion origin=\"layout\" path=\"{d}\" pathEditMode=\"relative\" ptsTypes=\"\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"{dur}\"{} fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>ppt_x</{p}:attrName><{p}:attrName>ppt_y</{p}:attrName></{p}:attrNameLst></{p}:cBhvr></{p}:animMotion>", if back { " autoRev=\"1\"" } else { "" });
    let scale = |id: u32, x: u32, y: u32, dur: u32, back: bool| format!("<{p}:animScale><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"{dur}\"{} fill=\"hold\"/>{tgt}</{p}:cBhvr><{p}:by x=\"{x}\" y=\"{y}\"/></{p}:animScale>", if back { " autoRev=\"1\"" } else { "" });
    let letters = |s: String| s.replacen("cBhvr>", "cBhvr override=\"childStyle\">", 1);
    let mut ids = || [next(), next(), next(), next()];
    match e {
        Effect::Pulse => scale(ids()[0], 105_000, 105_000, 250, true),
        Effect::Rotate => turn(ids()[0], 360, 2000, 0),
        Effect::Emphasis(8, d) => turn(ids()[0], d as i32, 2000, 0),
        Effect::Emphasis(6, k) => scale(ids()[0], k as u32 * 1000, k as u32 * 1000, 2000, false),
        Effect::Emphasis(9, k) => {
            let (i, o) = (ids(), 1. - k.min(100) as f32 / 100.);
            format!("{}<{p}:animEffect filter=\"image\" prLst=\"opacity: {o}\"><{p}:cBhvr rctx=\"IE\"><{p}:cTn id=\"{}\" dur=\"indefinite\"/>{tgt}</{p}:cBhvr></{p}:animEffect>", set(i[0], "style.opacity", &o.to_string(), "indefinite", None), i[1])
        }
        Effect::Emphasis(24, _) => hsl(ids(), 0, -12_549, -25_098),
        Effect::Emphasis(30, _) => hsl(ids(), 0, 12_549, 25_098),
        Effect::Emphasis(25, _) => hsl(ids(), 0, -70_196, 0),
        Effect::Emphasis(21, _) => hsl(ids(), 7_200_000, 0, 0),
        Effect::Emphasis(22, _) => hsl(ids(), -7_200_000, 0, 0),
        Effect::Emphasis(23, _) => hsl(ids(), 10_800_000, 0, 0),
        Effect::Emphasis(32, _) => {
            let (i, j) = (ids(), ids());
            [turn(i[0], 2, 100, 0), turn(i[1], -4, 200, 200), turn(i[2], 4, 200, 400), turn(i[3], -4, 200, 600), turn(j[0], 2, 200, 800)].concat()
        }
        Effect::Emphasis(35, _) => format!("<{p}:anim calcmode=\"discrete\" valueType=\"str\"><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"1000\" fill=\"hold\"/>{tgt}{}</{p}:cBhvr><{p}:tavLst><{p}:tav tm=\"0\"><{p}:val><{p}:strVal val=\"hidden\"/></{p}:val></{p}:tav><{p}:tav tm=\"50000\"><{p}:val><{p}:strVal val=\"visible\"/></{p}:val></{p}:tav></{p}:tavLst></{p}:anim>", ids()[0], attr("style.visibility")),
        Effect::Emphasis(34, _) => {
            let (i, j) = (ids(), ids());
            [motion(i[0], "M 0 0 L 0 -0.07213 E", 250, true), turn(i[1], 25, 125, 0), turn(i[2], -25, 125, 125), turn(i[3], -25, 125, 250), turn(j[0], 25, 125, 375)].concat()
        }
        Effect::Emphasis(10, _) => {
            let keys: String = [(0, "normal"), (50_000, "bold"), (60_000, "normal"), (100_000, "normal")].iter().map(|(t, v)| format!("<{p}:tav tm=\"{t}\"><{p}:val><{p}:strVal val=\"{v}\"/></{p}:val></{p}:tav>")).collect();
            format!("<{p}:anim calcmode=\"discrete\" valueType=\"str\"><{p}:cBhvr override=\"childStyle\"><{p}:cTn id=\"{}\" dur=\"2000\" fill=\"hold\"/>{tgt}{}</{p}:cBhvr><{p}:tavLst>{keys}</{p}:tavLst></{p}:anim>", ids()[0], attr("style.fontWeight"))
        }
        Effect::Emphasis(15, _) => letters(set(ids()[0], "style.fontWeight", "bold", "500", None)),
        Effect::Emphasis(18, _) => letters(set(ids()[0], "style.textDecorationUnderline", "true", "500", None)),
        Effect::Emphasis(..) => {
            let i = ids();
            let by = |id: u32, a: &str, v: &str| format!("<{p}:anim by=\"{v}\" calcmode=\"lin\" valueType=\"num\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"250\" autoRev=\"1\" fill=\"hold\"/>{tgt}{}</{p}:cBhvr></{p}:anim>", attr(a));
            [scale(i[0], 80_000, 100_000, 250, true), by(i[1], X, "(#ppt_w*0.10)"), by(i[2], Y, "(-#ppt_w*0.10)"), turn(i[3], -8, 250, 0).replacen(" fill=", " autoRev=\"1\" fill=", 1)].concat()
        }
        Effect::Color(id, rgb) => {
            let i = ids();
            let c = |id: u32, a: &str| format!("<{p}:animClr clrSpc=\"rgb\" dir=\"cw\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"2000\" fill=\"hold\"/>{tgt}{}</{p}:cBhvr><{p}:to><a:srgbClr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" val=\"{:06X}\"/></{p}:to></{p}:animClr>", attr(a), rgb & 0xFFFFFF);
            // There and back, or in less time.
            let faster = |s: String, dur: &str| s.replace("dur=\"2000\"", dur);
            match id {
                27 => faster(c(i[0], "style.color") + &c(i[1], "fillcolor") + &set(i[2], "fill.type", "solid", "2000", None), "dur=\"250\" autoRev=\"1\""),
                28 => faster(c(i[0], "style.color") + &c(i[1], "fillcolor") + &set(i[2], "fill.type", "solid", "2000", None), "dur=\"500\"") + &scale(i[3], 150_000, 150_000, 500, false),
                3 => c(i[0], "style.color"),
                16 => letters(c(i[0], "style.color").replace("dur=\"2000\"", "dur=\"500\"")),
                7 => c(i[0], "stroke.color") + &set(i[1], "stroke.on", "true", "2000", None),
                19 => c(i[0], "style.color") + &c(i[1], "fillcolor") + &set(i[2], "fill.type", "solid", "2000", None),
                _ => c(i[0], "fillcolor") + &set(i[1], "fill.type", "solid", "2000", None) + &set(i[2], "fill.on", "true", "2000", None),
            }
        }
        Effect::MotionPath(x, y) => motion(ids()[0], &format!("M 0 0 L {} {} E", x as f32 / 1000., y as f32 / 1000.), 2000, false),
        Effect::Path(id) => motion(ids()[0], PATHS.iter().find(|q| q.0 == id).map_or("M 0 0 L 0.25 0 E", |q| q.2), 2000, false),
        _ => String::new(),
    }
}

/// Those that go letter by letter from the start: the wait between them, per cent of what one takes.
pub(crate) fn by_letter(e: Effect) -> Option<u32> {
    match e {
        Effect::Emphasis(15, _) | Effect::Color(16, _) => Some(5),
        Effect::Emphasis(18, _) => Some(40),
        _ => None,
    }
}

/// Preset number, class and subtype to write for an effect.
pub(crate) fn numbers(e: Effect, output: bool) -> (u16, &'static str, u16) {
    if let Some((id, sub)) = in_out_of(e) {
        return (id, if output { "exit" } else { "entr" }, sub);
    }
    match e {
        Effect::Pulse => (26, "emph", 0),
        Effect::Rotate => (8, "emph", 0),
        Effect::Emphasis(id, _) => (id, "emph", 0),
        Effect::Color(id, _) => (id as u16, "emph", if matches!(id, 16 | 19 | 27 | 28) { 0 } else { 2 }),
        Effect::MotionPath(x, y) => (LINES_OUT.iter().find(|l| (x.signum(), y.signum()) == (l.2 .0.signum(), l.2 .1.signum())).map_or(0, |l| l.0), "path", 0),
        Effect::Path(id) => (id, "path", 0),
        _ => (0, "entr", 0),
    }
}
