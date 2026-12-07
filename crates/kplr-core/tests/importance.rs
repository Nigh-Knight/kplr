use kplr_core::{Importance, Policy};
#[test]
fn numeric_importance_is_bounded_and_old_catalog_preferences_remain_readable() {
    for score in [0, 1, 40, 65, 100] {
        let value = Importance::new(score).unwrap();
        assert_eq!(value.score(), score);
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(json, score.to_string());
        assert_eq!(serde_json::from_str::<Importance>(&json).unwrap(), value);
    }
    for (old, score) in [("ordinary", 25), ("important", 65), ("unique", 100)] {
        assert_eq!(
            serde_json::from_str::<Importance>(&format!("\"{old}\""))
                .unwrap()
                .score(),
            score
        );
    }
    for invalid in ["101", "255", "-1", "0.5", "\"unknown\""] {
        assert!(serde_json::from_str::<Importance>(invalid).is_err());
    }
    assert!(Importance::new(101).is_none());
    assert_eq!(Policy::default().importance.score(), 65);
    assert!(!Policy::default().replaceable);
}
