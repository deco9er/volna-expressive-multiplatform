//! Stable preference IDs: original themes 0–8; monochrome Ink 9 and Paper 10; Monet dark/light 11/12; deco9er 13; MD3 dark 14.
pub const MAX_THEME_ID: i32 = 14;
pub fn valid(value: i32) -> bool { (0..=MAX_THEME_ID).contains(&value) }
pub fn normalize(value: i32) -> i32 { if valid(value) { value } else { 0 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_theme_ids_remain_stable_and_mono_ids_round_trip() {
        for id in 0..=14 {
            assert!(valid(id));
            assert_eq!(normalize(id), id);
        }
    }
    #[test]
    fn invalid_id_is_rejected_and_falls_back_to_original_theme() {
        for id in [i32::MIN, -1, 15, 99, i32::MAX] {
            assert!(!valid(id));
            assert_eq!(normalize(id), 0);
        }
    }
}
