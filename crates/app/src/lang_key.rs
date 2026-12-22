/// The number a key of the translation tables goes by: FNV-1a, with its bits mixed so that any
/// of them tell keys apart. Shared with `build.rs`, which checks that no two keys have the same.
fn key_hash(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in parts.iter().flat_map(|p| p.bytes()) {
        h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3);
    }
    (h ^ h >> 32).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}
/// The first bits of the number choose a group of a few keys; the next 32 say which one.
const GROUP_BITS: u32 = 11;
fn group_and_tag(h: u64) -> (usize, u32) {
    ((h >> (64 - GROUP_BITS)) as usize, (h >> (32 - GROUP_BITS)) as u32)
}
