//! Outline margin: group lines, +/− buttons and level buttons beside the headers.
//! Only the groups that touch the visible rows and columns are drawn.
use super::*;

/// What a margin button does: show up to a level, or fold or unfold one group by its summary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BotonEsquema {
    Nivel(bool, u8),
    Grupo(bool, u32),
}

/// Size of one level in the margin.
fn paso(z: f32) -> f32 {
    (15. * z.max(0.7)).round()
}

/// Width of the row margin and height of the column margin.
pub(super) fn margen(h: &Hoja, z: f32) -> (f32, f32) {
    let m = |n: u8| if n == 0 { 0. } else { paso(z) * (n as f32 + 1.) + 2. };
    (m(h.esquema.filas.maximo()), m(h.esquema.columnas.maximo()))
}

impl VistaHoja {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pintar_esquema(&mut self, h: &Hoja, g: &Geo, vf: [&Tramos; 2], vc: [&Tramos; 2], x_de: &dyn Fn(bool, f64) -> f32, y_de: &dyn Fn(bool, f64) -> f32, f: &mut Fuentes, o: &mut Vec<Orden>, t: &Tema) {
        self.botones_esquema.clear();
        let (mf, mc) = g.margen;
        if mf == 0. && mc == 0. {
            return;
        }
        let [ax, ay, aw, ah] = self.area;
        let (cw, ch) = g.cab;
        let b = paso(g.z);
        let px = 1. / self.e;
        let cara = f.buscar("Carlito", false, false);
        let tam = 11. * g.z.max(0.7);
        let mut boton = |o: &mut Vec<Orden>, c: Caja, s: &str, que: BotonEsquema, botones: &mut Vec<(Caja, BotonEsquema)>| {
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
            o.extend(marco(c[0], c[1], c[2], c[3], px, t.tenue));
            let forma = f.formar(&cara, s);
            let an = forma.ancho * tam;
            o.push(Orden::Texto { x: c[0] + (c[2] - an) / 2., y: c[1] + c[3] / 2. + cara.altura_x * tam * 0.55, tam, color: t.texto, forma, giro: 0. });
            botones.push((c, que));
        };
        let mut botones = vec![];
        for filas in [true, false] {
            let e = &h.esquema;
            let max = e.eje(filas).maximo();
            if max == 0 {
                continue;
            }
            // Level buttons in the corner.
            for n in 1..=max + 1 {
                let k = (n - 1) as f32 * b + 2.;
                let c = if filas { [ax + k, ay + mc + (ch - mc - b) / 2. + 1., b - 3., b - 3.] } else { [ax + mf + (cw - mf - b) / 2. + 1., ay + k, b - 3., b - 3.] };
                boton(o, c, &n.to_string(), BotonEsquema::Nivel(filas, n), &mut botones);
            }
            for k in [0, 1] {
                let fija = k == 0;
                let v = if filas { vf[k] } else { vc[k] };
                let (Some(primera), Some(ultima)) = (v.first(), v.last()) else { continue };
                // The band of the margin for this zone.
                let zona = if filas {
                    let (y, hh) = if fija { (ay + ch, g.fijo.1) } else { (ay + ch + g.fijo.1, ah - ch - g.fijo.1) };
                    [ax, y, mf, hh]
                } else {
                    let (x, w) = if fija { (ax + cw, g.fijo.0) } else { (ax + cw + g.fijo.0, aw - cw - g.fijo.0) };
                    [x, ay, w, mc]
                };
                o.push(Orden::Recorte { x: zona[0], y: zona[1], w: zona[2], h: zona[3] });
                let eje = if filas { &h.alto } else { &h.ancho };
                let a_pantalla = |p: f64| if filas { y_de(fija, p) } else { x_de(fija, p) };
                // A summary just past the visible part still gets its button.
                let (desde, hasta) = (primera.0.saturating_sub(1), ultima.0 + 1);
                for n in 1..=max {
                    let centro = (n - 1) as f32 * b + b / 2. + 2.;
                    for gr in e.eje(filas).grupos(n, desde, hasta) {
                        let (p0, p1) = (a_pantalla(eje.pos(gr.0)), a_pantalla(eje.pos(gr.1 + 1)));
                        let r = e.resumen(filas, gr);
                        if p1 > p0 {
                            let (ini, fin) = (p0 + 2., p1 - 2.);
                            if filas {
                                o.push(Orden::Rect { x: ax + centro, y: ini, w: px.max(1.), h: (fin - ini).max(0.), color: t.tenue });
                            } else {
                                o.push(Orden::Rect { x: ini, y: ay + centro, w: (fin - ini).max(0.), h: px.max(1.), color: t.tenue });
                            }
                        }
                        let Some(r) = r else { continue };
                        let (q0, q1) = (a_pantalla(eje.pos(r)), a_pantalla(eje.pos(r + 1)));
                        if q1 - q0 < 4. {
                            continue;
                        }
                        let medio = (q0 + q1) / 2.;
                        let lado = (b - 4.).min(q1 - q0 - 2.);
                        let c = if filas { [ax + centro - lado / 2., medio - lado / 2., lado, lado] } else { [medio - lado / 2., ay + centro - lado / 2., lado, lado] };
                        if !dentro(zona, c[0] + c[2] / 2., c[1] + c[3] / 2.) {
                            continue;
                        }
                        let plegada = e.plegadas(filas).contains(&r);
                        boton(o, c, if plegada { "+" } else { "−" }, BotonEsquema::Grupo(filas, r), &mut botones);
                    }
                }
                o.push(Orden::FinRecorte);
            }
        }
        self.botones_esquema = botones;
    }
}
