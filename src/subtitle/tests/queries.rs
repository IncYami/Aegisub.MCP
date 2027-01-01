use super::*;

#[test]
fn context_filters_offsets_and_diagnostics_use_the_same_selection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tracks.ass");
    fs::write(&path,"[Events]\nFormat: Layer, Start, End, Style, Name, Text\nDialogue: 1,0:00:02.00,0:00:03.00,Default,A,Speech\nDialogue: 2,0:00:01.00,0:00:02.00,Sign,B,Label\nDialogue: 3,0:00:01.00,0:00:02.00,Sign,C,{\\p1}m 0 0 l 10 0 10 10\n").unwrap();
    let file = path.to_str().unwrap();
    let mut tracks = [
        ContextTrack {
            name: "label".into(),
            path: file.into(),
            styles: vec!["sign".into()],
            offset_ms: 1000,
            ..Default::default()
        },
        ContextTrack {
            name: "mask".into(),
            path: file.into(),
            offset_ms: 1000,
            kind: Some("drawing".into()),
            ..Default::default()
        },
    ];
    let result = get_event_with_options(file, 1, false, false, &tracks, 0, true).unwrap();
    assert_eq!(result.context_revisions["label"], result.revision);
    let matched = result.event.contexts.unwrap();
    let label = &matched["label"][0];
    assert_eq!(
        (label.source_id, label.method, label.start.as_str()),
        (2, "exact", "0:00:01.00")
    );
    assert_eq!(label.layer.as_deref(), Some("2"));
    assert_eq!(label.name.as_deref(), Some("B"));
    assert_eq!(matched["mask"][0].source_id, 3);
    assert!(matched["mask"][0].text.is_empty());
    assert_eq!(
        result.event.context_diagnostics.unwrap()["label"].candidate_ids,
        [2]
    );
    tracks[0].styles = vec!["Default".into()];
    tracks[0].offset_ms = -1000;
    let list = list_events_with_context(file, 1, 1, None, &tracks, 0).unwrap();
    assert_eq!(list.context_revisions["label"], list.revision);
    assert_eq!(
        list.events[0].contexts.as_ref().unwrap()["label"][0].source_id,
        1
    );
    tracks[0].kind = Some("invalid".into());
    assert!(get_event_with_context(file, 1, false, &tracks, 0).is_err());
}

#[test]
fn metadata_uses_declared_fields_and_is_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meta.ass");
    fs::write(&path,"[Events]\nFormat: Name, Effect, Start, End, MarginV, MarginR, MarginL, Layer, Style, Text\nComment: A,,0:00:00.00,0:00:01.00,0,0,0,0,Default,X\nDialogue: Actor,fx,0:00:01.00,0:00:02.00,0012,0002,0030,5,Default,{\\i1}Hi, there\n").unwrap();
    let file = path.to_str().unwrap();
    let plain = get_event_with_context(file, 1, false, &[], 0).unwrap();
    assert!(plain.event.metadata.is_none());
    let single = get_event_with_options(file, 1, false, true, &[], 0, false).unwrap();
    let list = list_events_filtered(
        file,
        0,
        1,
        &[],
        0,
        &EventFilters {
            include_metadata: true,
            ..Default::default()
        },
    )
    .unwrap();
    for e in [&single.event, &list.events[0]] {
        assert!(e.raw_text.is_none());
        let m = e.metadata.as_ref().unwrap();
        assert_eq!(
            [
                &m.layer,
                &m.name,
                &m.margin_l,
                &m.margin_r,
                &m.margin_v,
                &m.effect
            ]
            .map(|v| v.as_deref().unwrap()),
            ["5", "Actor", "0030", "0002", "0012", "fx"]
        );
    }
    let srt = dir.path().join("example.srt");
    fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\nHi\n").unwrap();
    assert!(
        get_event_with_options(srt.to_str().unwrap(), 1, false, true, &[], 0, false)
            .unwrap()
            .event
            .metadata
            .is_none()
    );
}

#[test]
fn filtered_windows_and_context_diagnostics_report_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active.ass");
    let context = dir.path().join("context.ass");
    fs::write(&active, small_ass()).unwrap();
    fs::write(&context, small_ass()).unwrap();
    let filters = EventFilters {
        start_ms: Some(2500),
        end_ms: Some(4500),
        style: Some("Sign".into()),
        include_raw: true,
        diagnose_context: true,
        ..EventFilters::default()
    };
    let track = ContextTrack {
        name: "reference".into(),
        path: context.display().to_string(),
        ..Default::default()
    };
    let result =
        list_events_filtered(active.to_str().unwrap(), 0, 20, &[track], 500, &filters).unwrap();
    let value = serde_json::to_value(result).unwrap();
    assert_eq!(value["matched_events"], 1);
    assert_eq!(value["events"][0]["id"], 2);
    assert_eq!(value["events"][0]["raw_text"], "Second");
    assert_eq!(
        value["events"][0]["context_diagnostics"]["reference"]["status"],
        "exact"
    );
    let changed = EventFilters {
        changed_since_path: Some(context.display().to_string()),
        changed_since_revision: Some(hash(small_ass().as_bytes())),
        ..EventFilters::default()
    };
    assert_eq!(
        list_events_filtered(active.to_str().unwrap(), 0, 20, &[], 500, &changed)
            .unwrap()
            .matched_events,
        0
    );
}

#[test]
fn context_alignment_is_many_to_many_and_conservative() {
    let dir = tempfile::tempdir().unwrap();
    let master = dir.path().join("master.ass");
    let context = dir.path().join("context.ass");
    fs::write(&master, "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,First\nDialogue: 0:00:02.00,0:00:03.00,Default,Second\nDialogue: 0:00:04.00,0:00:05.00,Default,Third\n").unwrap();
    fs::write(&context, "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:03.00,Default,{\\i1}Whole\\Nsentence\nDialogue: 0:00:03.95,0:00:04.05,Default,Weak overlap\nDialogue: 0:00:05.05,0:00:05.15,Default,Nearby\n").unwrap();
    let tracks = [ContextTrack {
        name: "ja-JP".into(),
        path: context.to_str().unwrap().into(),
        ..Default::default()
    }];
    let master_path = master.to_str().unwrap();
    for id in [1, 2] {
        let result = get_event_with_context(master_path, id, false, &tracks, 500).unwrap();
        let matches = &result.event.contexts.unwrap()["ja-JP"];
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].source_id, 1);
        assert_eq!(matches[0].text, "Whole sentence");
    }
    let third = get_event_with_context(master_path, 3, false, &tracks, 500).unwrap();
    assert!(third.event.contexts.unwrap()["ja-JP"].is_empty());
}

#[test]
fn srt_multiline_edit_preserves_timing_bom_and_line_endings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.srt");
    let original = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\nFirst line\r\nSecond line\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nLater\r\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let before = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert_eq!(before.event.visible_text, "First line\nSecond line");
    assert!(before.event.editable);
    assert_eq!(
        serde_json::to_value(&before.event).unwrap()["format"],
        "srt"
    );
    assert!(replace_text(name, 1, &before.revision, "Bad\n\ncue").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let edited = replace_text(name, 1, &before.revision, "New\nWords").unwrap();
    assert!(edited.autosave_path.ends_with("Z.AUTOSAVE.srt"));
    assert_eq!(fs::read_to_string(&edited.autosave_path).unwrap(), original);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("First line\r\nSecond line", "New\r\nWords")
    );
}

#[test]
fn vtt_cues_and_mixed_format_contexts() {
    let dir = tempfile::tempdir().unwrap();
    let master = dir.path().join("master.ass");
    let srt = dir.path().join("context.srt");
    let vtt = dir.path().join("context.vtt");
    fs::write(&master, "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Master\n").unwrap();
    fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\nSRT context\n").unwrap();
    let original_vtt = "WEBVTT - Sample\n\nNOTE internal note\nignored\n\nSTYLE\n::cue { color: white; }\n\ncue-1\n00:01.000 --> 00:02.000 align:start\nVTT context\n\n00:03.000 --> 00:04.000\n<i>Styled &amp; cue</i>\n";
    fs::write(&vtt, original_vtt).unwrap();
    let tracks = [
        ContextTrack {
            name: "srt".into(),
            path: srt.to_str().unwrap().into(),
            ..Default::default()
        },
        ContextTrack {
            name: "vtt".into(),
            path: vtt.to_str().unwrap().into(),
            ..Default::default()
        },
    ];
    let result = get_event_with_context(master.to_str().unwrap(), 1, false, &tracks, 500).unwrap();
    let contexts = result.event.contexts.unwrap();
    assert_eq!(contexts["srt"][0].text, "SRT context");
    assert_eq!(contexts["vtt"][0].text, "VTT context");
    let name = vtt.to_str().unwrap();
    let first = get_event_with_context(name, 1, false, &[], 500).unwrap();
    assert_eq!(serde_json::to_value(&first.event).unwrap()["format"], "vtt");
    assert!(first.event.editable);
    replace_text(name, 1, &first.revision, "Updated VTT").unwrap();
    assert_eq!(
        fs::read_to_string(&vtt).unwrap(),
        original_vtt.replace("VTT context", "Updated VTT")
    );
    let srt_track = [ContextTrack {
        name: "srt".into(),
        path: srt.to_str().unwrap().into(),
        ..Default::default()
    }];
    let vtt_master = get_event_with_context(name, 1, false, &srt_track, 500).unwrap();
    assert_eq!(
        vtt_master.event.contexts.unwrap()["srt"][0].text,
        "SRT context"
    );
    let styled = get_event_with_context(name, 2, false, &[], 500).unwrap();
    assert!(!styled.event.editable);
    assert_eq!(styled.event.visible_text, "Styled & cue");
    assert!(replace_text(name, 2, &styled.revision, "Changed").is_err());
    let malformed = dir.path().join("missing_separator.vtt");
    fs::write(&malformed, "WEBVTT\n00:01.000 --> 00:02.000\nText\n").unwrap();
    assert!(Document::open(&malformed).is_err());
}

#[test]
fn groups_identical_text_across_styles_and_applies_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("groups.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\nDialogue: 0:00:02.00,0:00:03.00,Default,Other\nDialogue: 0:00:03.00,0:00:04.00,Sign,{\\fnMarker}Hello\nDialogue: 0:00:04.00,0:00:05.00,Sign,{\\i1}Hello{\\i0}\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let groups = list_text_groups(name, 0, 50, None, false).unwrap();
    assert_eq!(groups.total_events, 4);
    assert_eq!(groups.total_groups, 2);
    assert_eq!(groups.groups[0].source_text, "Hello");
    assert_eq!(groups.groups[0].occurrences, 3);
    assert!(groups.groups[0].automatic_apply);
    assert_eq!(
        groups.groups[0]
            .members
            .iter()
            .map(|member| member.id)
            .collect::<Vec<_>>(),
        vec![1, 3, 4]
    );
    let changed = replace_text_group(name, 1, &groups.revision, "Hello", "Olá").unwrap();
    assert_eq!(changed.events.len(), 3);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original
            .replace(",Hello\n", ",Olá\n")
            .replace("}Hello", "}Olá")
    );
    assert!(replace_text_group(name, 1, &groups.revision, "Hello", "Again").is_err());
}

#[test]
fn group_edit_rejects_ambiguous_internal_tags_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("groups.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\nDialogue: 0:00:03.00,0:00:04.00,Sign,Hel{\\c&HFFFFFF&}lo\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let groups = list_text_groups(name, 0, 50, None, false).unwrap();
    assert_eq!(groups.groups.len(), 1);
    assert!(!groups.groups[0].automatic_apply);
    assert_eq!(
        groups.groups[0].members[1].group_apply_reason,
        Some("internal_override_tags")
    );
    assert!(replace_text_group(name, 1, &groups.revision, "Hello", "Olá").is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn regex_query_filters_visible_text_and_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clitics.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Vou-me embora\nDialogue: 0:00:02.00,0:00:03.00,Default,Guarda-chuva novo\nDialogue: 0:00:03.00,0:00:04.00,Default,Disse-lhe a verdade\n";
    fs::write(&path, original).unwrap();
    let name = path.to_str().unwrap();
    let substring = list_events_filtered(
        name,
        0,
        50,
        &[],
        500,
        &EventFilters {
            query: Some("-".into()),
            ..EventFilters::default()
        },
    )
    .unwrap();
    assert_eq!(substring.matched_events, 3);
    let clitics = list_events_filtered(
        name,
        0,
        50,
        &[],
        500,
        &EventFilters {
            query: Some("-(me|lhe)\\b".into()),
            query_regex: true,
            ..EventFilters::default()
        },
    )
    .unwrap();
    assert_eq!(clitics.matched_events, 2);
    assert_eq!(clitics.events[0].visible_text, "Vou-me embora");
    assert_eq!(clitics.events[1].visible_text, "Disse-lhe a verdade");
    assert!(
        list_events_filtered(
            name,
            0,
            50,
            &[],
            500,
            &EventFilters {
                query: Some("([".into()),
                query_regex: true,
                ..EventFilters::default()
            }
        )
        .is_err()
    );
    let groups_substring = list_text_groups(name, 0, 50, Some("-"), false).unwrap();
    assert_eq!(groups_substring.matched_groups, 3);
    let groups_regex = list_text_groups(name, 0, 50, Some("-(me|lhe)\\b"), true).unwrap();
    assert_eq!(groups_regex.matched_groups, 2);
    assert!(list_text_groups(name, 0, 50, Some("(["), true).is_err());
}
