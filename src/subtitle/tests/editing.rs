use super::*;

#[test]
fn edit_preserves_unrelated_bytes_and_tags() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.ass");
    let original = "\u{feff}[Script Info]\r\nTitle: sample\r\n[Events]\r\nFormat: Layer, Start, End, Style, Text\r\nDialogue: 0,0:00:01.00,0:00:02.00,Default,{\\i1}Hello {\\i0}world\\Nagain\r\nComment: 0,0:00:01.00,0:00:02.00,Default,ignore\r\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert_eq!(before.event.visible_text, "Hello {1}world\\Nagain");
    replace_text(name, 1, &before.revision, "Olá {1}mundo\\Nnovamente").unwrap();
    let result = fs::read_to_string(&path).unwrap();
    assert_eq!(
        result,
        original.replace("Hello {\\i0}world\\Nagain", "Olá {\\i0}mundo\\Nnovamente")
    );
    assert!(replace_text(name, 1, &before.revision, "Outro {1}texto\\Nfim").is_err());
}

#[test]
fn replace_segment_changes_only_one_visible_ass_span() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("segment.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,{\\i1}First {\\i0}target and tail\nDialogue: 0:00:03.00,0:00:04.00,Default,Other\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert_eq!(before.event.visible_text, "First {1}target and tail");
    replace_segment(name, 1, &before.revision, "target", "result").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("{\\i0}target", "{\\i0}result")
    );
    let after = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(replace_segment(name, 1, &before.revision, "result", "again").is_err());
    assert!(replace_segment(name, 1, &after.revision, "First result", "Broken").is_err());
    assert!(replace_segment(name, 1, &after.revision, "i0", "i1").is_err());
    assert_eq!(after.event.visible_text, "First {1}result and tail");
}

#[test]
fn replace_segment_rejects_repeated_and_overlapping_matches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repeated.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,banana\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(replace_segment(name, 1, &before.revision, "ana", "x").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn replace_segment_edits_plain_srt_cue() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("segment.srt");
    let original = "1\r\n00:00:01,000 --> 00:00:02,000\r\nFirst line\r\nSecond line\r\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    replace_segment(name, 1, &before.revision, "Second", "Final").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("Second line", "Final line")
    );
}

#[test]
fn batch_is_atomic_and_uses_one_revision() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("batch.ass");
    let original = "[Events]\r\nFormat: Layer, Start, End, Style, Text\r\nDialogue: 0,0:00:01.00,0:00:02.00,Default,First\r\nDialogue: 0,0:00:02.00,0:00:03.00,Default,{\\i1}Hello {\\i0}world\\Nagain\r\nDialogue: 0,0:00:03.00,0:00:04.00,Default,Last\r\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let revision = get_event_with_context(name, 1, false, &[], 500)
        .unwrap()
        .revision;
    let invalid = [
        TextEdit {
            id: 1,
            visible_text: "Primeira".into(),
        },
        TextEdit {
            id: 2,
            visible_text: "Olá mundo\\Nnovamente".into(),
        },
    ];
    assert!(replace_text_batch(name, &revision, &invalid).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let valid = [
        TextEdit {
            id: 2,
            visible_text: "Olá {1}mundo\\Nnovamente".into(),
        },
        TextEdit {
            id: 1,
            visible_text: "Primeira".into(),
        },
    ];
    let result = replace_text_batch(name, &revision, &valid).unwrap();
    assert_eq!(
        result
            .events
            .iter()
            .map(|event| event.id)
            .collect::<Vec<_>>(),
        vec![2, 1]
    );
    let expected = original
        .replace("First", "Primeira")
        .replace("Hello {\\i0}world\\Nagain", "Olá {\\i0}mundo\\Nnovamente");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert!(replace_text_batch(name, &revision, &valid).is_err());
    let duplicate = [
        TextEdit {
            id: 1,
            visible_text: "A".into(),
        },
        TextEdit {
            id: 1,
            visible_text: "B".into(),
        },
    ];
    assert!(replace_text_batch(name, &result.revision, &duplicate).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn real_fixture_is_readable() {
    let path = ass_fixture();
    let doc = Document::open(&path).unwrap();
    assert!(doc.events.len() > 100);
    assert!(!doc.events[0].raw_text.is_empty());
}

#[test]
fn edit_copy_of_real_fixture() {
    let source = ass_fixture();
    let original = fs::read(&source).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy.ass");
    fs::write(&copy, &original).unwrap();
    let name = copy.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    let replacement = before.event.visible_text.replacen("Higasa", "Test", 1);
    assert_ne!(replacement, before.event.visible_text);
    replace_text(name, 1, &before.revision, &replacement).unwrap();
    let edited = fs::read(&copy).unwrap();
    assert_eq!(fs::read(&source).unwrap(), original);
    let source_doc = Document::open(&source).unwrap();
    let first = &source_doc.events[0];
    let mut expected = source_doc.content[..first.text_range.start].to_owned();
    expected.push_str(&first.raw_text.replacen("Higasa", "Test", 1));
    expected.push_str(&source_doc.content[first.text_range.end..]);
    assert_eq!(hash(&edited), hash(expected.as_bytes()));
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![1],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: false,
    };
    let report = serde_json::to_value(
        audit_subtitle(
            source.to_str().unwrap(),
            name,
            &source_doc.revision,
            &hash(&edited),
            &policy,
            false,
            0,
            20,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(report["total_changed_events"], 1);
    assert_eq!(report["non_dialogue_changed"], false);
    assert_eq!(report["event_order_status"], "unchanged_by_non_text_fields");
    assert!(report["policy_violations"].as_array().unwrap().is_empty());
}
