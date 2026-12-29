//! Stable preference IDs:
//! - Classic/ordinary themes: 0..=6 (Lilac..Graphite), 8 (Glass), 9 (Ink dark), 10 (Paper light)
//! - MD3 & Monet themes:      7 (MD3 Light), 11 (Monet Dark), 12 (Monet Light), 14 (MD3 Dark)
//! - Editor's choice:         13 (deco9er)
pub const MAX_THEME_ID: i32 = 14;
pub const DEFAULT_THEME_ID: i32 = 14;
pub fn valid(value: i32) -> bool { (0..=MAX_THEME_ID).contains(&value) }
pub fn normalize(value: i32) -> i32 { if valid(value) { value } else { 0 } }
pub fn is_md3(value: i32) -> bool { matches!(value, 7 | 11 | 12 | 14) }
pub fn is_light(value: i32) -> bool { matches!(value, 7 | 10 | 12) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_theme_ids_remain_stable_and_round_trip() {
        for id in 0..=MAX_THEME_ID {
            assert!(valid(id));
            assert_eq!(normalize(id), id);
        }
    }
    #[test]
    fn md3_and_light_classification_matches_palette() {
        for id in [7, 11, 12, 14] { assert!(is_md3(id)); }
        for id in [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 13] { assert!(!is_md3(id)); }
        for id in [7, 10, 12] { assert!(is_light(id)); }
        for id in [0, 1, 2, 3, 4, 5, 6, 8, 9, 11, 13, 14] { assert!(!is_light(id)); }
    }
    #[test]
    fn invalid_id_is_rejected_and_falls_back_to_original_theme() {
        for id in [i32::MIN, -1, 15, 99, i32::MAX] {
            assert!(!valid(id));
            assert_eq!(normalize(id), 0);
        }
    }
}
