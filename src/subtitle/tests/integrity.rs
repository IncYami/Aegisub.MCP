use super::*;

#[test]
fn audit_reports_other_sections_and_rejects_stale_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let baseline = dir.path().join("baseline.ass");
    let edited = dir.path().join("edited.ass");
    fs::write(&baseline, small_ass()).unwrap();
    let changed = small_ass().replace("Title: Test", "Title: Changed");
    fs::write(&edited, &changed).unwrap();
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: false,
    };
    let report = serde_json::to_value(
        audit_subtitle(
            baseline.to_str().unwrap(),
            edited.to_str().unwrap(),
            &hash(small_ass().as_bytes()),
            &hash(changed.as_bytes()),
            &policy,
            false,
            0,
            20,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(report["non_dialogue_changed"], true);
    assert_eq!(
        report["non_dialogue_sections"][0]["section"],
        "[Script Info]"
    );
    assert_eq!(report["total_changed_events"], 0);
    assert!(!report["policy_violations"].as_array().unwrap().is_empty());
    assert!(
        audit_subtitle(
            baseline.to_str().unwrap(),
            edited.to_str().unwrap(),
            "stale",
            &hash(changed.as_bytes()),
            &policy,
            false,
            0,
            20
        )
        .is_err()
    );
}

#[test]
fn preparation_preserves_timestamped_originals_and_edits_subtitle() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.ass");
    let original = "\u{feff}[Events]\r\nFormat: Start, End, Style, Text\r\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\r\n";
    fs::write(&source, original).unwrap();
    let prepared = prepare_subtitle(source.to_str().unwrap()).unwrap();
    assert_eq!(
        std::path::Path::new(&prepared.editable_path),
        fs::canonicalize(&source).unwrap()
    );
    assert_eq!(prepared.total_events, 1);
    let original_copy = std::path::Path::new(&prepared.backup_path);
    assert_eq!(
        original_copy.parent().unwrap(),
        fs::canonicalize(dir.path().join(".autosave")).unwrap()
    );
    let name = original_copy.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("source.20"));
    assert!(name.ends_with("Z.ORIGINAL.ass"));
    assert_eq!(fs::read_to_string(original_copy).unwrap(), original);
    assert!(prepare_subtitle(original_copy.to_str().unwrap()).is_err());
    let changed =
        replace_text(&prepared.editable_path, 1, &prepared.revision, "Translated").unwrap();
    assert!(fs::read_to_string(&source).unwrap().contains("Translated"));
    assert_eq!(fs::read_to_string(original_copy).unwrap(), original);
    let autosave = std::path::Path::new(&changed.autosave_path);
    assert_eq!(
        autosave.parent().unwrap(),
        fs::canonicalize(dir.path().join(".autosave")).unwrap()
    );
    assert!(
        autosave
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("Z.AUTOSAVE.ass")
    );
    assert_eq!(fs::read_to_string(autosave).unwrap(), original);
    assert!(prepare_subtitle(autosave.to_str().unwrap()).is_err());
    let second = prepare_subtitle(source.to_str().unwrap()).unwrap();
    assert_ne!(
        std::path::Path::new(&second.backup_path),
        std::path::Path::new(&prepared.backup_path)
    );
    assert!(
        fs::read_to_string(second.backup_path)
            .unwrap()
            .contains("Translated")
    );
}

#[test]
fn restore_from_the_original_copy_brings_back_the_first_revision() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("episode.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n";
    fs::write(&source, original).unwrap();
    let prepared = prepare_subtitle(source.to_str().unwrap()).unwrap();
    let changed = replace_text(&prepared.editable_path, 1, &prepared.revision, "Changed").unwrap();
    let restored = restore_ass_version(
        &prepared.editable_path,
        &changed.revision,
        &prepared.backup_path,
    )
    .unwrap();
    let restored_value = serde_json::to_value(restored).unwrap();
    assert_eq!(restored_value["revision"], prepared.revision);
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
}

#[test]
fn each_edit_keeps_the_previous_version_in_autosave() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("episode.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n";
    fs::write(&source, original).unwrap();
    let revision = Document::open(&source).unwrap().revision;
    let first = replace_text(source.to_str().unwrap(), 1, &revision, "First").unwrap();
    let first_content = fs::read_to_string(&source).unwrap();
    let second = replace_text(source.to_str().unwrap(), 1, &first.revision, "Second").unwrap();

    assert_eq!(fs::read_to_string(&first.autosave_path).unwrap(), original);
    assert_eq!(
        fs::read_to_string(&second.autosave_path).unwrap(),
        first_content
    );
    assert_ne!(
        std::path::Path::new(&first.autosave_path),
        std::path::Path::new(&second.autosave_path)
    );
    assert!(fs::read_to_string(&source).unwrap().contains("Second"));
    assert!(replace_text(source.to_str().unwrap(), 1, &revision, "Stale").is_err());
    let count = fs::read_dir(dir.path().join(".autosave"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(".AUTOSAVE.ass")
        })
        .count();
    assert_eq!(count, 2);
}

#[test]
fn editing_fails_without_a_safe_autosave_directory() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("episode.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n";
    fs::write(&source, original).unwrap();
    fs::write(dir.path().join(".autosave"), "not a directory").unwrap();
    let revision = Document::open(&source).unwrap().revision;

    assert!(replace_text(source.to_str().unwrap(), 1, &revision, "Changed").is_err());
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
}

#[test]
fn simultaneous_edits_from_one_revision_cannot_overwrite_each_other() {
    use std::sync::{Arc, Barrier};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("concurrent.ass");
    fs::write(&path, "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n").unwrap();
    let name = path.to_str().unwrap().to_owned();
    let revision = get_event_with_context(&name, 1, false, &[], 500)
        .unwrap()
        .revision;
    let barrier = Arc::new(Barrier::new(3));
    let handles = ["First", "Second"].map(|text| {
        let barrier = Arc::clone(&barrier);
        let name = name.clone();
        let revision = revision.clone();
        std::thread::spawn(move || {
            barrier.wait();
            replace_text(&name, 1, &revision, text).is_ok()
        })
    });
    barrier.wait();
    let results = handles.map(|handle| handle.join().unwrap());
    assert_eq!(results.into_iter().filter(|success| *success).count(), 1);
}

#[test]
fn audit_summarizes_unchanged_text_ids_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let baseline = dir.path().join("baseline.ass");
    let edited = dir.path().join("edited.ass");
    fs::write(&baseline, small_ass()).unwrap();
    fs::write(&edited, small_ass().replace("Third", "Changed")).unwrap();
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: false,
    };
    let edited_revision = hash(small_ass().replace("Third", "Changed").as_bytes());
    let summary = serde_json::to_value(
        audit_subtitle(
            baseline.to_str().unwrap(),
            edited.to_str().unwrap(),
            &hash(small_ass().as_bytes()),
            &edited_revision,
            &policy,
            false,
            0,
            20,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(summary["total_changed_events"], 1);
    assert_eq!(summary["unchanged_text_count"], 2);
    assert!(summary.get("unchanged_text_ids").is_none());
    let full = serde_json::to_value(
        audit_subtitle(
            baseline.to_str().unwrap(),
            edited.to_str().unwrap(),
            &hash(small_ass().as_bytes()),
            &edited_revision,
            &policy,
            true,
            0,
            20,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(full["unchanged_text_ids"], serde_json::json!([1, 2]));
}
