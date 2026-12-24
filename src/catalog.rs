//! The embedded 32-tree Kyoto catalog.

use crate::model::TreeSpecies;

const TREES_JSON: &str = include_str!("../assets/data/trees.json");

pub fn load_trees() -> Vec<TreeSpecies> {
    let json = TREES_JSON.trim_start_matches('\u{feff}');
    serde_json::from_str::<Vec<TreeSpecies>>(json).expect("embedded trees.json should be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_32_unique_trees() {
        let trees = load_trees();
        assert_eq!(trees.len(), 32);
        let ids: HashSet<_> = trees.iter().map(|t| t.id.to_lowercase()).collect();
        assert_eq!(ids.len(), 32);
        assert!(trees.iter().any(|t| t.id == "somei_yoshino"));
        for t in &trees {
            assert!((0..=3).contains(&t.tier), "tier out of range for {}", t.id);
            assert!(!t.name_jp.is_empty());
            assert!(!t.description.is_empty());
        }
    }
}
