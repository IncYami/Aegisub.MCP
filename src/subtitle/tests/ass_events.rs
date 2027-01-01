use super::*;

#[test]
fn ass_field_and_tag_updates_are_atomic_and_auditable() {
    let dir = tempfile::tempdir().unwrap();
    let baseline = dir.path().join("baseline.ass");
    let active = dir.path().join("active.ass");
    fs::write(&baseline, small_ass()).unwrap();
    fs::write(&active, small_ass()).unwrap();
    let revision = hash(small_ass().as_bytes());
    let mut valid = ass_patch(1);
    valid.start = Some("0:00:01.20".into());
    valid.end = Some("0:00:02.40".into());
    valid.raw_text = Some("{\\pos(100,200)\\fnLato\\c&HFFFFFF&}Olá\\Nmundo".into());
    let mut invalid = ass_patch(2);
    invalid.layer = Some("-1".into());
    assert!(update_ass_events(active.to_str().unwrap(), &revision, &[valid, invalid]).is_err());
    assert_eq!(fs::read_to_string(&active).unwrap(), small_ass());
    let mut invalid_tag = ass_patch(1);
    invalid_tag.raw_text = Some("{\\pos(unknown,200)}Hello\\Nworld".into());
    assert!(update_ass_events(active.to_str().unwrap(), &revision, &[invalid_tag]).is_err());
    assert_eq!(fs::read_to_string(&active).unwrap(), small_ass());
    let mut valid = ass_patch(1);
    valid.start = Some("0:00:01.20".into());
    valid.end = Some("0:00:02.40".into());
    valid.raw_text = Some("{\\pos(100,200)\\fnLato\\c&HFFFFFF&}Olá\\Nmundo".into());
    let updated = update_ass_events(active.to_str().unwrap(), &revision, &[valid]).unwrap();
    let value = serde_json::to_value(&updated).unwrap();
    assert_eq!(value["changes"].as_array().unwrap().len(), 3);
    assert!(
        fs::read_to_string(&active)
            .unwrap()
            .contains("Comment: keep this")
    );
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: false,
    };
    let audit = audit_subtitle(
        baseline.to_str().unwrap(),
        active.to_str().unwrap(),
        &revision,
        value["revision"].as_str().unwrap(),
        &policy,
        false,
        0,
        50,
    )
    .unwrap();
    let report = serde_json::to_value(audit).unwrap();
    assert_eq!(report["total_changed_events"], 1);
    assert_eq!(report["event_order_status"], "indeterminate");
    assert!(!report["policy_violations"].as_array().unwrap().is_empty());
    assert_eq!(report["differences"][0]["baseline_id"], 1);
    assert_eq!(report["differences"][0]["tags_changed"], true);
    assert!(
        audit_subtitle(
            baseline.to_str().unwrap(),
            active.to_str().unwrap(),
            &revision,
            "stale",
            &policy,
            false,
            0,
            50
        )
        .is_err()
    );
}

#[test]
fn ass_move_delete_and_restore_preserve_other_lines() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active.ass");
    fs::write(&active, small_ass()).unwrap();
    let revision = hash(small_ass().as_bytes());
    let moved = move_ass_event(active.to_str().unwrap(), &revision, 3, Some(1)).unwrap();
    let moved_value = serde_json::to_value(&moved).unwrap();
    let moved_revision = moved_value["revision"].as_str().unwrap();
    let moved_text = fs::read_to_string(&active).unwrap();
    assert!(moved_text.find("Third").unwrap() < moved_text.find("Hello").unwrap());
    assert!(moved_text.contains("Comment: keep this"));
    let baseline = dir.path().join("baseline.ass");
    fs::write(&baseline, small_ass()).unwrap();
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: false,
    };
    let order_report = serde_json::to_value(
        audit_subtitle(
            baseline.to_str().unwrap(),
            active.to_str().unwrap(),
            &revision,
            moved_revision,
            &policy,
            true,
            0,
            50,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(order_report["event_order_status"], "changed");
    assert_eq!(order_report["moved_events"][0]["baseline_id"], 1);
    assert_eq!(order_report["added_ids"].as_array().unwrap().len(), 0);
    assert_eq!(order_report["removed_ids"].as_array().unwrap().len(), 0);
    assert_eq!(
        order_report["unchanged_text_ids"].as_array().unwrap().len(),
        3
    );
    let reordered_filter = EventFilters {
        changed_since_path: Some(baseline.display().to_string()),
        changed_since_revision: Some(revision.clone()),
        ..EventFilters::default()
    };
    assert!(
        list_events_filtered(active.to_str().unwrap(), 0, 20, &[], 500, &reordered_filter).is_err()
    );
    let deleted = delete_ass_events(active.to_str().unwrap(), moved_revision, &[2]).unwrap();
    let deleted_value = serde_json::to_value(&deleted).unwrap();
    assert_eq!(deleted_value["remaining_events"], 2);
    assert!(
        !fs::read_to_string(&active)
            .unwrap()
            .contains("Hello\\Nworld")
    );
    let moved_baseline = dir.path().join("moved-baseline.ass");
    fs::write(&moved_baseline, &moved_text).unwrap();
    let deletion_report = serde_json::to_value(
        audit_subtitle(
            moved_baseline.to_str().unwrap(),
            active.to_str().unwrap(),
            moved_revision,
            deleted_value["revision"].as_str().unwrap(),
            &policy,
            false,
            0,
            50,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(deletion_report["removed_ids"], serde_json::json!([2]));
    assert_eq!(deletion_report["added_ids"], serde_json::json!([]));
    assert!(
        !deletion_report["policy_violations"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let restored = restore_ass_version(
        active.to_str().unwrap(),
        deleted_value["revision"].as_str().unwrap(),
        deleted_value["autosave_path"].as_str().unwrap(),
    )
    .unwrap();
    let restored_value = serde_json::to_value(restored).unwrap();
    assert_eq!(restored_value["revision"], moved_revision);
    assert_eq!(fs::read_to_string(&active).unwrap(), moved_text);
}

#[test]
fn direct_ass_event_creation_uses_reordered_format_and_preserves_tags() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("direct.ass");
    let original = "\u{feff}[Script Info]\r\nTitle: direct\r\n[V4+ Styles]\r\nFormat: Name, Fontname, Fontsize\r\nStyle: Default,Arial,20\r\n[Events]\r\nFormat: Start, End, Style, Layer, Name, MarginL, MarginR, MarginV, Effect, Text\r\nComment: untouched\r\n";
    fs::write(&path, original).unwrap();
    let revision = hash(original.as_bytes());
    let mut event = direct_event(
        "0:00:01.20",
        "0:00:02.30",
        "{\\unknownTag7}Hello, world\\Nnext",
    );
    event.layer = Some("2".to_owned());
    event.name = Some("actor".to_owned());
    event.margin_l = Some("10".to_owned());
    event.margin_r = Some("20".to_owned());
    event.margin_v = Some("30".to_owned());
    event.effect = Some("Banner;3;0;100".to_owned());
    let result = create_ass_events(path.to_str().unwrap(), &revision, &[event]).unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.events[0].id, 1);
    assert_eq!(
        result.events[0].raw_text.as_deref(),
        Some("{\\unknownTag7}Hello, world\\Nnext")
    );
    let contents = fs::read_to_string(path).unwrap();
    assert!(contents.contains("Dialogue: 0:00:01.20,0:00:02.30,Default,2,actor,10,20,30,Banner;3;0;100,{\\unknownTag7}Hello, world\\Nnext\r\n"));
    assert!(contents.starts_with('\u{feff}'));
    assert!(contents.contains("Comment: untouched\r\n"));
}

#[test]
fn direct_ass_event_creation_rejects_invalid_batch_and_stale_revision_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("direct.ass");
    let original = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n[Events]\nFormat: Layer, Start, End, Style, Text\n";
    fs::write(&path, original).unwrap();
    let revision = hash(original.as_bytes());
    let valid = direct_event("0:00:01.00", "0:00:02.00", "Valid");
    let invalid = direct_event("0:00:02.00", "0:00:03.00", "nested {a{b}} and unmatched }");
    assert!(create_ass_events(path.to_str().unwrap(), &revision, &[valid, invalid]).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let event = direct_event("0:00:01.00", "0:00:02.00", "Valid");
    assert!(create_ass_events(path.to_str().unwrap(), "stale", &[event]).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let mut negative_layer = direct_event("0:00:01.00", "0:00:02.00", "Negative layer");
    negative_layer.layer = Some("-1".to_owned());
    assert!(create_ass_events(path.to_str().unwrap(), &revision, &[negative_layer]).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn direct_ass_event_creation_rejects_supplied_field_missing_from_format() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("direct.ass");
    let original = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n[Events]\nFormat: Start, End, Style, Text\n";
    fs::write(&path, original).unwrap();
    let revision = hash(original.as_bytes());
    let mut event = direct_event("0:00:01.00", "0:00:02.00", "Has name");
    event.name = Some("Actor".to_owned());
    assert!(create_ass_events(path.to_str().unwrap(), &revision, &[event]).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn pure_ass_drawings_can_be_created_and_replaced_but_mixed_or_invalid_drawings_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("drawing.ass");
    let original = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n[Events]\nFormat: Start, End, Style, Text\n";
    fs::write(&path, original).unwrap();
    let revision = hash(original.as_bytes());
    let drawing =
        "{\\an7\\pos(10,20)\\bord0\\shad0\\1c&HFFFFFF&\\p1}m 0 0 l 100 0 100 30 0 30{\\p0}";
    let event = direct_event("0:00:01.00", "0:00:02.00", drawing);
    let created = create_ass_events(path.to_str().unwrap(), &revision, &[event]).unwrap();
    assert_eq!(created.events[0].raw_text.as_deref(), Some(drawing));
    let created_revision = created.revision;
    let mut patch = ass_patch(1);
    let changed = "{\\pos(15,25)\\p1}m 0 0 l 80 0 80 40 0 40{\\p0}";
    patch.raw_text = Some(changed.to_owned());
    let updated = update_ass_events(path.to_str().unwrap(), &created_revision, &[patch]).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains(changed));
    let updated_revision = serde_json::to_value(&updated).unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut invalid = ass_patch(1);
    invalid.raw_text = Some("{\\p1}m 0 0 l 1 nope 3 4{\\p0}".to_owned());
    assert!(update_ass_events(path.to_str().unwrap(), &updated_revision, &[invalid]).is_err());
    let mut mixed = ass_patch(1);
    mixed.raw_text = Some("{\\p1}m 0 0 l 10 0{\\p0}caption".to_owned());
    assert!(update_ass_events(path.to_str().unwrap(), &updated_revision, &[mixed]).is_err());
    let before = fs::read(&path).unwrap();
    for raw in [
        r"{\p1}m 0 0 l 12{\p0}",
        r"{\p1}l 1 2{\p0}",
        r"{\p1}m 0 0 c{\p0}",
        r"{\p1}m 0 0 l 1 2",
        r"{\pos(x,2)\p1}m 0 0 l 1 2{\p0}",
        "Caption",
    ] {
        let mut patch = ass_patch(1);
        patch.raw_text = Some(raw.into());
        assert!(update_ass_events(path.to_str().unwrap(), &updated_revision, &[patch]).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn creates_empty_ass_with_configured_base_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("translation.ass");
    let options = AssTemplateOptions {
        title: "Monogatari Translation".into(),
        play_res_x: 1280,
        play_res_y: 720,
        font_name: "Noto Sans CJK JP".into(),
        font_size: None,
    };
    let created = create_ass(destination.to_str().unwrap(), &options).unwrap();
    assert_eq!(created.total_events, 0);
    assert_eq!(
        std::path::Path::new(&created.working_path),
        fs::canonicalize(&destination).unwrap()
    );
    let output = fs::read_to_string(&destination).unwrap();
    assert_eq!(created.revision, hash(output.as_bytes()));
    assert!(output.contains("[Script Info]\n"));
    assert!(output.contains("Title: Monogatari Translation\n"));
    assert!(output.contains("ScriptType: v4.00+\n"));
    assert!(output.contains("PlayResX: 1280\nPlayResY: 720\n"));
    assert!(output.contains("[V4+ Styles]\n"));
    assert!(output.contains("Style: Default,Noto Sans CJK JP,53,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,2.50,1.50,2,80,80,40,1"));
    assert!(output.contains("[Events]\n"));
    assert!(!output.contains("Dialogue:"));
    let listed = list_events_with_context(&created.working_path, 0, 50, None, &[], 500).unwrap();
    assert_eq!(listed.total_events, 0);
    assert!(create_ass(destination.to_str().unwrap(), &options).is_err());
    assert_eq!(fs::read_to_string(&destination).unwrap(), output);
}

#[test]
fn ass_creation_rejects_invalid_options_without_creating_output() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("translation.ass");
    let mut options = AssTemplateOptions {
        title: "Untitled".into(),
        play_res_x: 1920,
        play_res_y: 1080,
        font_name: "Noto Sans CJK JP".into(),
        font_size: None,
    };
    options.play_res_x = 0;
    assert!(create_ass(destination.to_str().unwrap(), &options).is_err());
    options.play_res_x = 1920;
    options.font_name = "Bad,Font".into();
    assert!(create_ass(destination.to_str().unwrap(), &options).is_err());
    options.font_name = "Noto Sans CJK JP".into();
    options.title = "Bad\nTitle".into();
    assert!(create_ass(destination.to_str().unwrap(), &options).is_err());
    assert!(!destination.exists());
    options.title = "Untitled".into();
    let autosave = dir.path().join(".autosave");
    fs::create_dir(&autosave).unwrap();
    let inside_autosave = autosave.join("translation.ass");
    assert!(create_ass(inside_autosave.to_str().unwrap(), &options).is_err());
    assert!(!inside_autosave.exists());
}

#[test]
fn inserts_srt_cues_into_created_ass_and_then_translates_them() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("japanese.srt");
    let destination = dir.path().join("translation.ass");
    let original = "\u{feff}1\r\n00:00:01,234 --> 00:00:02,345\r\nこんにちは、世界。\r\n二行目\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n次の字幕\r\n";
    fs::write(&source, original).unwrap();
    let created = create_ass(
        destination.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Translation".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        },
    )
    .unwrap();
    let inserted = insert_events_from_source(
        &created.working_path,
        &created.revision,
        source.to_str().unwrap(),
        &[1, 2],
    )
    .unwrap();
    assert_eq!(inserted.events.len(), 2);
    assert_eq!(inserted.events[0].id, 1);
    assert_eq!(
        inserted.events[0].visible_text,
        "こんにちは、世界。\\N二行目"
    );
    assert_eq!(inserted.source_revision, hash(original.as_bytes()));
    assert_eq!(
        hash(&fs::read(&inserted.autosave_path).unwrap()),
        created.revision
    );
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    let output = fs::read_to_string(&destination).unwrap();
    assert!(
        output.contains(
            "Dialogue: 0,0:00:01.23,0:00:02.35,Default,,0,0,0,,こんにちは、世界。\\N二行目"
        )
    );
    assert!(output.contains("Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,次の字幕"));
    assert!(
        insert_events_from_source(
            &created.working_path,
            &created.revision,
            source.to_str().unwrap(),
            &[1]
        )
        .is_err()
    );
    replace_text(
        &created.working_path,
        1,
        &inserted.revision,
        "Olá, mundo.\\NSegunda linha",
    )
    .unwrap();
    assert!(
        fs::read_to_string(&destination)
            .unwrap()
            .contains("Olá, mundo.\\NSegunda linha")
    );
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
}

#[test]
fn insertion_rejects_invalid_batch_without_changing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("styled.srt");
    let destination = dir.path().join("translation.ass");
    fs::write(&source, "1\n00:00:01,000 --> 00:00:02,000\nPlain\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>Styled</i>\n").unwrap();
    let created = create_ass(
        destination.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Untitled".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        },
    )
    .unwrap();
    let before = fs::read_to_string(&destination).unwrap();
    assert!(
        insert_events_from_source(
            &created.working_path,
            &created.revision,
            source.to_str().unwrap(),
            &[1, 2]
        )
        .is_err()
    );
    assert!(
        insert_events_from_source(
            &created.working_path,
            &created.revision,
            source.to_str().unwrap(),
            &[1, 1]
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&destination).unwrap(), before);
}

#[test]
fn inserts_vtt_and_ass_events_without_changing_sources() {
    let dir = tempfile::tempdir().unwrap();
    let vtt = dir.path().join("source.vtt");
    let ass = dir.path().join("source.ass");
    let destination = dir.path().join("translation.ass");
    let vtt_text = "WEBVTT\n\n00:01.005 --> 00:02.010\nFirst line\nSecond line\n";
    let ass_text = "[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:03.00,0:00:04.00,Other,{\\i1}Tagged{\\i0} text\n";
    fs::write(&vtt, vtt_text).unwrap();
    fs::write(&ass, ass_text).unwrap();
    let created = create_ass(
        destination.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Untitled".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        },
    )
    .unwrap();
    let first = insert_events_from_source(
        &created.working_path,
        &created.revision,
        vtt.to_str().unwrap(),
        &[1],
    )
    .unwrap();
    assert_eq!(first.events[0].visible_text, "First line\\NSecond line");
    let second = insert_events_from_source(
        &created.working_path,
        &first.revision,
        ass.to_str().unwrap(),
        &[1],
    )
    .unwrap();
    assert_eq!(second.events[0].id, 2);
    assert_eq!(second.events[0].visible_text, "Tagged{1} text");
    let output = fs::read_to_string(&destination).unwrap();
    assert!(
        output
            .contains("Dialogue: 0,0:00:01.00,0:00:02.01,Default,,0,0,0,,First line\\NSecond line")
    );
    assert!(
        output
            .contains("Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\i1}Tagged{\\i0} text")
    );
    assert_eq!(fs::read_to_string(vtt).unwrap(), vtt_text);
    assert_eq!(fs::read_to_string(ass).unwrap(), ass_text);
}

#[test]
fn bom_before_events_section_is_parsed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bom.ass");
    fs::write(&path, "\u{feff}[Events]\r\nFormat: Start, End, Style, Text\r\nDialogue: 0:00:01.00,0:00:02.00,Default,Visible\r\n").unwrap();
    let document = Document::open(&path).unwrap();
    assert_eq!(document.events.len(), 1);
    assert_eq!(document.events[0].raw_text, "Visible");
}
