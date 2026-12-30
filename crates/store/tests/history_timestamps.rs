use store::HistoryStore;
use ymc_core::timestamps::iso_from_millis;

#[test]
fn load_save_normalizes_numeric_played_at() {
    let fixture = include_str!("fixtures/numeric-history.json");
    let dir = std::env::temp_dir().join(format!("ymc-hist-ts-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("history.json");
    std::fs::write(&path, fixture).unwrap();

    let store = HistoryStore::open_at(&path);
    let entries = store.load().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].played_at, iso_from_millis(1_798_654_487_000));

    store.push(entries[0].track.clone(), 500).unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(
        raw.contains("T") && raw.contains('Z'),
        "saved history should emit ISO-8601, got {raw}"
    );
    assert!(
        !raw.contains("\"1798654487\""),
        "numeric epoch strings must not survive a save: {raw}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
