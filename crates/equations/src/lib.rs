//! Equations: tree model, Word's OMML, ODF's MathML, LibreOffice Math syntax and a math
//! layout engine of our own that emits `render` commands.
pub mod font;
pub mod letters;
pub mod layout;
pub mod mathml;
pub mod model;
pub mod omml;
pub mod syntax;

pub use model::{Equation, Elem, Style, Family, Row, Char, Limits, FracKind};
pub use layout::{layout, Drawn};
