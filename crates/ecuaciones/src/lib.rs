//! Equations: tree model, Word's OMML, ODF's MathML, LibreOffice Math syntax and a math
//! layout engine of our own that emits `dibujo` commands.
pub mod fuente;
pub mod letras;
pub mod maquetar;
pub mod mathml;
pub mod modelo;
pub mod omml;
pub mod sintaxis;

pub use modelo::{Ecuacion, Elem, Estilo, Familia, Fila, Letra, Limites, TipoFrac};
pub use maquetar::{maquetar, Dibujada};
