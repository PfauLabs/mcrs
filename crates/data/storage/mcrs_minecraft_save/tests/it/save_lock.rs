use mcrs_minecraft_save::{SaveError, SaveLock};

#[test]
fn a_held_save_cannot_be_taken_again_until_its_lock_drops() {
    let root = std::env::temp_dir().join(format!("mcrs-save-lock-{}", uuid::Uuid::new_v4()));
    let dir = root.join("world");
    assert!(!SaveLock::is_held(&dir).unwrap());

    let lock = SaveLock::take(&dir).unwrap();
    assert!(SaveLock::is_held(&dir).unwrap());
    assert!(matches!(SaveLock::take(&dir), Err(SaveError::Locked { dir: named }) if named == dir));
    assert!(
        SaveLock::is_held(&dir).unwrap(),
        "a failed take keeps the lock"
    );

    drop(lock);
    assert!(!SaveLock::is_held(&dir).unwrap());
    assert_eq!(
        std::fs::read(dir.join("session.lock")).unwrap(),
        [0xE2, 0x98, 0x83]
    );
    drop(SaveLock::take(&dir).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_shared_lock_stops_a_writer_but_not_another_reader() {
    let root = std::env::temp_dir().join(format!("mcrs-save-share-{}", uuid::Uuid::new_v4()));
    let dir = root.join("world");
    std::fs::create_dir_all(&dir).unwrap();
    assert!(SaveLock::share(&dir).unwrap().is_none());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);

    let writer = SaveLock::take(&dir).unwrap();
    assert!(matches!(SaveLock::share(&dir), Err(SaveError::Locked { dir: named }) if named == dir));
    drop(writer);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(
            dir.join("session.lock"),
            std::fs::Permissions::from_mode(0o444),
        )
        .unwrap();
    }
    let first = SaveLock::share(&dir)
        .unwrap()
        .expect("the lock file exists");
    let second = SaveLock::share(&dir)
        .unwrap()
        .expect("the lock file exists");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(
            dir.join("session.lock"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
    }
    assert!(matches!(SaveLock::take(&dir), Err(SaveError::Locked { dir: named }) if named == dir));
    drop(first);
    assert!(SaveLock::is_held(&dir).unwrap());

    drop(second);
    drop(SaveLock::take(&dir).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}
