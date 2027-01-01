use super::*;

#[test]
fn replace_segment_rebuilds_supported_gradient() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gradient_segment.ass");
    fs::write(&path, "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,{\\c&HFFFFFF&}A{\\c&HAAAAAA&}B{\\c&H555555&}C{\\c&H000000&}D\n").unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    replace_segment(name, 1, &before.revision, "BC", "XYZ").unwrap();
    let after = get_event_with_context(name, 1, true, &[], 500).unwrap();
    assert_eq!(after.event.visible_text, "AXYZD");
    assert!(after.event.raw_text.unwrap().ends_with("{\\c&H000000&}D"));
}

#[test]
fn static_color_gradient_is_rebuilt() {
    assert!(is_drawing("{\\p01}m 0 0 l 2 2{\\p0}Caption"));
    assert!(!is_drawing("{\\pos(10,20)}Caption"));
    let gradient = "{\\c&HFFFFFF&}A{\\c&HAAAAAA&}B{\\c&H555555&}C{\\c&H000000&}D";
    assert!(is_per_character_effect(gradient));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("effect.ass");
    let original = format!(
        "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,{gradient}\n"
    );
    fs::write(&path, &original).unwrap();
    let name = path.to_str().unwrap();
    let event = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(event.event.editable);
    assert_eq!(event.event.visible_text, "ABCD");
    assert_eq!(event.event.read_only_reason, None);
    replace_text(name, 1, &event.revision, "WXYZQ").unwrap();
    let updated = get_event_with_context(name, 1, true, &[], 500).unwrap();
    assert_eq!(updated.event.visible_text, "WXYZQ");
    let raw = updated.event.raw_text.unwrap();
    assert_eq!(raw.matches("\\c").count(), 5);
    assert!(raw.starts_with("{\\c&HFFFFFF&}W"));
    assert!(raw.ends_with("{\\c&H000000&}Q"));
    replace_text(name, 1, &updated.revision, "Novo").unwrap();
    let updated_again = get_event_with_context(name, 1, true, &[], 500).unwrap();
    assert_eq!(updated_again.event.visible_text, "Novo");
    let raw_again = updated_again.event.raw_text.unwrap();
    assert_eq!(raw_again.matches("\\c").count(), 4);
    assert!(raw_again.starts_with("{\\c&HFFFFFF&}N"));
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .starts_with("[Events]\nFormat:")
    );
}

#[test]
fn gradient_inherits_first_character_color_from_event_style() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inherited_color.ass");
    let original = concat!(
        "[V4+ Styles]\n",
        "Format: Fontname, Name, PrimaryColour\n",
        "Style: Lato,Sign,&H00F8F8F8\n",
        "[Events]\n",
        "Format: Start, End, Style, Text\n",
        "Dialogue: 0:00:01.00,0:00:02.00,Sign,",
        "{\\pos(960,500)}A",
        "{\\c&H000000&}B{\\c&H555555&}C",
        "{\\c&HAAAAAA&}D{\\c&HFFFFFF&}E\n"
    );
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(before.event.editable);
    replace_text(name, 1, &before.revision, "VWXYZQ").unwrap();
    let after = get_event_with_context(name, 1, true, &[], 500).unwrap();
    let raw = after.event.raw_text.unwrap();
    assert!(raw.starts_with("{\\pos(960,500)}{\\c&HF8F8F8&}V"));
    assert!(!raw.starts_with("{\\pos(960,500)}{\\c&H000000&}"));
    assert!(raw.ends_with("{\\c&HFFFFFF&}Q"));
    assert!(after.event.editable);
}

#[test]
fn gradient_with_unknown_inherited_color_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing_style.ass");
    let original = concat!(
        "[Events]\nFormat: Start, End, Style, Text\n",
        "Dialogue: 0:00:01.00,0:00:02.00,Unknown,",
        "{\\pos(960,500)}A{\\c&H000000&}B",
        "{\\c&H555555&}C{\\c&HAAAAAA&}D{\\c&HFFFFFF&}E\n"
    );
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let event = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(!event.event.editable);
    assert_eq!(
        event.event.read_only_reason,
        Some("unsupported_per_character_effect")
    );
    assert!(replace_text(name, 1, &event.revision, "VWXYZQ").is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn gradient_uses_explicit_primary_color_alias_before_style() {
    let original = concat!(
        "{\\1c&HF8F8F8&}A{\\c&H000000&}B",
        "{\\c&H555555&}C{\\c&HAAAAAA&}D{\\c&HFFFFFF&}E"
    );
    let rebuilt = GradientPlan::parse(original)
        .unwrap()
        .rebuild("VWXYZ")
        .unwrap();
    assert!(rebuilt.starts_with("{\\1c&HF8F8F8&}V"));
    assert!(rebuilt.contains("{\\c&H000000&}W"));
}

#[test]
fn numeric_gradient_uses_keyframes_and_unsupported_transforms_stay_read_only() {
    let original = concat!(
        "{\\pos(960,411)\\xshad1}H",
        "{*\\xshad0.8}o{*\\xshad0.6}n{*\\xshad0.4}e",
        "{*\\xshad0.2}d {*\\xshad-0.2}S{*\\xshad-0.4}t",
        "{*\\xshad-0.6}o{*\\xshad-0.8}r{\\xshad-1}y"
    );
    let plan = GradientPlan::parse(original).unwrap();
    assert_eq!(plan.visible_text(), "Honed Story");
    let rebuilt = plan.rebuild("Wazamonogatari").unwrap();
    assert_eq!(
        rebuilt.matches("\\xshad").count(),
        "Wazamonogatari".chars().count()
    );
    assert!(rebuilt.contains("{\\xshad0.85}"));
    assert!(rebuilt.ends_with("{\\xshad-1}i"));
    assert!(!rebuilt.contains("{*\\xshad"));
    let transformed = "{\\frz307.9\\t(24,983,\\frz387.98)}I{\\frz303.23\\t(24,983,\\frz383.31)}t{\\frz299.69}s{\\frz296.29} ";
    assert!(is_per_character_effect(transformed));
    assert!(GradientPlan::parse(transformed).is_none());
    let generated = "{\\frz0}A{*\\frz100}B{*\\frz100}C{\\frz30}D";
    let rebuilt = GradientPlan::parse(generated)
        .unwrap()
        .rebuild("VWXYZ")
        .unwrap();
    assert!(rebuilt.contains("{\\frz7.5}W"));
}

#[test]
fn animated_gradient_preserves_timing_and_rebuilds_nested_values() {
    let original = concat!(
        "{\\frz0\\t(0,100,\\frz90)}A",
        "{\\frz10\\t(0,100,\\frz100)}B",
        "{\\frz20\\t(0,100,\\frz110)}C",
        "{\\frz30\\t(0,100,\\frz120)}D"
    );
    let plan = GradientPlan::parse(original).unwrap();
    assert_eq!(plan.visible_text(), "ABCD");
    let rebuilt = plan.rebuild("WXYZQ").unwrap();
    assert!(rebuilt.starts_with("{\\frz0}{\\t(0,100,\\frz90)}W"));
    assert!(rebuilt.contains("{\\frz7.5\\t(0,100,\\frz97.5)}X"));
    assert!(rebuilt.ends_with("{\\frz30\\t(0,100,\\frz120)}Q"));
    assert_eq!(rebuilt.matches("\\t(0,100,").count(), 5);
    let repeated = GradientPlan::parse(&rebuilt)
        .unwrap()
        .rebuild("Novo")
        .unwrap();
    assert_eq!(repeated.matches("\\t(0,100,").count(), 4);
    assert!(repeated.ends_with("{\\frz30\\t(0,100,\\frz120)}o"));
}

#[test]
fn header_transform_values_do_not_replace_static_gradient_stops() {
    let original = concat!(
        "{\\frz307.9\\t(24,983,\\frz387.98\\bord5)}A",
        "{\\frz327.9}B{\\frz347.9}C{\\frz367.9}D"
    );
    let plan = GradientPlan::parse(original).unwrap();
    let rebuilt = plan.rebuild("WXYZQ").unwrap();
    assert!(rebuilt.starts_with("{\\frz307.9\\t(24,983,\\frz387.98\\bord5)}W"));
    assert!(rebuilt.contains("{\\frz322.9}X"));
    assert!(rebuilt.ends_with("{\\frz367.9}Q"));
    assert_eq!(rebuilt.matches("\\t(24,983,").count(), 1);
}

#[test]
fn animated_gradient_is_editable_through_file_api() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animated.ass");
    let original = concat!(
        "[Events]\nFormat: Start, End, Style, Text\n",
        "Dialogue: 0:00:01.00,0:00:02.00,Default,",
        "{\\frz0\\t(0,100,\\frz90)}A",
        "{\\frz10\\t(0,100,\\frz100)}B",
        "{\\frz20\\t(0,100,\\frz110)}C",
        "{\\frz30\\t(0,100,\\frz120)}D\n"
    );
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert!(before.event.editable);
    assert_eq!(before.event.visible_text, "ABCD");
    replace_text(name, 1, &before.revision, "WXYZQ").unwrap();
    let after = get_event_with_context(name, 1, true, &[], 500).unwrap();
    assert!(after.event.editable);
    assert_eq!(after.event.visible_text, "WXYZQ");
    assert!(
        after
            .event
            .raw_text
            .unwrap()
            .contains("\\t(0,100,\\frz97.5)")
    );
}

#[test]
fn inconsistent_animated_gradient_is_read_only() {
    let missing_transform = concat!(
        "{\\frz0\\t(0,100,\\frz90)}A",
        "{\\frz10\\t(0,100,\\frz100)}B",
        "{\\frz20}C",
        "{\\frz30\\t(0,100,\\frz120)}D"
    );
    assert!(is_per_character_effect(missing_transform));
    assert!(GradientPlan::parse(missing_transform).is_none());
    let changed_timing = missing_transform.replace("{\\frz20}C", "{\\frz20\\t(0,200,\\frz110)}C");
    assert!(GradientPlan::parse(&changed_timing).is_none());
}

#[test]
fn edit_supported_gradient_in_copy_of_real_fixture() {
    let source = ass_fixture();
    let source_doc = Document::open(&source).unwrap();
    let event = source_doc
        .events
        .iter()
        .find(|event| {
            GradientPlan::parse(&event.raw_text)
                .is_some_and(|plan| !plan.visible_text().contains("\\N"))
        })
        .expect("supported gradient in real fixture");
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("gradient.ass");
    fs::copy(&source, &copy).unwrap();
    let name = copy.to_str().unwrap();
    let before = get_event_with_context(name, event.id, false, &[], 500).unwrap();
    assert!(before.event.editable);
    replace_text(name, event.id, &before.revision, "Teste").unwrap();
    let after = get_event_with_context(name, event.id, false, &[], 500).unwrap();
    assert_eq!(after.event.visible_text, "Teste");
    assert_eq!(fs::read(&source).unwrap(), source_doc.content.as_bytes());
    let edited = fs::read_to_string(&copy).unwrap();
    assert_eq!(
        &edited[..event.text_range.start],
        &source_doc.content[..event.text_range.start]
    );
    assert!(edited.ends_with(&source_doc.content[event.text_range.end..]));
    let policy = AuditPolicy {
        allowed_fields: vec!["Text".into()],
        allowed_event_ids: vec![event.id],
        allow_non_dialogue_changes: false,
        allow_event_count_changes: false,
        allow_reordering: false,
        allow_gradient_rebuild: true,
    };
    let report = serde_json::to_value(
        audit_subtitle(
            source.to_str().unwrap(),
            name,
            &source_doc.revision,
            &hash(edited.as_bytes()),
            &policy,
            false,
            0,
            20,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(report["total_changed_events"], 1);
    assert_eq!(report["differences"][0]["gradient_rebuilt"], true);
    assert!(report["policy_violations"].as_array().unwrap().is_empty());
}
