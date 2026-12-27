//! The icons of the ribbon, each a short string of strokes on a grid of 16 by 16 that is drawn at
//! any size. A letter says what is drawn and numbers where:
//!
//! `m` a line through points, `a` the same in the accent colour, `w` thin and pale, `l` thick;
//! `p` a filled polygon, `q` in the accent colour; `r` the frame of a box (x y w h), `z` one with
//! paper inside, `y` that with the accent; `f` a full box, `g` in the accent colour, `k` in the
//! colour the button gives; `o` a circle (x y radius), `i` in the accent colour, `e` full, `d`
//! full in the accent colour; `t` a letter (x y size letter), `u` in the accent colour.
use super::*;
use render::Dash;

pub(in crate::ui) type Icon = &'static str;

pub(in crate::ui) const SAVE: Icon = "m 2 2 11.5 2 14 4.5 14 14 2 14 2 2 g 5 2 6 4 r 4.5 8.5 7 5.5";
pub(in crate::ui) const SAVE_AS: Icon = "m 8.5 12 1.5 12 1.5 1.5 10 1.5 12.5 4 12.5 6 g 4 1.5 5 3.5 m 4 12 4 7.5 8.5 7.5 l 14.5 8 10 13.5 q 9.7 12.7 10.8 13.8 9 14.8";
pub(in crate::ui) const OPEN: Icon = "m 1.5 13 1.5 2.5 6 2.5 7.5 4.5 12.5 4.5 12.5 7 a 1.5 13.3 4 7 15 7 12.5 13.3 1.5 13.3";
pub(in crate::ui) const PDF: Icon = "m 11.5 6 11.5 4.5 8.5 1.5 2 1.5 2 14.5 6 14.5 m 8.5 1.5 8.5 4.5 11.5 4.5 a 12 7.5 12 14.5 a 9.5 12 12 14.5 14.5 12";
pub(in crate::ui) const UNDO: Icon = "m 5.5 2 2 5.5 5.5 9 m 2 5.5 10 5.5 13 7 14 9.7 13 12.4 10 14 6.5 14";
pub(in crate::ui) const CHECK: Icon = "l 3 8.3 6.5 12 13 4.3";
pub(in crate::ui) const REDO: Icon = "m 10.5 2 14 5.5 10.5 9 m 14 5.5 6 5.5 3 7 2 9.7 3 12.4 6 14 9.5 14";
pub(in crate::ui) const PASTE: Icon = "r 2 3 9.5 11 f 4.5 1.5 4.5 2.8 y 7 6.5 7 8.5 a 8.7 9 12.3 9 a 8.7 11 12.3 11 a 8.7 13 11 13";
pub(in crate::ui) const CUT: Icon = "m 5 1 10 10.5 m 11 1 6 10.5 i 4.5 12.7 2.1 i 11.5 12.7 2.1";
pub(in crate::ui) const COPY: Icon = "z 2 1.5 8.5 10 y 5.5 4.5 8.5 10 a 7.5 8 12 8 a 7.5 11 12 11";
pub(in crate::ui) const BRUSH: Icon = "l 14 1 9.5 6.5 l 5.5 5 11.5 10 q 4.5 6.2 10.2 11 5 15.5 0 12";
pub(in crate::ui) const BIGGER: Icon = "t 6 8.5 14 A q 10.7 5 15.3 5 13 1.5";
pub(in crate::ui) const SMALLER: Icon = "t 6 9.5 11 A q 10.7 2 15.3 2 13 5.5";
pub(in crate::ui) const CASES: Icon = "t 5 7.5 13 A u 12.2 8.7 12 a";
pub(in crate::ui) const CLEAR: Icon = "t 6 6.5 13 A q 8.5 11.7 11.7 8.5 15.5 12 12.3 15.2 m 2 14.7 9 14.7";
pub(in crate::ui) const STRIKE: Icon = "t 5 7.5 13 a t 11 7.5 13 b a 1 8.8 15 8.8";
pub(in crate::ui) const SUB: Icon = "t 5.5 7 13 x u 12.7 12 8.5 2";
pub(in crate::ui) const SUPER: Icon = "t 5.5 9 13 x u 12.7 4 8.5 2";
pub(in crate::ui) const LETTER: Icon = "t 8 6 13 A k 1 12.7 14 2.8";
pub(in crate::ui) const DROPPER: Icon = "l 2 14 3 10.8 8.6 5.2 10.8 7.4 5.2 13 2 14 l 7.6 3.6 12.4 8.4 p 9.8 4.4 12 1.8 14.2 4 11.6 6.2";
pub(in crate::ui) const BUCKET: Icon = "p 2.5 6.7 8 1.3 13.5 6.7 8 11.4 p 14 7 15.8 10.7 12.8 10.7 k 1 12.7 14 2.8";
pub(in crate::ui) const PENCIL: Icon = "p 3.5 8 10.5 1 13 3.5 6 10.5 2.7 11.3 k 1 12.7 14 2.8";
pub(in crate::ui) const BULLETS: Icon = "g 1 2 2.6 2.6 g 1 6.7 2.6 2.6 g 1 11.4 2.6 2.6 m 6 3.3 15 3.3 m 6 8 15 8 m 6 12.7 15 12.7";
pub(in crate::ui) const NUMBERS: Icon = "u 2.3 3 7.5 1 u 2.3 8 7.5 2 u 2.3 13 7.5 3 m 6 3.3 15 3.3 m 6 8 15 8 m 6 12.7 15 12.7";
pub(in crate::ui) const LEVELS: Icon = "u 2 3 7 1 m 4.5 3.3 15 3.3 u 5 7.7 7.5 a m 7.7 8 15 8 u 8.3 12.7 7 i m 10.5 12.7 15 12.7";
pub(in crate::ui) const LESS: Icon = "m 1 2 15 2 m 8 6 15 6 m 8 10 15 10 m 1 14 15 14 q 5 5 1 8 5 11";
pub(in crate::ui) const MORE: Icon = "m 1 2 15 2 m 8 6 15 6 m 8 10 15 10 m 1 14 15 14 q 1 5 5 8 1 11";
pub(in crate::ui) const SORT: Icon = "t 4 3.8 8.5 A t 4 12 8.5 Z a 11.7 2 11.7 14 a 9.2 11.3 11.7 14 14.2 11.3";
pub(in crate::ui) const MARKS: Icon = "m 8 14.5 8 2 m 11 14.5 11 2 m 13 2 7 2 p 8 2 5.5 2 3.5 3.5 3 5.3 3.5 7 5.5 8.5 8 8.5";
pub(in crate::ui) const JOIN_LINES: Icon = "m 1 2 9 2 m 1 7 6 7 m 1 13.5 15 13.5 a 12 2 14 2 14 7 9 7 q 10.8 4.6 8 7 10.8 9.4";
pub(in crate::ui) const LEFT: Icon = "m 1 2 15 2 m 1 6 10 6 m 1 10 15 10 m 1 14 8 14";
pub(in crate::ui) const CENTER: Icon = "m 1 2 15 2 m 4 6 12 6 m 1 10 15 10 m 5 14 11 14";
pub(in crate::ui) const RIGHT: Icon = "m 1 2 15 2 m 6 6 15 6 m 1 10 15 10 m 8 14 15 14";
pub(in crate::ui) const JUSTIFY: Icon = "m 1 2 15 2 m 1 6 15 6 m 1 10 15 10 m 1 14 15 14";
pub(in crate::ui) const SPACING: Icon = "m 7.5 3 15 3 m 7.5 8 15 8 m 7.5 13 15 13 a 3.5 2 3.5 14 a 1.3 4.5 3.5 2 5.7 4.5 a 1.3 11.5 3.5 14 5.7 11.5";
pub(in crate::ui) const REFER: Icon = "z 1.5 1.5 8 10 w 3.5 4.5 7.5 4.5 w 3.5 7 7.5 7 a 6 12 6 14 13 14 13 7.5 a 11 9.5 13 7.3 15 9.5";
pub(in crate::ui) const PAGE_NUMBER: Icon = "z 2.5 1.5 11 13 u 8 8.3 9 1 w 5 12 11 12";
pub(in crate::ui) const HUNDRED: Icon = "z 2 1.5 12 13 u 8 8 6.5 100";
pub(in crate::ui) const FIT_WIDTH: Icon = "z 1.5 1.5 13 13 a 3.5 8 12.5 8 a 5.3 6.2 3.5 8 5.3 9.8 a 10.7 6.2 12.5 8 10.7 9.8";
pub(in crate::ui) const TABS: Icon = "m 1 13.5 15 13.5 a 4 3 4 10 9 10 a 7 8 9 10 7 12 m 12 3 12 10";
pub(in crate::ui) const TO_RIGHT: Icon = "m 7 10.5 7 1 m 10 10.5 10 1 m 12 1 6 1 p 7 1 4.5 1.5 3.5 3.5 4.5 5.5 7 6 a 2 13.5 13.5 13.5 a 11.3 11.5 13.5 13.5 11.3 15.5";
pub(in crate::ui) const TO_LEFT: Icon = "m 7 10.5 7 1 m 10 10.5 10 1 m 12 1 6 1 p 7 1 4.5 1.5 3.5 3.5 4.5 5.5 7 6 a 14 13.5 2.5 13.5 a 4.7 11.5 2.5 13.5 4.7 15.5";
pub(in crate::ui) const STYLES: Icon = "t 5 5.5 12 A u 11 10 13 A";
pub(in crate::ui) const FIND: Icon = "i 6.5 6.5 4.7 l 10 10 14.5 14.5";
pub(in crate::ui) const REPLACE: Icon = "t 3.7 3.7 10 a u 12.3 11.7 10 b a 8 3.5 12.5 3.5 12.5 6.8 a 10.8 5.2 12.5 7 14.2 5.2 m 8 12.5 3.5 12.5 3.5 9.2 m 1.8 10.8 3.5 9 5.2 10.8";
pub(in crate::ui) const POINTER: Icon = "p 3.5 1.5 12.5 9.5 8.5 10 10.7 14.4 8.8 15.3 6.6 10.9 3.5 13.7";
pub(in crate::ui) const TOP: Icon = "a 1 2 15 2 m 4 6 12 6 m 4 10 12 10";
pub(in crate::ui) const MIDDLE: Icon = "a 1 8 15 8 m 4 4 12 4 m 4 12 12 12";
pub(in crate::ui) const BOTTOM: Icon = "a 1 14 15 14 m 4 6 12 6 m 4 10 12 10";
pub(in crate::ui) const WRAP: Icon = "m 1.5 3 14.5 3 m 1.5 8 12 8 14 9.2 14 11.8 12 13 8 13 a 10 11 8 13 10 15 m 1.5 13 4.5 13";
pub(in crate::ui) const MERGE: Icon = "r 1 3 14 10 a 2.7 8 6.5 8 a 4.8 6.2 6.5 8 4.8 9.8 a 13.3 8 9.5 8 a 11.2 6.2 9.5 8 11.2 9.8";
pub(in crate::ui) const SLANTED: Icon = "t 4.5 11 9 a t 9.5 6 9 b a 5 15 15 5 a 11.3 5 15 5 15 8.7";
pub(in crate::ui) const BORDERS: Icon = "r 1.5 1.5 13 13 w 8 2 8 14 w 2 8 14 8";
pub(in crate::ui) const CONDITION: Icon = "z 1.5 1.5 13 13 g 2.3 2.3 7 3 g 2.3 6.5 10.5 3 g 2.3 10.7 4.5 3 w 2 5.9 14 5.9 w 2 10.1 14 10.1";
pub(in crate::ui) const TABLE: Icon = "z 1.5 2 13 12 g 1.5 2 13 3.5 w 6 5.5 6 13.6 w 10.3 5.5 10.3 13.6 w 2 8.3 14 8.3 w 2 11.1 14 11.1";
pub(in crate::ui) const CELL_STYLE: Icon = "z 1.5 1.5 10 5.5 y 4.5 8.5 10 6 g 5.7 10 3 3 m 3 4.2 10 4.2 a 10 11.5 13 11.5";
pub(in crate::ui) const CELLS_IN: Icon = "z 1.5 1.5 9.5 9.5 w 6.2 2 6.2 10.6 w 2 6.2 10.6 6.2 a 12.3 9.3 12.3 15.3 a 9.3 12.3 15.3 12.3";
pub(in crate::ui) const CELLS_OUT: Icon = "z 1.5 1.5 9.5 9.5 w 6.2 2 6.2 10.6 w 2 6.2 10.6 6.2 a 10 10 14.6 14.6 a 14.6 10 10 14.6";
pub(in crate::ui) const CELLS_SIZE: Icon = "z 3.5 6 11 8.5 w 9 6.4 9 14 w 4 10.2 14 10.2 a 3.5 2.7 14.5 2.7 a 5.3 1 3.5 2.7 5.3 4.4 a 12.7 1 14.5 2.7 12.7 4.4";
pub(in crate::ui) const SUM: Icon = "m 13 4.5 13 2 3 2 8.7 8 3 14 13 14 13 11.5";
pub(in crate::ui) const FILL_DOWN: Icon = "z 3 1.5 10 13 g 3 1.5 10 3.5 a 8 6.5 8 12.5 a 5.5 10 8 12.5 10.5 10";
pub(in crate::ui) const ERASER: Icon = "p 1.5 10 5 6.5 9.5 11 6 14.5 q 5.7 5.8 10 1.5 14.5 6 10.2 10.3 m 7 14.7 15 14.7";
pub(in crate::ui) const FUNNEL: Icon = "t 3.7 3.7 8 A t 3.7 12 8 Z q 7.7 3 15.5 3 12.7 7 12.7 13.5 10.6 11.8 10.6 7";
pub(in crate::ui) const NEW_SLIDE: Icon = "z 1 5 11.5 8.5 m 3 7.7 10 7.7 m 3 10.5 8 10.5 a 13 .8 13 6 a 10.4 3.4 15.6 3.4";
pub(in crate::ui) const LAYOUT: Icon = "z 1 2.5 14 11 g 3 4.5 10 2 r 3 8.3 4.3 3.2 r 8.7 8.3 4.3 3.2";
pub(in crate::ui) const SECTION: Icon = "g 1 1.5 14 3 r 4 6.5 8 3 r 4 11.5 8 3";
pub(in crate::ui) const SHAPES: Icon = "i 5.5 5.5 4.2 z 6.5 6.5 8 8";
pub(in crate::ui) const ARRANGE: Icon = "z 6.5 6.5 8 8 g 1.5 1.5 8 8";
pub(in crate::ui) const ALIGN: Icon = "m 1.7 1 1.7 15 g 3.5 3 11 3.5 r 3.5 9.3 7 3.5";
pub(in crate::ui) const GROUP: Icon = "w 2 2 14 2 14 14 2 14 2 2 f 1 1 2 2 f 13 1 2 2 f 1 13 2 2 f 13 13 2 2 z 4 4 5.5 5.5 y 7 7 5 5";
pub(in crate::ui) const TURN: Icon = "m 3.5 5 5.5 3 8.5 2.5 11.5 3.8 13.3 6.5 13.3 9.5 11.5 12.2 8.5 13.5 5.5 13 a 3 1.2 3.3 5.2 7.2 5";
pub(in crate::ui) const PLACE: Icon = "z 4.5 4.5 7 7 a 8 .5 8 3 a 8 13 8 15.5 a .5 8 3 8 a 13 8 15.5 8";
pub(in crate::ui) const WIDTHS: Icon = "f 1 2 14 1 f 1 6 14 2 f 1 11 14 3.5";
pub(in crate::ui) const DASHES: Icon = "m 1 3 15 3 m 1 8 4 8 m 6.5 8 9.5 8 m 12 8 15 8 f 1 12.3 1.6 1.6 f 4.4 12.3 1.6 1.6 f 7.8 12.3 1.6 1.6 f 11.2 12.3 1.6 1.6";
pub(in crate::ui) const HEADS: Icon = "m 1 8 13 8 a 9.5 3.5 14.5 8 9.5 12.5";
pub(in crate::ui) const LINE: Icon = "m 2 14 14 2";
pub(in crate::ui) const ARROW: Icon = "m 2 14 12 4 q 14.7 1.3 13.3 7.2 8.8 2.7";
pub(in crate::ui) const CONNECTOR: Icon = "m 3 3 3 8 13 8 13 13 g 1.3 1 3.4 3.4 g 11.3 11.6 3.4 3.4";
pub(in crate::ui) const FREEHAND: Icon = "a 1.5 11 3.5 6 6 5 7.5 8 7 12 9 13 12 9 14.5 4";
pub(in crate::ui) const BOX: Icon = "z 1.5 3 13 10";
pub(in crate::ui) const CIRCLE: Icon = "o 8 8 6.3";
pub(in crate::ui) const TEXT_BOX: Icon = "z 1.5 2.5 13 11 u 8 7.5 11 A";
pub(in crate::ui) const MEASURE: Icon = "m 1.7 3 1.7 13 m 14.3 3 14.3 13 a 2 8 14 8 a 4.5 5.8 2.2 8 4.5 10.2 a 11.5 5.8 13.8 8 11.5 10.2";
pub(in crate::ui) const CURVE: Icon = "a 2 13 2.5 8 5 4.5 8 4 11 5 13.5 3 f 1 12 2.6 2.6 f 12.3 1.7 2.6 2.6";
pub(in crate::ui) const PICTURE: Icon = "z 1 2.5 14 11 d 4.8 6 1.4 p 2 12.8 6.5 7.8 9 10.3 11 8.5 14 12.8";
pub(in crate::ui) const DOTS: Icon = "e 3 8 1.5 e 8 8 1.5 e 13 8 1.5";
pub(in crate::ui) const UP: Icon = "m 3.5 10.5 8 6 12.5 10.5";
pub(in crate::ui) const DOWN: Icon = "m 3.5 6 8 10.5 12.5 6";
pub(in crate::ui) const CORNER: Icon = "m 3 9 3 3 9 3 m 7 7 13 13 p 13.8 13.8 13.8 8.5 8.5 13.8";

// Pages and breaks.
pub(in crate::ui) const PAGE: Icon = "r 3 1.5 10 13 m 5 4.5 11 4.5 m 5 7.5 11 7.5 m 5 10.5 9 10.5";
pub(in crate::ui) const BLANK: Icon = "z 3 1.5 10 13";
pub(in crate::ui) const COVER: Icon = "z 3 1.5 10 13 g 3 1.5 10 5.5 m 5.5 9.5 10.5 9.5 m 6.5 11.7 9.5 11.7";
pub(in crate::ui) const BREAK: Icon = "m 3 1 3 5.5 13 5.5 13 1 m 3 15 3 10.5 13 10.5 13 15 a 1 8 3.4 8 a 5.6 8 7.4 8 a 9 8 10.8 8 a 12.8 8 15 8";
pub(in crate::ui) const PAGE_SETUP: Icon = "z 3 1.5 10 13 a 5.3 1.8 5.3 14.2 a 3.3 4 12.7 4";
pub(in crate::ui) const COLUMNS: Icon = "z 2 1.5 12 13 m 4 5 7 5 m 4 7.5 7 7.5 m 4 10 7 10 m 9 5 12 5 m 9 7.5 12 7.5 m 9 10 12 10";
pub(in crate::ui) const LINE_NUMBERS: Icon = "u 2 3 7 1 u 2 8 7 2 u 2 13 7 3 w 4.3 1 4.3 15 m 6.5 3 15 3 m 6.5 8 15 8 m 6.5 13 15 13";
pub(in crate::ui) const HYPHEN: Icon = "t 3.5 7 11 a t 12.5 7 11 b a 6.3 7 9.7 7 m 1 13.5 15 13.5";
pub(in crate::ui) const WATERMARK: Icon = "z 3 1.5 10 13 a 5 11.5 11 5.5 a 5 8.5 8.5 5";
pub(in crate::ui) const PAGE_COLOR: Icon = "k 3 1.5 10 13 r 3 1.5 10 13 q 9 8 14.5 13.5 12.8 15.2 7.5 9.7";
pub(in crate::ui) const COLORS: Icon = "i 8 8 6.3 e 5.3 6 1.3 d 9.5 4.8 1.3 e 11.5 8.2 1.3 d 6 10.8 1.3";
pub(in crate::ui) const FRAME: Icon = "r 3 1.5 10 13 a 5 3.5 11 3.5 11 12.5 5 12.5 5 3.5";
pub(in crate::ui) const TURN_PAGE: Icon = "r 1.5 6.5 13 8 a 5 4 6 2.2 8.5 1.8 11 3.5 a 11.3 .8 11 3.7 8.2 3.5";

// Things to insert.
pub(in crate::ui) const CHART: Icon = "m 1.5 1.5 1.5 14.5 14.5 14.5 g 4 8 2.4 5 f 7.7 4 2.4 9 g 11.4 6 2.4 7";
pub(in crate::ui) const ADVISED: Icon = "m 1.5 1.5 1.5 14.5 14.5 14.5 g 4 9.5 2.4 3.5 f 7.7 7.5 2.4 5.5 g 11.4 9 2.4 4 a 11 1 11 6 a 8.5 3.5 13.5 3.5";
pub(in crate::ui) const DIAGRAM: Icon = "z 5.5 1.5 5 3.6 y 1 10.5 5 3.6 y 10 10.5 5 3.6 m 8 5.1 8 8 m 3.5 10.5 3.5 8 12.5 8 12.5 10.5";
pub(in crate::ui) const LINK: Icon = "m 7 5 9.2 2.8 11 2 13 3 14 5 13.2 6.8 11 9 m 9 11 6.8 13.2 5 14 3 13 2 11 2.8 9.2 5 7 a 5.8 10.2 10.2 5.8";
pub(in crate::ui) const BOOKMARK: Icon = "q 4 1.5 12 1.5 12 14.5 8 11 4 14.5";
pub(in crate::ui) const COMMENT: Icon = "z 1.5 2 13 9 p 4 11 8 11 4 15 a 4 5 12 5 a 4 8 9 8";
pub(in crate::ui) const COMMENTS: Icon = "z 1 1.5 10 7 p 3 8.5 6 8.5 3 11.5 y 6 6 9 6 q 10 12 13 12 13 15";
pub(in crate::ui) const HEADER: Icon = "z 3 1.5 10 13 g 4.7 3.2 6.6 2.4 w 5 8 11 8 w 5 10.5 11 10.5";
pub(in crate::ui) const FOOTER: Icon = "z 3 1.5 10 13 g 4.7 10.4 6.6 2.4 w 5 4.5 11 4.5 w 5 7 11 7";
pub(in crate::ui) const FIELD: Icon = "r 1 4.5 14 7 u 5 8 9 1 m 8.5 6 8.5 10 a 11 8 13 8";
pub(in crate::ui) const FONTWORK: Icon = "t 6.5 8 16 A a 11 4.5 14.5 8 11 11.5";
pub(in crate::ui) const DROP_CAP: Icon = "u 4.5 5.5 14 A m 9.5 2.5 15 2.5 m 9.5 6 15 6 m 1 10.5 15 10.5 m 1 14 15 14";
pub(in crate::ui) const RUBY: Icon = "u 8 9.5 11 A m 3 2.5 5 2.5 m 7 2.5 9 2.5 m 11 2.5 13 2.5";
pub(in crate::ui) const SIGN: Icon = "m 1 13.5 15 13.5 a 2 11 4 6 6 5 6 8 4.5 11 7 9 9 8 9.5 10.5 12 9 14 9.5 m 1.5 3 4 5.5 m 4 3 1.5 5.5";
pub(in crate::ui) const OBJECT: Icon = "z 1.5 1.5 9 11 y 6 7 8.5 7.5 a 8 10 12.5 10";
pub(in crate::ui) const DOCUMENT_IN: Icon = "r 2 1.5 9 12 m 4 4.5 9 4.5 m 4 7 7 7 a 15 11 8 11 a 10.4 8.6 8 11 10.4 13.4";
pub(in crate::ui) const AUTOTEXT: Icon = "t 5 5.5 11 A m 9 5.5 15 5.5 q 9 7.5 5.5 12 8 12 7 15.5 11 10.7 8.5 10.7";
pub(in crate::ui) const EQUATION: Icon = "m 1.5 8.5 3.5 8 6 13.5 8.5 2 15 2 u 11.7 9 11 x";
pub(in crate::ui) const OMEGA: Icon = "m 2 14 6 14 6 12 3.5 9 3 6.5 4 3.7 6.5 2 9.5 2 12 3.7 13 6.5 12.5 9 10 12 10 14 14 14";
pub(in crate::ui) const QR: Icon = "r 1.5 1.5 5 5 r 9.5 1.5 5 5 r 1.5 9.5 5 5 g 3.2 3.2 1.6 1.6 g 11.2 3.2 1.6 1.6 g 3.2 11.2 1.6 1.6 f 9 9 2 2 f 12.5 9 2 2 f 10.7 11 2 2 f 9 13 2 2 f 12.5 13 2 2";
pub(in crate::ui) const RULE: Icon = "w 2 3 14 3 w 2 5.5 14 5.5 a 1 8.5 15 8.5 w 2 11.5 14 11.5 w 2 14 14 14";
pub(in crate::ui) const FORM: Icon = "r 1 2 5 5 a 2.2 4.3 3.3 5.6 5 3 m 8 4.5 15 4.5 y 1 9.5 14 5";
pub(in crate::ui) const MEDIA: Icon = "z 1.5 2.5 13 11 q 6 5 6 11 11.3 8";
pub(in crate::ui) const ALBUM: Icon = "z 4 1.5 11 8.5 p 5 9 8 5 10 7 11.5 5.5 14 9 a 1.5 5 1.5 13.5 11.5 13.5";
pub(in crate::ui) const SPARK: Icon = "z 1 3.5 14 9 a 3 10 5.5 6.5 8 9 10.5 5.5 13 7.5";
pub(in crate::ui) const CONTROLS: Icon = "r 1 1.5 14 5.5 a 9.5 3.4 11.2 5.2 12.9 3.4 i 3.8 11.8 2.6 d 3.8 11.8 1.1 m 8 11.8 15 11.8";
pub(in crate::ui) const PIVOT: Icon = "z 1.5 1.5 13 13 g 1.5 1.5 13 3.5 g 1.5 1.5 3.5 13 a 8 11.5 12 11.5 12 7.5 a 10.3 9 12 7.3 13.7 9";
pub(in crate::ui) const SLICER: Icon = "z 2.5 1.5 11 13 g 2.5 1.5 11 3 g 4.5 6 7 2 r 4.5 9 7 2 w 4.5 13 11.5 13";
pub(in crate::ui) const TIMELINE: Icon = "z 1 3.5 14 9 g 1 3.5 14 2.5 a 3 9.5 13 9.5 f 5 8 4 3";
pub(in crate::ui) const HAND: Icon = "m 5.5 9.5 5.5 3 6.7 2 8 3 8 7.5 12.5 8.5 13 10 12 14.5 7 14.5 3 10.5 4 9.3 5.5 10.5 a 3 4 2 2.5 a 6.7 .2 6.7 .3 a 10 3.5 11.5 2.5";

// References and mail.
pub(in crate::ui) const INDEX: Icon = "m 1 2.5 9 2.5 m 3 6.2 9 6.2 m 3 9.8 9 9.8 m 1 13.5 9 13.5 u 13 2.5 7 1 u 13 6.2 7 2 u 13 9.8 7 5 u 13 13.5 7 9";
pub(in crate::ui) const UPDATE: Icon = "a 13.5 6.5 11.8 3.8 8.5 2.3 5 3.2 2.8 6 a 14 2.5 13.5 6.7 9.5 6 m 2.5 9.5 4.2 12.2 7.5 13.7 11 12.8 13.2 10 m 2 13.5 2.5 9.3 6.5 10";
pub(in crate::ui) const CHAPTERS: Icon = "u 3 3 9 1 m 6 3 15 3 u 4 8 7 1.1 m 8 8 15 8 u 4 13 7 1.2 m 8 13 15 13";
pub(in crate::ui) const NOTE: Icon = "t 5.5 7 11 ab u 13 4 8 1 m 1 13.5 9 13.5";
pub(in crate::ui) const END_NOTE: Icon = "t 5.5 5 11 ab u 13 2.7 8 i m 1 10.5 7 10.5 a 1 13.5 11 13.5";
pub(in crate::ui) const CAPTION: Icon = "z 2 1.5 12 8.5 p 3 9.5 6.5 5 9 7.5 10.5 6 13 9.5 a 3.5 13 12.5 13";
pub(in crate::ui) const BOOKS: Icon = "r 1.5 2 3.5 12 y 5.5 2 3.5 12 m 10.5 3 13 2.3 15.5 13.3 13 14 10.5 3";
pub(in crate::ui) const ENVELOPE: Icon = "z 1 3 14 10 a 1.3 3.5 8 9 14.7 3.5";
pub(in crate::ui) const LABELS: Icon = "r 1 2 6 5 r 9 2 6 5 y 1 9 6 5 r 9 9 6 5";
pub(in crate::ui) const CARD: Icon = "z 1 3 14 10 g 3 5 3.5 3.5 m 8.5 5.8 13 5.8 m 8.5 8.3 12 8.3 w 3 11 13 11";
pub(in crate::ui) const MERGE_MAIL: Icon = "z 1 1.5 10 7 a 1.3 2 6 5.5 10.7 2 y 5 7 10 7 a 5.3 7.5 10 11 14.7 7.5";

// Review.
pub(in crate::ui) const SPELL: Icon = "t 6 4.5 11 abc a 5 11.5 8 14.5 14 8";
pub(in crate::ui) const WAVY: Icon = "t 7.5 5 11 abc a 1 12.5 3 11 5 12.5 7 11 9 12.5 11 11 13 12.5 15 11";
pub(in crate::ui) const BOOK: Icon = "r 3 1.5 10 13 a 5.5 1.7 5.5 14.3 u 9.2 7.5 9 A";
pub(in crate::ui) const COUNT: Icon = "u 3 4 9 1 u 8 4 9 2 u 13 4 9 3 m 1 9.5 15 9.5 m 1 13 10 13";
pub(in crate::ui) const ALOUD: Icon = "p 1 6 3.5 6 7 2.8 7 13.2 3.5 10 1 10 a 9.3 5.5 10.5 8 9.3 10.5 a 11.8 3.3 14 8 11.8 12.7";
pub(in crate::ui) const PERSON: Icon = "d 8 2.8 1.8 m 2.5 6 13.5 6 m 6 6 6 10 5 15 m 10 6 10 10 11 15 m 6 10 10 10";
pub(in crate::ui) const GLOBE: Icon = "o 8 8 6.5 a 1.5 8 14.5 8 a 8 1.5 5.2 4.5 5.2 11.5 8 14.5 10.8 11.5 10.8 4.5 8 1.5";
pub(in crate::ui) const FLASH: Icon = "q 9.5 1 3 9 7.2 9 6 15 13 6.5 8.5 6.5";
pub(in crate::ui) const FLASH_SETUP: Icon = "q 7 1 1.5 8 5.2 8 4 14 10 6 6 6 i 12 12 2.6 m 12 8.4 12 9.4 m 12 14.6 12 15.6 m 8.4 12 9.4 12 m 14.6 12 15.6 12";
pub(in crate::ui) const TRACK: Icon = "r 2 1.5 9 13 m 4 5 9 5 m 4 8 7 8 q 14 5 15.5 6.5 9 13 7 13.5 7.5 11.5";
pub(in crate::ui) const CHANGES: Icon = "m 1 3.5 10 3.5 a 1 8 7 8 m 1 12.5 10 12.5 a 13.5 1.5 13.5 14.5";
pub(in crate::ui) const LIST: Icon = "r 1.5 1.5 13 13 g 3.7 4 1.8 1.8 g 3.7 7.1 1.8 1.8 g 3.7 10.2 1.8 1.8 m 7 5 12.5 5 m 7 8 12.5 8 m 7 11 12.5 11";
pub(in crate::ui) const ACCEPT: Icon = "r 1.5 1.5 9 12 m 3.5 4.5 8.5 4.5 a 6.5 10.5 9.5 13.5 15 7";
pub(in crate::ui) const REJECT: Icon = "r 1.5 1.5 9 12 m 3.5 4.5 8.5 4.5 a 8.5 8.5 14.5 14.5 a 14.5 8.5 8.5 14.5";
pub(in crate::ui) const PREVIOUS: Icon = "a 14.5 8 2 8 a 6.5 3.5 2 8 6.5 12.5";
pub(in crate::ui) const NEXT: Icon = "a 1.5 8 14 8 a 9.5 3.5 14 8 9.5 12.5";
pub(in crate::ui) const COMPARE: Icon = "r 1 1.5 6 13 y 9 1.5 6 13 m 2.7 5 5.3 5 m 2.7 8 5.3 8 a 10.7 5 13.3 5 a 10.7 10 13.3 10";
pub(in crate::ui) const REDACT: Icon = "f 1 2 9 3 m 11.5 3.5 15 3.5 m 1 8 5 8 f 6.5 6.5 8.5 3 f 1 11 6 3 m 8.5 12.5 13 12.5";
pub(in crate::ui) const PROTECT: Icon = "m 7 14.5 2.5 14.5 2.5 1.5 9 1.5 12 4.5 12 6.5 g 8.5 10 5.5 4.5 m 9.5 10 9.5 8.8 10.3 8 12.2 8 13 8.8 13 10";
pub(in crate::ui) const LOCK: Icon = "g 2.5 7 11 7.5 m 5 7 5 4 6.3 2 8 1.5 9.7 2 11 4 11 7";

// View.
pub(in crate::ui) const READING: Icon = "m 8 3.5 6 2 1 2 1 13 6 13 8 14.5 10 13 15 13 15 2 10 2 8 3.5 8 14.5 w 3 5 6 5 w 3 8 6 8 w 10 5 13 5 w 10 8 13 8";
pub(in crate::ui) const CODES: Icon = "m 4.5 2 2.5 2 2.5 7 1 8 2.5 9 2.5 14 4.5 14 m 11.5 2 13.5 2 13.5 7 15 8 13.5 9 13.5 14 11.5 14 u 8 8 9 fx";
pub(in crate::ui) const RULER: Icon = "z 1 5 14 6 a 4 5.2 4 8.5 a 7 5.2 7 7.2 a 10 5.2 10 8.5 a 13 5.2 13 7.2";
pub(in crate::ui) const GRID: Icon = "z 1.5 1.5 13 13 a 5.8 1.7 5.8 14.3 a 10.2 1.7 10.2 14.3 a 1.7 5.8 14.3 5.8 a 1.7 10.2 14.3 10.2";
pub(in crate::ui) const HEADERS: Icon = "z 1.5 1.5 13 13 g 1.5 1.5 13 3.5 g 1.5 1.5 3.5 13 w 10 5 10 14.3 w 5 9.7 14.3 9.7";
pub(in crate::ui) const NAVIGATOR: Icon = "r 1.5 1.5 13 13 g 1.5 1.5 5 13 m 8.5 5 12.5 5 m 8.5 8 12.5 8 m 8.5 11 12.5 11";
pub(in crate::ui) const ZOOM: Icon = "o 6.5 6.5 4.7 l 10 10 14.5 14.5 a 4.3 6.5 8.7 6.5 a 6.5 4.3 6.5 8.7";
pub(in crate::ui) const ZOOM_OUT: Icon = "o 6.5 6.5 4.7 l 10 10 14.5 14.5 a 4.3 6.5 8.7 6.5";
pub(in crate::ui) const FIT: Icon = "r 1 2.5 14 11 a 5.5 8 3 8 a 10.5 8 13 8 a 4.5 6.5 3 8 4.5 9.5 a 11.5 6.5 13 8 11.5 9.5";
pub(in crate::ui) const FULL: Icon = "a 1.5 5.5 1.5 1.5 5.5 1.5 a 10.5 1.5 14.5 1.5 14.5 5.5 a 14.5 10.5 14.5 14.5 10.5 14.5 a 5.5 14.5 1.5 14.5 1.5 10.5 r 4.5 4.5 7 7";
pub(in crate::ui) const WINDOW: Icon = "z 1.5 2.5 13 11 g 1.5 2.5 13 3";
pub(in crate::ui) const WINDOWS: Icon = "z 1 1.5 10 8 g 1 1.5 10 2.4 z 5 6.5 10 8 g 5 6.5 10 2.4";
pub(in crate::ui) const SPLIT: Icon = "r 1.5 2 13 12 a 1.5 8 14.5 8 w 4 5 12 5 w 4 11 12 11";
pub(in crate::ui) const MOON: Icon = "p 9 1.5 5.8 2.2 3 4.8 2.3 8 3.3 11.5 6 14 9.5 14.4 13 12.5 14 10.5 11 11 8.3 9.8 7 7.3 7.3 4.3";
pub(in crate::ui) const MY_BARS: Icon = "r 1 2 14 4.5 z 3 3.4 2 1.7 z 6.5 3.4 2 1.7 a 8 8.5 8 14.5 a 5 11.5 11 11.5";
pub(in crate::ui) const BARS: Icon = "z 1.5 2 13 12 g 1.5 2 13 4.5 w 3.5 9 12.5 9 w 3.5 11.5 12.5 11.5";
pub(in crate::ui) const FREEZE: Icon = "z 1.5 1.5 13 13 f 1.5 1.5 13 1.2 a 6 1.7 6 14.3 a 1.7 6 14.3 6 g 1.7 1.7 4.3 4.3";
pub(in crate::ui) const NORMAL: Icon = "z 1 2 14 12 g 2.5 4 3 2.3 g 2.5 7.5 3 2.3 r 7.5 4 6 7.5";
pub(in crate::ui) const OUTLINE: Icon = "m 1 3 9 3 m 4 6.5 13 6.5 m 4 10 11 10 m 1 13.5 8 13.5 d 1.8 6.5 .9 d 1.8 10 .9";
pub(in crate::ui) const SORTER: Icon = "r 1 2 6 5 y 9 2 6 5 r 1 9 6 5 r 9 9 6 5";
pub(in crate::ui) const NOTES_PAGE: Icon = "r 3 1 10 14 g 4.7 3 6.6 4.5 m 5 10 11 10 m 5 12.3 9 12.3";
pub(in crate::ui) const MASTER: Icon = "z 1 1.5 14 9.5 g 3 3.5 10 2 m 5 8 11 8 a 4 14 12 14";
pub(in crate::ui) const PROPERTIES: Icon = "r 1.5 2 13 12 a 9 2 9 14 w 10.5 5 13 5 w 10.5 8 13 8 w 10.5 11 13 11";
pub(in crate::ui) const OBJECTS: Icon = "r 1.5 1.5 13 13 g 3.5 4 3 3 o 5 11 1.5 m 8.5 5.5 12.5 5.5 m 8.5 11 12.5 11";
pub(in crate::ui) const ZERO: Icon = "r 1.5 3 13 10 u 8 8 10 0";
pub(in crate::ui) const HIGHLIGHT: Icon = "r 1.5 1.5 13 13 g 1.5 1.5 6.5 6.5 k 8 8 6.5 6.5";
pub(in crate::ui) const MARKER: Icon = "m 10 1.5 14.5 6 8.5 11 5 7.5 10 1.5 p 4.6 8.3 7.7 11.4 6 12.5 2.5 12.5 q 1 13.7 15 13.7 15 15.5 1 15.5";
pub(in crate::ui) const CRAYON: Icon = "m 11 1.5 14.5 5 5.5 14 2 14 2 10.5 11 1.5 m 9 3.5 12.5 7 q 2 11.7 4.3 14 2 14";

// Help.
pub(in crate::ui) const HELP: Icon = "i 8 8 6.5 t 8 8 11 ?";
pub(in crate::ui) const KEYBOARD: Icon = "z 1 4 14 8.5 g 3 6 1.5 1.5 g 6 6 1.5 1.5 g 9 6 1.5 1.5 g 12 6 1.5 1.5 m 4.5 10.2 11.5 10.2";
pub(in crate::ui) const KEYS: Icon = "z 1 2 14 7.5 g 3 4 1.5 1.5 g 6 4 1.5 1.5 g 9 4 1.5 1.5 g 12 4 1.5 1.5 m 5 7.5 11 7.5 a 4 13 12 13 a 9.8 11 12 13 9.8 15";
pub(in crate::ui) const GEAR: Icon = "o 8 8 4.5 d 8 8 1.6 l 8 1 8 3 l 8 13 8 15 l 1 8 3 8 l 13 8 15 8 l 3 3 4.6 4.6 l 11.4 11.4 13 13 l 13 3 11.4 4.6 l 4.6 11.4 3 13";
pub(in crate::ui) const INFO: Icon = "i 8 8 6.5 e 8 4.8 1 l 8 7.3 8 11.8";

// Sheets.
pub(in crate::ui) const FX: Icon = "u 8 8 15 fx";
pub(in crate::ui) const TAG: Icon = "m 1.5 2 8 2 14.5 8.5 8.5 14.5 1.5 8 1.5 2 d 4.7 5.2 1.2";
pub(in crate::ui) const TRACE: Icon = "d 3 12.5 1.7 a 4 11.5 12.5 3 a 8.5 2.7 12.7 2.8 12.7 7 r 9.5 10 5 4";
pub(in crate::ui) const CALCULATE: Icon = "r 2.5 1.5 11 13 g 4.5 3.5 7 3 f 4.5 8.3 1.7 1.7 f 7.2 8.3 1.7 1.7 f 9.8 8.3 1.7 1.7 f 4.5 11 1.7 1.7 f 7.2 11 1.7 1.7 f 9.8 11 1.7 1.7";
pub(in crate::ui) const VALUES: Icon = "t 4 4 9 fx a 5 7.5 5 11.5 8.5 11.5 a 7 9.8 8.7 11.5 7 13.2 u 12.5 11.5 9 12";
pub(in crate::ui) const IMPORT: Icon = "r 1.5 1.5 9 13 a 15 8 6 8 a 8.5 5.5 6 8 8.5 10.5";
pub(in crate::ui) const UP_AZ: Icon = "u 4 3.8 8.5 A t 4 12 8.5 Z m 11.7 2 11.7 14 m 9.2 11.3 11.7 14 14.2 11.3";
pub(in crate::ui) const DOWN_ZA: Icon = "t 4 3.8 8.5 Z u 4 12 8.5 A m 11.7 2 11.7 14 m 9.2 11.3 11.7 14 14.2 11.3";
pub(in crate::ui) const FILTER: Icon = "q 1.5 2 14.5 2 9.5 8 9.5 14.5 6.5 12.5 6.5 8";
pub(in crate::ui) const TO_COLUMNS: Icon = "r 1 2 5 12 y 10 2 5 12 a 6.8 8 9.2 8 a 12.5 2.2 12.5 13.8";
pub(in crate::ui) const DUPLICATES: Icon = "z 1.5 2 7 3.5 z 1.5 6.3 7 3.5 z 1.5 10.6 7 3.5 a 10.5 6.5 14.5 10.5 a 14.5 6.5 10.5 10.5";
pub(in crate::ui) const VALID: Icon = "z 1.5 3 9 4 z 1.5 9 9 4 a 9 8 11.3 10.5 15.3 5.5";
pub(in crate::ui) const TARGET: Icon = "o 8 8 6.3 i 8 8 3.5 d 8 8 1.3";
pub(in crate::ui) const WHAT_IF: Icon = "o 6 6 4.5 u 6 6 9 ? r 8.5 8.5 6.5 6";
pub(in crate::ui) const FORECAST: Icon = "m 1.5 1.5 1.5 14.5 14.5 14.5 m 3.5 11 6 8.5 8 9.5 a 8 9.5 10.5 6 a 11.5 5 12.5 3.5 a 13.3 2.5 14 1.5";
pub(in crate::ui) const STATISTICS: Icon = "m 1 14 15 14 a 1.5 12.5 4 11.5 6 4 8 2 10 4 12 11.5 14.5 12.5 w 8 2 8 14";
pub(in crate::ui) const OUTLINE_ROWS: Icon = "m 3.5 3.5 1.5 3.5 1.5 12.5 3.5 12.5 z 5.5 1.5 9 13 w 5.7 5.8 14.3 5.8 w 5.7 10.2 14.3 10.2";
pub(in crate::ui) const SUBTOTAL: Icon = "m 9 3.8 9 2 3 2 6.5 5.5 3 9 9 9 9 7.2 m 11.5 4 15 4 m 11.5 7 15 7 a 3 13 15 13";
pub(in crate::ui) const PRINTER: Icon = "m 4 6 4 1.5 12 1.5 12 6 r 1.5 6 13 5.5 z 4 9.5 8 5 a 5.7 12 10.3 12";
pub(in crate::ui) const PRINT_AREA: Icon = "r 1.5 1.5 13 13 a 3.5 6 3.5 3.5 6 3.5 a 10 3.5 12.5 3.5 12.5 6 a 12.5 10 12.5 12.5 10 12.5 a 6 12.5 3.5 12.5 3.5 10";
pub(in crate::ui) const VIEWS: Icon = "r 1.5 1.5 13 13 a 4 8 6 5.7 8 5 10 5.7 12 8 10 10.3 8 11 6 10.3 4 8 d 8 8 1.4";

// Slides.
pub(in crate::ui) const PLAY: Icon = "o 8 8 6.5 q 6 4.5 6 11.5 12 8";
pub(in crate::ui) const PLAY_HERE: Icon = "z 1 1.5 11 8.5 q 7.5 6.5 7.5 15 14.7 10.7";
pub(in crate::ui) const PLAY_WINDOW: Icon = "z 1 2 14 12 f 1 2 14 2.3 q 6 6 6 12.3 11.3 9.1";
pub(in crate::ui) const CUSTOM_SHOW: Icon = "r 1 1.5 10 7 y 4 5 10.5 8.5 q 7.7 7 7.7 11.7 12 9.3";
pub(in crate::ui) const CLOCK: Icon = "o 8 8.5 6 a 8 4.8 8 8.5 11 10 m 6 1 10 1";
pub(in crate::ui) const MICROPHONE: Icon = "y 5.5 1 5 9 m 3 7 3 9.5 5 12 11 12 13 9.5 13 7 m 8 12 8 15 m 5 15 11 15";
pub(in crate::ui) const SHOW_SETUP: Icon = "z 1 1.5 11 8 i 11.5 11.5 2.6 m 11.5 7.8 11.5 8.8 m 11.5 14.2 11.5 15.2 m 7.8 11.5 8.8 11.5 m 14.2 11.5 15.2 11.5";
pub(in crate::ui) const HIDE_SLIDE: Icon = "r 1.5 3 13 10 a 2 14.5 14 1.5";
pub(in crate::ui) const TRANSITION: Icon = "z 1 2.5 9 11 y 6 2.5 9 11 a 8.3 8 12.8 8 a 11 6 12.8 8 11 10";
pub(in crate::ui) const STAR: Icon = "q 8 1 10 5.8 15.2 6.2 11.2 9.6 12.5 14.7 8 11.9 3.5 14.7 4.8 9.6 .8 6.2 6 5.8";
/// A star and the sign of playing: an effect seen where it is.
pub(in crate::ui) const STAR_PLAY: Icon = "q 5.8 .7 7.2 4.2 10.9 4.5 8.1 6.9 9 10.6 5.8 8.6 2.5 10.6 3.5 6.9 .6 4.5 4.3 4.2 p 9.5 8.5 9.5 15.5 15.2 12";
pub(in crate::ui) const BACKGROUND: Icon = "z 1 2.5 14 11 k 2.3 3.8 11.4 8.4 m 2.3 12 13 4";
pub(in crate::ui) const DESIGN: Icon = "z 1 2.5 14 11 g 1 2.5 4 11 m 7 6 13 6 m 7 9 11 9";
pub(in crate::ui) const MOVE_SLIDE: Icon = "z 5 1.5 10 5 y 5 9.5 10 5 a 2 13.5 2 3 a .5 5 2 3 3.5 5";
pub(in crate::ui) const LAYERS: Icon = "m 8 1.5 15 5 8 8.5 1 5 8 1.5 a 1 8.5 8 12 15 8.5 a 1 11.5 8 15 15 11.5";

// Pictures and shapes.
pub(in crate::ui) const CROP: Icon = "m 4 1 4 12 15 12 a 1 4 12 4 12 15";
pub(in crate::ui) const CAMERA: Icon = "z 1 1.5 9 7 g 1 1.5 9 2 w 5.5 3.5 5.5 8.2 w 1.6 6 9.6 6 y 5.5 7.5 9.5 7.5 p 6.3 14.2 9 11 11 13 12.3 11.7 14.3 14.2";
pub(in crate::ui) const PICTURE_SETUP: Icon = "z 1 1.5 11 9 p 2 9.7 5 6 7 8 8.5 6.5 11 9.7 i 12 12 2.4 m 12 8.6 12 9.6 m 12 14.4 12 15.4";
pub(in crate::ui) const CUT_OUT: Icon = "z 1 2 14 12 l 3 5 5 3 l 3 9 6 6 l 3 13 4.5 11.5 l 12.5 5 13.5 4 l 12.5 9 13.5 8 d 9 6 2.3 p 5 13.5 5.8 10.5 7.5 9 10.5 9 12.2 10.5 13 13.5";
pub(in crate::ui) const RECOLOR: Icon = "z 1 2.5 14 11 g 1 2.5 7 11 e 8 8 3 q 8 5 8 11 10 10 11 8 10 6";
pub(in crate::ui) const EFFECTS: Icon = "z 1 4 11 10 q 12 0.5 12.9 3 15.5 4 12.9 5 12 7.5 11.1 5 8.5 4 11.1 3 p 2 13.2 5 9 7 11 8.5 9.5 11 13.2";
pub(in crate::ui) const IMAGE_MAP: Icon = "z 1 2.5 14 11 a 3 5 8 5 8 10 3 10 3 5 e 11.5 9 1.5";
pub(in crate::ui) const REPLACE_PICTURE: Icon = "z 1 1.5 9 7 p 2 7.7 4.5 5 6 6.5 7 5.5 9 7.7 y 6 8 9 6.5 a 13 1.5 13 5.5 a 11.3 3.8 13 5.5 14.7 3.8";
pub(in crate::ui) const SAVE_PICTURE: Icon = "z 1 1.5 11 8.5 p 2 9.2 5 5.7 7 7.7 8.5 6.2 11 9.2 a 13 8 13 15 a 10.5 12.5 13 15 15.5 12.5";
pub(in crate::ui) const ALT_TEXT: Icon = "z 1 1.5 14 8 m 3 4 8 4 u 8 13 8 Alt";
pub(in crate::ui) const WRAP_TEXT: Icon = "g 1.5 4.5 6 7 m 1.5 1.5 14.5 1.5 m 9.5 4.8 14.5 4.8 m 9.5 8 14.5 8 m 9.5 11.2 14.5 11.2 m 1.5 14.5 14.5 14.5";
pub(in crate::ui) const SIZE: Icon = "r 4.5 1.5 10 10 a 1.7 1.5 1.7 11.5 a 4.5 14.3 14.5 14.3";
pub(in crate::ui) const TEXT_IN: Icon = "r 1.5 2.5 13 11 u 8 8 10 ab";
pub(in crate::ui) const POINTS: Icon = "m 2.5 12.5 5 4 13 3 11 12 2.5 12.5 g 1 11 3 3 g 3.5 2.5 3 3 g 11.5 1.5 3 3 g 9.5 10.5 3 3";
pub(in crate::ui) const AREA: Icon = "k 1.5 1.5 13 13 r 1.5 1.5 13 13";
pub(in crate::ui) const CHANGE_SHAPE: Icon = "z 1 1.5 8 8 i 10.5 10.5 4.5";
pub(in crate::ui) const COMBINE: Icon = "z 5.5 5.5 5 5 r 1.5 1.5 9 9 r 5.5 5.5 9 9";
pub(in crate::ui) const DATA_EDIT: Icon = "m 1.5 1.5 1.5 14.5 8 14.5 g 3.5 8 2.2 4.5 f 7 4.5 2.2 5 q 14 6 15.7 7.7 10.5 13 8.3 13.7 9 11.3";

// Tables.
pub(in crate::ui) const ROW_ABOVE: Icon = "z 1.5 8 13 6.5 w 6 8.2 6 14.3 w 10.2 8.2 10.2 14.3 a 8 1 8 6 a 5.5 3.5 10.5 3.5";
pub(in crate::ui) const ROW_BELOW: Icon = "z 1.5 1.5 13 6.5 w 6 1.7 6 7.8 w 10.2 1.7 10.2 7.8 a 8 10 8 15 a 5.5 12.5 10.5 12.5";
pub(in crate::ui) const COLUMN_LEFT: Icon = "z 8 1.5 6.5 13 w 8.2 6 14.3 6 w 8.2 10.2 14.3 10.2 a 3.5 5.5 3.5 10.5 a 1 8 6 8";
pub(in crate::ui) const COLUMN_RIGHT: Icon = "z 1.5 1.5 6.5 13 w 1.7 6 7.8 6 w 1.7 10.2 7.8 10.2 a 12.5 5.5 12.5 10.5 a 10 8 15 8";
pub(in crate::ui) const MANY: Icon = "z 1 1.5 9 13 w 1.2 5.8 9.8 5.8 w 1.2 10.2 9.8 10.2 a 13 2 13 6.5 a 10.8 4.2 15.2 4.2 a 13 9 13 13.5 a 10.8 11.2 15.2 11.2";
pub(in crate::ui) const DIVIDE: Icon = "r 1 3 14 10 a 8 3.2 8 12.8 m 2.5 8 6 8 m 10 8 13.5 8";
pub(in crate::ui) const SPLIT_TABLE: Icon = "r 1.5 1.5 13 4.5 r 1.5 10 13 4.5 a 1.5 8 14.5 8";
pub(in crate::ui) const JOIN_TABLES: Icon = "r 1.5 1 13 5 r 1.5 10 13 5 a 8 6.2 8 9.8 a 6.3 8 9.7 8";
pub(in crate::ui) const SPREAD: Icon = "r 1.5 2 13 12 w 5.8 2 5.8 14 w 10.2 2 10.2 14 a 2.5 8 5 8 a 6.8 8 9.2 8 a 11.2 8 13.5 8";
pub(in crate::ui) const SPREAD_ROWS: Icon = "r 2 1.5 12 13 w 2 5.8 14 5.8 w 2 10.2 14 10.2 a 8 2.5 8 5 a 8 6.8 8 9.2 a 8 11.2 8 13.5";
pub(in crate::ui) const FIT_COLUMNS: Icon = "r 1.5 5 13 9 w 8 5 8 14 a 1.5 2.5 14.5 2.5 a 3.3 1 1.5 2.5 3.3 4 a 12.7 1 14.5 2.5 12.7 4";
pub(in crate::ui) const CELL_MARGINS: Icon = "r 1.5 2 13 12 a 4 4.5 12 4.5 12 11.5 4 11.5 4 4.5";
pub(in crate::ui) const SELECT_TABLE: Icon = "z 1.5 2 13 12 w 6 2 6 14 w 1.5 6 14.5 6 q 8 7 14.5 11.5 11.5 12 10 15";
pub(in crate::ui) const TO_TEXT: Icon = "z 1 1.5 7 7 w 4.5 1.5 4.5 8.5 w 1 5 8 5 m 6 11 15 11 m 6 14 12 14 a 12 2.5 12 8 a 10 6 12 8 14 6";
pub(in crate::ui) const NUMBER: Icon = "u 8 8 9 123";

// Of the page and the paragraph.
pub(in crate::ui) const MARGINS: Icon = "z 3 1.5 10 13 a 5.5 1.7 5.5 14.3 a 10.5 1.7 10.5 14.3 a 3.2 4.3 12.8 4.3 a 3.2 11.7 12.8 11.7";
pub(in crate::ui) const TURNED: Icon = "z 1.5 1.5 7.5 10 y 5.5 7.5 9.5 7 a 11 2 13.5 2.7 14 5 a 12.3 4 14 5.3 15.2 3.6";
pub(in crate::ui) const PAPER: Icon = "z 4.5 1.5 9.5 10 a 1.7 1.5 1.7 11.5 a .5 1.5 3 1.5 a .5 11.5 3 11.5 a 4.5 14.3 14 14.3 a 4.5 13 4.5 15.5 a 14 13 14 15.5";
pub(in crate::ui) const FIT_PAGES: Icon = "z 1.5 1.5 13 13 g 5.5 5.5 5 5 m 2.8 2.8 4.8 4.8 m 13.2 2.8 11.2 4.8 m 2.8 13.2 4.8 11.2 m 13.2 13.2 11.2 11.2";
pub(in crate::ui) const FROM_LEFT: Icon = "a 1.5 1.5 1.5 14.5 m 7 3 15 3 m 7 6.3 15 6.3 m 7 9.7 15 9.7 m 7 13 15 13 q 2.8 5.3 5.7 8 2.8 10.7";
pub(in crate::ui) const FROM_RIGHT: Icon = "a 14.5 1.5 14.5 14.5 m 1 3 9 3 m 1 6.3 9 6.3 m 1 9.7 9 9.7 m 1 13 9 13 q 13.2 5.3 10.3 8 13.2 10.7";
pub(in crate::ui) const ABOVE: Icon = "w 2 1.5 14 1.5 a 8 2.7 8 7 a 6 5 8 7 10 5 m 2 9 14 9 m 2 11.7 14 11.7 m 2 14.4 10 14.4";
pub(in crate::ui) const BELOW: Icon = "w 2 14.5 14 14.5 a 8 13.3 8 9 a 6 11 8 9 10 11 m 2 1.6 14 1.6 m 2 4.3 14 4.3 m 2 7 10 7";
// Citations, mail and functions.
pub(in crate::ui) const CITATION: Icon = "z 1.5 1.5 13 10 u 8 6 12 (1) m 3 14 13 14";
pub(in crate::ui) const FIGURES: Icon = "g 1 1.5 4 3.5 m 6.5 3.3 15 3.3 g 1 6.3 4 3.5 m 6.5 8 15 8 g 1 11 4 3.5 m 6.5 12.7 15 12.7";
pub(in crate::ui) const ENTRY: Icon = "m 1 3 15 3 m 1 13 9 13 g 1 6.2 14 3.6";
pub(in crate::ui) const RECIPIENTS: Icon = "d 5 4 2.3 p 1 12 1.7 8.5 3.3 7.3 6.7 7.3 8.3 8.5 9 12 m 10.5 4 15 4 m 10.5 7.5 15 7.5 m 11 11 15 11";
pub(in crate::ui) const PREVIEW: Icon = "r 3 1.5 10 13 t 8 4.8 5 abc i 7.3 9.2 2.6 l 9.3 11.2 12 14";
pub(in crate::ui) const FINISH: Icon = "z 1 3 11 8.5 a 1.2 3.4 6.5 7.8 11.8 3.4 m 8.5 13 10.5 15 15 9";
pub(in crate::ui) const RECENT: Icon = "i 8 8 6.5 m 8 4 8 8 11 9.8";
pub(in crate::ui) const MONEY: Icon = "z 1 3.5 14 9 i 8 8 2.7 d 3.5 8 .8 d 12.5 8 .8";
pub(in crate::ui) const LOGIC: Icon = "u 8 8 13 ?";
pub(in crate::ui) const ANGLE: Icon = "m 14 13.5 2 13.5 11.5 2.5 a 8 6.5 10.5 9.5 10.5 13.3";
pub(in crate::ui) const LOOKUP: Icon = "z 1 1.5 11 11 g 1 1.5 11 3 w 1 8 12 8 i 10 10 3 l 12.2 12.2 15 15";
pub(in crate::ui) const LETTERS_FX: Icon = "z 1.5 1.5 13 13 u 8 8 12 A";
pub(in crate::ui) const DAYS: Icon = "z 1.5 2.5 13 12 g 1.5 2.5 13 3.5 m 5 1 5 4 m 11 1 11 4 f 4 8 2 2 f 7.2 8 2 2 f 10.4 8 2 2 f 4 11.2 2 2";
pub(in crate::ui) const TRACE_BACK: Icon = "z 9 9 6 5 d 2.5 3 1.5 a 3 3.5 10 9 a 7.3 8.5 10.3 9.3 9.8 6.3";
pub(in crate::ui) const TRACE_ON: Icon = "z 1 1.5 6 5 a 6.5 6.5 13 12.3 a 10 12.5 13.3 12.7 13.3 9.3";
pub(in crate::ui) const TRACE_OFF: Icon = "d 2.5 12 1.5 a 3 11.5 9 5.5 a 5.5 5.3 9.2 5.3 9.2 9 m 10.5 10 15 14.5 m 15 10 10.5 14.5";
// Charts.
pub(in crate::ui) const SWAP: Icon = "r 1.5 1.5 6 6 g 1.5 1.5 6 2 r 8.5 8.5 6 6 g 8.5 8.5 2 6 a 9.5 2.5 13 3.5 13.5 6.5 a 11.7 5 13.5 6.8 15.2 5 a 6.5 13.5 3 12.5 2.5 9.5 a .8 11 2.5 9.2 4.3 11";
pub(in crate::ui) const CHART_PARTS: Icon = "m 1.5 1.5 1.5 12.5 11 12.5 f 3.5 7 2 4 f 6.5 4.5 2 6.5 a 12.3 9.3 12.3 15.3 a 9.3 12.3 15.3 12.3";
pub(in crate::ui) const CHART_AXES: Icon = "a 2.5 1 2.5 13.5 15 13.5 w 5 10 14 10 w 5 6.5 14 6.5 w 5 3 14 3";
pub(in crate::ui) const CHART_COLORS: Icon = "m 1.5 1.5 1.5 14.5 14.5 14.5 g 3.5 8 2.5 5 k 7 5 2.5 8 f 10.5 2.5 2.5 10.5";
/// What each transition of a slide does, in their order.
pub(in crate::ui) const TRANSITIONS: [Icon; 23] = [
    "z 1 2.5 14 11 w 3 12 13 4",
    "z 1 2 5 5 d 11.5 10.5 3.5 a 6.5 7 9 9.2 a 9.2 6.8 9 9.2 6.4 9.4",
    "z 1 2.5 14 11 g 1 2.5 4 11 g 6 2.5 2.5 11 g 9.7 2.5 1.2 11",
    "z 1 2.5 14 11 g 1 2.5 4.5 11 f 5.5 2.5 5 11",
    "z 1 2.5 5 11 g 7.5 2.5 7.5 11 m 13.5 8 3 8 m 5 6 3 8 5 10",
    "z 1 2.5 14 11 g 1 2.5 7 11 a 9 8 13.5 8 a 11.5 10 13.5 8 11.5 6",
    "z 1 1.5 10 8 g 5 6 10 8.5",
    "g 1 1.5 10 8.5 z 5 6 10 8.5",
    "z 1 2.5 14 11 g 6 2.5 4 11 a 5.5 8 2 8 a 4 6 2 8 4 10 a 10.5 8 14 8 a 12 10 14 8 12 6",
    "z 1 2.5 14 11 g 2.3 4 2 2 g 5.8 3.5 2 2 g 10 4.5 2 2 g 4 7.3 2 2 g 8 7.3 2 2 g 12 8 2 2 g 2.3 10.5 2 2 g 6.3 10.8 2 2 g 10 10.8 2 2",
    "z 1 2.5 14 11 g 5.5 6 5 4 w 2 3.5 5 5.7 w 14 3.5 11 5.7 w 2 12.5 5 10.3 w 14 12.5 11 10.3",
    "z 1 2.5 14 11 d 8 8 3.8",
    "z 1 2.5 14 11 q 8 3.6 13 8 8 12.4 3 8",
    "z 1 2.5 14 11 g 6.4 3.5 3.2 9 g 3.5 6.4 9 3.2",
    "z 1 2.5 14 11 q 8 8 3.5 2.5 12.5 2.5",
    "z 1 2.5 14 11 q 8 8 8 2.5 14 2.5 q 8 8 15 8 15 13 q 8 8 8 13.5 2 13.5 q 8 8 1 8 1 3",
    "z 1 2.5 14 11 g 1 2.5 14 1.5 g 1 5.4 14 1.5 g 1 8.3 14 1.5 g 1 11.2 14 1.5",
    "z 1 2.5 14 11 g 1 2.5 3.5 3.7 g 8 2.5 3.5 3.7 g 4.5 6.2 3.5 3.7 g 11.5 6.2 3.5 3.7 g 1 9.9 3.5 3.6 g 8 9.9 3.5 3.6",
    "z 1 2.5 14 11 g 1 2.5 9 2.7 g 6 5.3 9 2.7 g 1 8.1 9 2.7 g 6 10.8 9 2.7",
    "z 1 2.5 14 11 g 2.3 2.5 1 11 g 4.5 2.5 2.3 11 g 8.3 2.5 .8 11 g 10.3 2.5 1.6 11 g 13.2 2.5 .8 11",
    "z 1 2.5 14 11 q 1 2.5 12 2.5 12 5.2 9.3 5.2 9.3 8 6.5 8 6.5 10.7 3.8 10.7 3.8 13.5 1 13.5",
    "z 1 2.5 14 11 q 4.5 6.5 10 4.3 11.7 9.3 6.2 11.6 a 12.5 3.7 13.8 5.5 13.5 7.5",
    "z 1 2.5 14 11 u 8 8 11 ?",
];
/// The effects a shape comes in with; to go out, in another colour.
pub(in crate::ui) const SHAPE_EFFECTS: [Icon; 5] = [
    "q 8 1 10 5.8 15.2 6.2 11.2 9.6 12.5 14.7 8 11.9 3.5 14.7 4.8 9.6 0.8 6.2 6 5.8",
    "a 8 1 10 5.8 15.2 6.2 11.2 9.6 12.5 14.7 8 11.9 3.5 14.7 4.8 9.6 0.8 6.2 6 5.8 8 1 q 8 4.9 9 7.3 11.6 7.5 9.6 9.2 10.2 11.8 8 10.4 5.8 11.8 6.4 9.2 4.4 7.5 7 7.3",
    "q 8 1.2 9.2 4.1 12.5 4.4 10 6.5 10.8 9.7 8 7.9 5.2 9.7 6 6.5 3.5 4.4 6.8 4.1 w 5 15 5 11.3 w 8 15 8 10.2 w 11 15 11 11.3",
    "a 8 1 10 5.8 15.2 6.2 11.2 9.6 12.5 14.7 8 11.9 3.5 14.7 4.8 9.6 0.8 6.2 6 5.8 8 1 q 8 1 8 11.9 3.5 14.7 4.8 9.6 .8 6.2 6 5.8",
    "q 8 3.8 9.2 6.7 12.3 6.9 9.9 9 10.7 12 8 10.3 5.3 12 6.1 9 3.7 6.9 6.8 6.7 m 1.5 4.5 1.5 1.5 4.5 1.5 m 11.5 1.5 14.5 1.5 14.5 4.5 m 14.5 11.5 14.5 14.5 11.5 14.5 m 4.5 14.5 1.5 14.5 1.5 11.5",
];
/// Those that point out one that is there, and the ways it may go.
pub(in crate::ui) const EMPHASIS: [Icon; 6] = [
    "o 8 8 7 q 8 3.6 9.2 6.5 12.3 6.7 9.9 8.8 10.7 11.8 8 10.1 5.3 11.8 6.1 8.8 3.7 6.7 6.8 6.5",
    "q 8 4.7 9.1 7.4 12 7.6 9.8 9.5 10.5 12.3 8 10.7 5.5 12.3 6.2 9.5 4 7.6 6.9 7.4 m 2 9.5 1.7 6.5 3.3 3.5 6 1.8 9 1.7 11.5 2.7 m 9.5 .3 11.8 2.8 8.8 4.2",
    "q 4 4.8 4.9 7 7.2 7.2 5.4 8.7 6 11 4 9.8 2 11 2.6 8.7 0.8 7.2 3.1 7 m 8.5 8 15 8 m 13 10 15 8 13 6",
    "q 12 4.8 12.9 7 15.2 7.2 13.4 8.7 14 11 12 9.8 10 11 10.6 8.7 8.8 7.2 11.1 7 m 7.5 8 1 8 m 3 6 1 8 3 10",
    "q 8 0.9 8.9 3 11.2 3.2 9.4 4.7 10 7 8 5.8 6 7 6.6 4.7 4.8 3.2 7.1 3 m 8 8.5 8 15 m 6 13 8 15 10 13",
    "q 8 8.8 8.9 11 11.2 11.2 9.4 12.7 10 15 8 13.8 6 15 6.6 12.7 4.8 11.2 7.1 11 m 8 7.5 8 1 m 10 3 8 1 6 3",
];

/// The colours of an icon.
pub(in crate::ui) struct Paint {
    pub main: u32,
    pub accent: u32,
    pub pale: u32,
    pub paper: u32,
    /// Of the letters or the fill that the button gives.
    pub given: Option<u32>,
}

impl App {
    /// Draws an icon `size` across, centred on (x, y).
    pub(in crate::ui) fn draw_icon(&mut self, o: &mut Vec<Command>, i: Icon, (x, y): (f32, f32), size: f32, p: &Paint) {
        let k = size / 16.;
        let (x0, y0) = (x - 8. * k, y - 8. * k);
        let thick = 0.65 + 0.65 * k;
        let mut words = i.split_ascii_whitespace().peekable();
        let mut n: Vec<f32> = vec![];
        while let Some(w) = words.next() {
            n.clear();
            while let Some(v) = words.peek().and_then(|w| w.parse::<f32>().ok()) {
                n.push(v);
                words.next();
                // The letter of a text may be a digit.
                if n.len() == 3 && matches!(w, "t" | "u") {
                    break;
                }
            }
            let line = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), thickness: f32, color: u32| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash: Dash::Solid });
            let points: Vec<(f32, f32)> = n.chunks_exact(2).map(|c| (x0 + c[0] * k, y0 + c[1] * k)).collect();
            let color = if matches!(w, "a" | "q" | "y" | "g" | "i" | "d" | "u") { p.accent } else { p.main };
            match (w, &n[..]) {
                ("m" | "a" | "w" | "l", _) => {
                    let (g, c) = match w {
                        "w" => (0.7 * thick, p.pale),
                        "l" => (1.7 * thick, color),
                        _ => (thick, color),
                    };
                    points.windows(2).for_each(|v| line(o, v[0], v[1], g, c));
                }
                // The line of a marker is of the colour that it puts.
                ("q", _) => o.push(Command::Polygon { points, color: p.given.unwrap_or(color) }),
                ("p", _) => o.push(Command::Polygon { points, color }),
                ("r" | "z" | "y" | "f" | "g" | "k", &[a, b, w0, h0]) => {
                    let (x, y, w0, h0) = (x0 + a * k, y0 + b * k, w0 * k, h0 * k);
                    if matches!(w, "f" | "g" | "k") {
                        let color = if w == "k" { p.given.unwrap_or(p.pale) } else { color };
                        o.push(Command::Rect { x, y, w: w0, h: h0, color });
                    } else {
                        if w != "r" {
                            o.push(Command::Rect { x, y, w: w0, h: h0, color: p.paper });
                        }
                        o.extend(render::frame(x, y, w0, h0, thick * 0.9, color));
                    }
                }
                ("o" | "i" | "e" | "d", &[a, b, r]) => {
                    let ring: Vec<(f32, f32)> = (0..=20).map(|j| (j as f32 * std::f32::consts::TAU / 20.).sin_cos()).map(|(s, c)| (x0 + (a + r * c) * k, y0 + (b + r * s) * k)).collect();
                    if matches!(w, "e" | "d") {
                        o.push(Command::Polygon { points: ring, color });
                    } else {
                        ring.windows(2).for_each(|v| line(o, v[0], v[1], thick, color));
                    }
                }
                ("t" | "u", &[a, b, size]) => {
                    let Some(s) = words.next() else { return };
                    let c = self.fonts.find("Carlito", w == "u", false);
                    let shape = self.fonts.shape_text(&c, s);
                    let size = size * k;
                    // Centred by what the letter takes, not by its line.
                    let tall = if s.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()) { 0.64 } else { c.x_height };
                    o.push(Command::Text { x: x0 + a * k - shape.width * size / 2., y: y0 + b * k + tall * size / 2., size, color, shape, rotation: 0. });
                }
                _ => debug_assert!(false, "{w} {n:?}"),
            }
        }
    }
}
