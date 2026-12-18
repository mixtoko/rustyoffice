//! Modelo a ODP.
use super::modelo::*;
use super::Zip;

pub fn escribir(_p: &Pres, _z: &mut Zip) -> Result<Vec<u8>, String> {
    Err("Todavía no se pueden guardar presentaciones ODP.".into())
}
