//! The sizes that letters go through when they are made larger or smaller, one step at a time.
pub const SIZES: [f32; 18] = [6., 8., 9., 10., 11., 12., 14., 16., 18., 20., 22., 24., 28., 32., 36., 48., 60., 72.];

/// The size after that one, or the one before with a negative `d`.
pub fn step(size: f32, d: i32) -> f32 {
    if d > 0 { SIZES.iter().copied().find(|x| *x > size + 0.01).unwrap_or(size + 8.) } else { SIZES.iter().rev().copied().find(|x| *x < size - 0.01).unwrap_or(size) }
}
