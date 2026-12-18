//! PPTX al modelo.
use super::modelo::*;
use super::Zip;

pub fn leer(_z: &mut Zip) -> Result<Pres, String> {
    Err("Todavía no se pueden guardar presentaciones ODP.".into())
}
