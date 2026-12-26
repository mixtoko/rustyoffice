//! RustyImpress commands added after the masters: the animation pane, slide show settings,
//! outline and notes page views, and media.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OpX {
    AnimationPane,
    /// Plays the effects of the shapes picked over the slide, without the show.
    SeeEffects,
    /// Chooses among all the effects for the shapes picked.
    AddEffect,
    /// The next line drawn with the mouse is the path of the shape picked.
    DrawPath,
    /// The text of the shapes picked comes paragraph by paragraph, or all at once.
    ByParagraphs(bool),
    /// Kind, direction, length and sound of the slide's transition.
    TransitionOptions,
    /// The Slide Show menu of the toolbar.
    MenuShow,
    ShowSettings,
    CustomShows,
    /// Presents the custom show at that position.
    PresentCustom(u8),
    Rehearse,
    /// Records the voice and the times, from the slide in view or from the first one.
    Record(bool),
    /// Takes away what was recorded, of all the slides or of the ones chosen.
    ClearRecorded(bool),
    /// Presents in the window, and not on the whole screen.
    InWindow,
    /// Insert > Audio or Video…
    InsertMedia,
    /// When the clip picked starts, and how it goes on.
    MediaOptions,
    /// Draws a shape of `SHAPES`, or a text box, with the mouse.
    Place(u8),
    /// Orders on objects (`objects`).
    Obj(super::objects::OpO),
    /// A button of an empty placeholder: its shape, and which one (`holder_icons`).
    Holder(u32, u8),
}
pub(super) fn help(o: OpX) -> &'static str {
    match o {
        OpX::AnimationPane => "Efectos de la diapositiva en orden",
        OpX::SeeEffects => "Ver los efectos de la forma elegida, o todos los de la diapositiva, sin presentarla",
        OpX::TransitionOptions => "Opciones de la transición",
        OpX::MenuShow => "Presentar, ensayar los tiempos y configurar la presentación",
        OpX::Obj(o) => super::objects::help(o),
        OpX::Holder(_, k) => super::holder_icons::help(k),
        _ => "",
    }
}

impl App {
    /// Text orders of these commands (for `--guion 'o:…'`).
    pub(super) fn orden_extra(&mut self, k: &str, a: &str) -> Option<Option<WindowCommand>> {
        let view = match k {
            "esquema" => Some(3),
            "pagina-notas" => Some(4),
            _ => None,
        };
        if let Some(m) = view {
            self.slides()?;
            return Some(self.impress_op(Op::Mode(m)));
        }
        let o = match k {
            "panel-animacion" => OpX::AnimationPane,
            "ver-efectos" => OpX::SeeEffects,
            "menu-presentacion" => OpX::MenuShow,
            "configurar-presentacion" => OpX::ShowSettings,
            "personalizadas" => OpX::CustomShows,
            "presentar-personalizada" => OpX::PresentCustom(a.parse().unwrap_or(0)),
            "presentar-ventana" => OpX::InWindow,
            "ensayar" => OpX::Rehearse,
            "grabar" => OpX::Record(a == "aqui"),
            "borrar-grabacion" => OpX::ClearRecorded(a == "todas"),
            "otro-efecto" => OpX::AddEffect,
            "dibujar-trayectoria" => OpX::DrawPath,
            "opciones-transicion" => OpX::TransitionOptions,
            "opciones-medio" => OpX::MediaOptions,
            // The file a chooser would give, for scripts.
            "insertar-medio" => {
                let id = self.tabs.get(self.current)?.id;
                self.slides()?;
                self.slides_media(id, PathBuf::from(a));
                return Some(None);
            }
            "comparar" => {
                self.slides()?;
                let id = self.tabs.get(self.current)?.id;
                self.start_versus(id, PathBuf::from(a));
                return Some(None);
            }
            "importar" => {
                self.slides()?;
                self.open_import(Path::new(a));
                return Some(None);
            }
            // The dialogs of a shape, and the picture that fills it.
            "linea" | "area" | "nombres" => {
                self.slides()?;
                use stroke::DrawCmd as D;
                let c = if k == "linea" { D::LineDialog } else if k == "area" { D::AreaDialog } else { D::NamesDialog };
                return Some(self.impress_op(Op::Drawing(OpD::Tool(c))));
            }
            "rellenar-imagen" => {
                self.ask_picture_fill()?;
                self.picture_fill_from(Path::new(a));
                return Some(None);
            }
            _ => OpX::Obj(self.object_order(k, a)?),
        };
        self.slides()?;
        Some(self.impress_op(Op::Extra(o)))
    }
    pub(super) fn op_extra(&mut self, o: OpX) -> Option<WindowCommand> {
        match o {
            OpX::AnimationPane => self.open_animation_pane(),
            OpX::SeeEffects => self.glance_at_picked(),
            OpX::AddEffect => self.open_add_effect(),
            OpX::DrawPath => self.draw_path(None),
            OpX::ByParagraphs(on) => {
                let ids = self.affected();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_by_paragraphs(v.current, &ids, on));
            }
            OpX::TransitionOptions => self.open_transition_options(),
            OpX::MediaOptions => self.open_media_options(),
            OpX::MenuShow => self.menu_show(),
            OpX::ShowSettings => self.open_show_settings(),
            OpX::CustomShows => self.open_custom_shows(),
            OpX::PresentCustom(k) => return self.present_custom(k as usize),
            OpX::Rehearse => return self.start_rehearsal(),
            OpX::Record(here) => return self.start_recording(here),
            OpX::ClearRecorded(all) => self.clear_recording(all),
            OpX::InWindow => return self.present_in_window(),
            OpX::Obj(o) => return self.object_op(o),
            OpX::Holder(id, k) => return self.fill_holder(id, k),
            OpX::Place(k) => return self.start_placing(place_shape::Shape::Basic(k)),
            OpX::InsertMedia => {
                self.slides()?.extra.sound = None;
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                return Some(WindowCommand::Media(self.tabs.get(self.current)?.id));
            }
        }
        None
    }
}
