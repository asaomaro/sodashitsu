//! Isolated semantic compatibility checks; serde is not enabled in the product dependency graph.
#[cfg(test)]
mod tests {
    use alacritty_terminal::term::cell::Cell;
    use serde_json::{Value, json};

    fn cases() -> Vec<Value> {
        let data: Value = serde_json::from_str(include_str!("../../cell-semantics.json")).unwrap();
        data["cases"].as_array().unwrap().clone()
    }

    #[test]
    fn original_330_semantic_cells_round_trip_without_private_storage() {
        let cases = cases();
        assert_eq!(cases.len(), 330);
        for case in cases {
            let cell: Cell = serde_json::from_value(case["cell"].clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&cell).unwrap(),
                case["cell"],
                "{}",
                case["name"]
            );
            assert_eq!(cell, cell.clone(), "{}", case["name"]);
        }
    }

    #[test]
    fn mutations_do_not_change_the_original_or_shared_extra() {
        for case in cases() {
            let cell: Cell = serde_json::from_value(case["cell"].clone()).unwrap();
            let mut changed = cell.clone();
            changed.c = 'z';
            changed.push_zerowidth('\u{301}');
            assert_ne!(
                serde_json::to_value(&changed).unwrap(),
                case["cell"],
                "{}",
                case["name"]
            );
            changed.clear_wide();
            assert_eq!(
                serde_json::to_value(&cell).unwrap(),
                case["cell"],
                "{}",
                case["name"]
            );
        }
    }

    #[test]
    fn internal_field_names_cannot_construct_a_pointer_or_tag() {
        let expected = cases()[0]["cell"].clone();
        let mut forged = expected.clone();
        forged["flags_tag"] = json!(u32::MAX);
        forged["attributes"] = json!({"rare": 1, "pointer": u64::MAX});
        forged["storage"] = json!([u32::MAX, u32::MAX, u32::MAX, u32::MAX]);
        let cell: Cell = serde_json::from_value(forged).unwrap();
        assert_eq!(serde_json::to_value(cell).unwrap(), expected);
        for (field, value) in [
            ("c", json!("two")),
            ("flags", json!("PRIVATE_RARE_TAG")),
            ("fg", json!({"Named":"NotAColor"})),
        ] {
            let mut invalid = expected.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Cell>(invalid).is_err(), "{field}");
        }
    }
}
