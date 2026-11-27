use app::domain::{order, types::asset_key::AssetKey, user};

#[test]
fn a_user_update_preserves_identity_and_creation_time() {
    let id = user::Id::from("alice");
    let person = user::User::new(
        id.clone(),
        "Alice".to_string().try_into().unwrap(),
        "1990-01-01".parse().unwrap(),
        user::Gender::Female,
    );
    let created_at = person.created_at;
    let updated = person.update(
        "Alicia".to_string().try_into().unwrap(),
        "1991-01-01".parse().unwrap(),
        user::Gender::Female,
    );
    assert_eq!(updated.id, id);
    assert_eq!(updated.created_at, created_at);
    assert_eq!(updated.name.to_string(), "Alicia");
    assert_eq!(updated.birthdate.to_string(), "1991-01-01");
}

#[test]
fn names_enforce_grapheme_count_boundaries() {
    let grapheme = "👩🏽‍💻";
    for (count, valid) in [(0, false), (1, true), (255, true), (256, false)] {
        assert_eq!(user::Name::try_from(grapheme.repeat(count)).is_ok(), valid);
        assert_eq!(
            order::detail::Name::try_from(grapheme.repeat(count)).is_ok(),
            valid
        );
    }
}

#[test]
fn an_asset_key_requires_the_exact_owner_and_a_safe_path() {
    let owner = user::Id::from("alice");
    for (value, permitted) in [
        ("asset/alice/avatar", true),
        ("tmp/alice/folder/avatar", true),
        ("asset/alice2/avatar", false),
        ("bucket/alice/avatar", false),
        ("asset/alice/../avatar", false),
        ("asset/alice//avatar", false),
        ("asset/alice/%2e%2e/avatar", false),
        ("asset/alice/a\\b", false),
        ("asset/alice/a?download", false),
    ] {
        let key = AssetKey::try_from(value.to_string()).unwrap();
        assert_eq!(key.is_owned_by(&owner), permitted, "{value}");
    }
}
