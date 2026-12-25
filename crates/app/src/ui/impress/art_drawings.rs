//! The drawings that come with the program, made for it: a few plain pictures, as SVG of
//! 100 by 100, that go to the page as shapes to be changed.

/// Names of the groups, in the order of `DRAWINGS`.
pub(super) const GROUPS: [&str; 4] = ["Señales", "Personas y lugares", "Oficina", "Informática"];

/// Group, name and shapes.
pub(super) const DRAWINGS: [(u8, &str, &str); 24] = [
    (0, "Correcto", r##"<circle cx="50" cy="50" r="46" fill="#2E9E5B"/><path d="M27 52L43 68L74 34" fill="none" stroke="#fff" stroke-width="11" stroke-linecap="round" stroke-linejoin="round"/>"##),
    (0, "Incorrecto", r##"<circle cx="50" cy="50" r="46" fill="#D13B3B"/><path d="M33 33L67 67" fill="none" stroke="#fff" stroke-width="11" stroke-linecap="round"/><path d="M67 33L33 67" fill="none" stroke="#fff" stroke-width="11" stroke-linecap="round"/>"##),
    (0, "Aviso", r##"<path d="M50 8L96 90H4Z" fill="#F4B92E" stroke="#F4B92E" stroke-width="7" stroke-linejoin="round"/><path d="M50 36V62" fill="none" stroke="#3A3A3A" stroke-width="9" stroke-linecap="round"/><circle cx="50" cy="77" r="5.5" fill="#3A3A3A"/>"##),
    (0, "Prohibido", r##"<circle cx="50" cy="50" r="40" fill="#fff" stroke="#D13B3B" stroke-width="11"/><path d="M22 22L78 78" fill="none" stroke="#D13B3B" stroke-width="11"/>"##),
    (0, "Información", r##"<circle cx="50" cy="50" r="46" fill="#2F74C0"/><circle cx="50" cy="28" r="6.5" fill="#fff"/><path d="M50 46V74" fill="none" stroke="#fff" stroke-width="11" stroke-linecap="round"/>"##),
    (0, "Idea", r##"<path d="M50 6C31 6 18 20 18 37C18 49 26 56 32 64C35 68 36 71 36 74H64C64 71 65 68 68 64C74 56 82 49 82 37C82 20 69 6 50 6Z" fill="#F7CB45"/><rect x="37" y="78" width="26" height="6" rx="3" fill="#7A828C"/><rect x="40" y="88" width="20" height="6" rx="3" fill="#7A828C"/>"##),
    (1, "Persona", r##"<circle cx="50" cy="28" r="20" fill="#F0B98D"/><path d="M12 94C12 70 28 56 50 56C72 56 88 70 88 94Z" fill="#2F74C0"/>"##),
    (1, "Grupo de personas", r##"<circle cx="24" cy="34" r="13" fill="#D99A6C"/><path d="M2 84C2 66 10 53 24 53C38 53 46 66 46 84Z" fill="#7A828C"/><circle cx="76" cy="34" r="13" fill="#D99A6C"/><path d="M54 84C54 66 62 53 76 53C90 53 98 66 98 84Z" fill="#7A828C"/><circle cx="50" cy="34" r="16" fill="#F0B98D"/><path d="M22 94C22 72 32 57 50 57C68 57 78 72 78 94Z" fill="#2F74C0"/>"##),
    (1, "Casa", r##"<rect x="18" y="44" width="64" height="48" fill="#F3E3C6"/><path d="M50 8L94 48H6Z" fill="#C0533F"/><rect x="42" y="62" width="17" height="30" fill="#7B5236"/><rect x="24" y="56" width="13" height="13" fill="#8CC4E8"/><rect x="65" y="56" width="13" height="13" fill="#8CC4E8"/>"##),
    (1, "Árbol", r##"<rect x="44" y="60" width="12" height="36" fill="#7B5236"/><circle cx="32" cy="48" r="20" fill="#3C8F4E"/><circle cx="68" cy="48" r="20" fill="#3C8F4E"/><circle cx="50" cy="29" r="25" fill="#4FAE62"/>"##),
    (1, "Sol", r##"<path d="M50 3V17M50 83V97M3 50H17M83 50H97M17 17L27 27M73 73L83 83M17 83L27 73M73 27L83 17" fill="none" stroke="#F4A52E" stroke-width="7" stroke-linecap="round"/><circle cx="50" cy="50" r="24" fill="#F7CB45"/>"##),
    (1, "Coche", r##"<path d="M20 46L30 25C31 22 33 21 36 21H64C67 21 69 22 70 25L80 46Z" fill="#8CC4E8"/><rect x="5" y="44" width="90" height="28" rx="9" fill="#D13B3B"/><circle cx="26" cy="73" r="11" fill="#3A3A3A"/><circle cx="26" cy="73" r="4.5" fill="#C9CED4"/><circle cx="74" cy="73" r="11" fill="#3A3A3A"/><circle cx="74" cy="73" r="4.5" fill="#C9CED4"/>"##),
    (2, "Documento", r##"<path d="M18 5H60L82 27V95H18Z" fill="#F7F9FB" stroke="#7A828C" stroke-width="4" stroke-linejoin="round"/><path d="M60 5V27H82Z" fill="#C9CED4" stroke="#7A828C" stroke-width="4" stroke-linejoin="round"/><path d="M31 45H69M31 59H69M31 73H56" fill="none" stroke="#2F74C0" stroke-width="5" stroke-linecap="round"/>"##),
    (2, "Carpeta", r##"<path d="M6 24C6 20 8 18 12 18H36L45 28H88C92 28 94 30 94 34V80H6Z" fill="#D99A2B"/><path d="M6 40H94V78C94 82 92 84 88 84H12C8 84 6 82 6 78Z" fill="#F4B92E"/>"##),
    (2, "Sobre", r##"<rect x="5" y="20" width="90" height="60" rx="5" fill="#EAF1F8" stroke="#2F74C0" stroke-width="5"/><path d="M8 25L50 57L92 25" fill="none" stroke="#2F74C0" stroke-width="5" stroke-linejoin="round"/>"##),
    (2, "Calendario", r##"<rect x="8" y="16" width="84" height="76" rx="6" fill="#F7F9FB" stroke="#7A828C" stroke-width="4"/><path d="M8 38V22C8 18 10 16 14 16H86C90 16 92 18 92 22V38Z" fill="#D13B3B"/><path d="M29 7V24M71 7V24" fill="none" stroke="#3A3A3A" stroke-width="7" stroke-linecap="round"/><rect x="20" y="48" width="14" height="12" fill="#C9CED4"/><rect x="43" y="48" width="14" height="12" fill="#C9CED4"/><rect x="66" y="48" width="14" height="12" fill="#C9CED4"/><rect x="20" y="69" width="14" height="12" fill="#C9CED4"/><rect x="43" y="69" width="14" height="12" fill="#2F74C0"/>"##),
    (2, "Reloj", r##"<circle cx="50" cy="50" r="42" fill="#F7F9FB" stroke="#35506B" stroke-width="8"/><path d="M50 25V50L67 60" fill="none" stroke="#35506B" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>"##),
    (2, "Gráfico de barras", r##"<rect x="17" y="56" width="16" height="32" fill="#2F74C0"/><rect x="42" y="38" width="16" height="50" fill="#F4A52E"/><rect x="67" y="17" width="16" height="71" fill="#2E9E5B"/><path d="M7 7V91H94" fill="none" stroke="#3A3A3A" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>"##),
    (3, "Ordenador", r##"<path d="M42 70H58L62 88H38Z" fill="#7A828C"/><rect x="28" y="86" width="44" height="7" rx="3" fill="#7A828C"/><rect x="4" y="10" width="92" height="62" rx="6" fill="#35506B"/><rect x="11" y="17" width="78" height="48" fill="#8CC4E8"/>"##),
    (3, "Portátil", r##"<rect x="16" y="18" width="68" height="50" rx="5" fill="#35506B"/><rect x="23" y="25" width="54" height="36" fill="#8CC4E8"/><path d="M12 70H88L97 82H3Z" fill="#7A828C"/>"##),
    (3, "Móvil", r##"<rect x="26" y="4" width="48" height="92" rx="9" fill="#35506B"/><rect x="32" y="15" width="36" height="64" fill="#8CC4E8"/><circle cx="50" cy="87.5" r="4" fill="#C9CED4"/>"##),
    (3, "Servidor", r##"<rect x="12" y="8" width="76" height="24" rx="4" fill="#35506B"/><rect x="12" y="38" width="76" height="24" rx="4" fill="#35506B"/><rect x="12" y="68" width="76" height="24" rx="4" fill="#35506B"/><circle cx="24" cy="20" r="4" fill="#4FAE62"/><circle cx="24" cy="50" r="4" fill="#4FAE62"/><circle cx="24" cy="80" r="4" fill="#F4A52E"/><path d="M52 20H78M52 50H78M52 80H78" fill="none" stroke="#C9CED4" stroke-width="4" stroke-linecap="round"/>"##),
    (3, "Base de datos", r##"<path d="M12 20V80C12 88 29 95 50 95C71 95 88 88 88 80V20Z" fill="#2F74C0"/><path d="M12 40C12 48 29 55 50 55C71 55 88 48 88 40M12 60C12 68 29 75 50 75C71 75 88 68 88 60" fill="none" stroke="#fff" stroke-width="4"/><ellipse cx="50" cy="20" rx="38" ry="14" fill="#8CC4E8"/>"##),
    (3, "Nube", r##"<path d="M26 80C12 80 3 71 3 59C3 48 11 39 22 38C25 24 36 16 49 16C63 16 74 25 77 38C89 39 97 48 97 59C97 71 88 80 75 80Z" fill="#8CC4E8" stroke="#2F74C0" stroke-width="5" stroke-linejoin="round"/>"##),
];

/// One of them, as a file.
pub(super) fn svg(k: usize) -> Vec<u8> {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 100 100">{}</svg>"#, DRAWINGS[k.min(DRAWINGS.len() - 1)].2).into_bytes()
}
