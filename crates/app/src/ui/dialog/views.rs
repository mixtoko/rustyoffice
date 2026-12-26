//! The custom views of a workbook: how it is seen, with a name.
use super::form::{nothing_in, Form, Item};
use super::*;

const LIST: u8 = 1;
const SHOW: u8 = 2;
const REMOVE: u8 = 3;
const NAME: u8 = 4;
const HIDDEN: u8 = 5;
const SAVE: u8 = 6;

fn shown(names: &[String]) -> Vec<String> {
    names.iter().map(|n| crate::lang::own(n)).collect()
}

impl App {
    fn view_names(&mut self) -> Vec<String> {
        let e = self.tabs.get_mut(self.current).and_then(|p| p.editor.as_mut());
        e.map_or(vec![], |e| e.custom_views().into_iter().map(|v| v.name).collect())
    }
    fn show_custom_view(&mut self, k: usize) -> Result<(), String> {
        let shown = self.dialog_edit(|e, v| {
            v.workbook.active = v.idx;
            e.show_view(&mut v.workbook, k)
        })?;
        let Some(v) = self.sheet_view() else { return Ok(()) };
        for (i, l) in shown.looks.iter().enumerate() {
            if let Some(l) = l {
                v.put_look(i, l);
            }
        }
        // The one in front may have been hidden.
        let visible = |i: &usize| v.workbook.sheets.get(*i).is_some_and(|h| !h.hidden);
        let to = shown.active.or(Some(v.idx)).filter(visible).or_else(|| (0..v.workbook.sheets.len()).find(visible));
        if let Some(i) = to {
            v.go_to_sheet(i);
        }
        match shown.locked {
            0 => Ok(()),
            _ => Err("Las hojas protegidas se quedan como estaban".into()),
        }
    }
    pub(in super::super) fn open_custom_views(&mut self) {
        if self.sheet_view().is_none() {
            return;
        }
        let names = self.view_names();
        let items = vec![
            Item::List(LIST, 6, shown(&names), 0),
            Item::Buttons(vec![(SHOW, "Mostrar"), (REMOVE, "Eliminar")]),
            Item::Note("Una vista guarda en el archivo cómo se ve el libro ahora: el zoom, el sitio, lo inmovilizado y la hoja abierta."),
            Item::Text(NAME, "Nombre", 260., ""),
            Item::Check(HIDDEN, "Filas y columnas ocultas, y filtros", true),
            Item::Buttons(vec![(SAVE, "Guardar la vista")]),
        ];
        let mut f = Form::new("Vistas personalizadas", items, Box::new(|_, _| Ok(())));
        f.button = None;
        f.width = 520.;
        f.idle = |items, id| matches!(id, SHOW | REMOVE) && nothing_in(items, LIST);
        f.enter = |d| match d.focus {
            NAME if d.text(NAME).trim().is_empty() => None,
            // The arrows bring one of the list to the field: that one is to be seen.
            NAME => Some(if d.typed_in(&[NAME]) { SAVE } else { SHOW }),
            LIST => Some(SHOW),
            _ => None,
        };
        f.press = Box::new(move |app, d, items, id| {
            let mut k = items.iter().find_map(|x| if let Item::List(LIST, _, _, k) = x { Some(*k) } else { None }).unwrap_or(0);
            let hidden = items.iter().any(|x| matches!(x, Item::Check(HIDDEN, _, true)));
            match id {
                LIST => {
                    if let Some(n) = app.view_names().get(k) {
                        d.set(NAME, n);
                        d.kept();
                    }
                    return Ok(());
                }
                SHOW => {
                    // What it shows is under the dialog.
                    app.show_custom_view(k)?;
                    d.close = true;
                    return Ok(());
                }
                REMOVE => app.dialog_edit(|e, v| e.remove_view(&mut v.workbook, k))?,
                SAVE => {
                    let name = d.text(NAME).trim().to_string();
                    app.dialog_edit(|e, v| {
                        let looks = v.looks();
                        e.save_view(&mut v.workbook, &name, hidden, v.idx, &looks)
                    })?;
                    k = app.view_names().iter().position(|n| n.to_lowercase() == name.to_lowercase()).unwrap_or(0);
                    d.set(NAME, "");
                    d.kept();
                }
                _ => return Ok(()),
            }
            let n = app.view_names();
            k = k.min(n.len().saturating_sub(1));
            items[0] = Item::List(LIST, 6, shown(&n), k);
            Ok(())
        });
        self.open_form(f, vec![(NAME, String::new())]);
    }
}
