//! In memory: puts a chart on the first sheet, moves and removes what is there, and opens it again. Writes nothing.
use hoja::{edicion::Editor, Libro, Rango};
fn main() {
    for (n, p) in std::env::args().skip(1).enumerate() {
        let r = (|| -> Result<String, String> {
            let b = std::fs::read(p).map_err(|e| e.to_string())?;
            let abrir = |b: Vec<u8>| -> Result<(Libro, ooxml::Paquete), String> {
                let mut q = ooxml::Paquete::de_bytes(b).map_err(|e| e.to_string())?;
                Ok((Libro::de_paquete(&mut q, &mut |_| {}).map_err(|e| e.to_string())?, q))
            };
            let (mut l, q) = abrir(b)?;
            let mut e = Editor::de_paquete(q).map_err(|e| e.to_string())?;
            let (h, antes) = (l.hojas[0].clone(), l.hojas[0].objetos.len());
            let r = Rango { f0: 0, c0: 0, f1: h.usadas.0.clamp(2, 40) - 1, c1: h.usadas.1.clamp(2, 8) - 1 };
            let puesto = e.insertar_grafico(&mut l, 0, r, n % 5);
            let mut movidos = 0;
            for k in 0..l.hojas[0].objetos.len() {
                movidos += e.mover_objeto(&mut l, 0, k, [50., 60., 200., 150.]).is_ok() as usize;
            }
            let (m, _) = abrir(e.bytes(&l)?)?;
            let bien = m.hojas[0].objetos.len() == l.hojas[0].objetos.len();
            while !l.hojas[0].objetos.is_empty() && e.quitar_objeto(&mut l, 0, 0).is_ok() {}
            let (m, _) = abrir(e.bytes(&l)?)?;
            Ok(format!("{antes} objetos, gráfico {}, {movidos} movidos, relectura {bien}, quedan {}", puesto.map_or_else(|e| e, |_| "sí".into()), m.hojas[0].objetos.len()))
        })();
        println!("#{} {}", n + 1, r.unwrap_or_else(|e| format!("ERROR {e}")));
    }
}
