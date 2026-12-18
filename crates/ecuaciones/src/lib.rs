//! Ecuaciones: modelo en árbol, OMML de Word, MathML de ODF, la sintaxis de LibreOffice Math
//! y una maquetación matemática propia que da órdenes de `dibujo`.
pub mod letras;
pub mod mathml;
pub mod modelo;
pub mod omml;
pub mod sintaxis;

pub use modelo::{Ecuacion, Elem, Estilo, Familia, Fila, Letra, Limites, TipoFrac};
