//! The Wayland tests need a compositor of their own: they run only when
//! `RUSTYOFFICE_WAYLAND_TEST_DISPLAY` names one, so they never touch the desktop they run in.
use super::*;
