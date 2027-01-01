use super::{SubtitleServer, ass::*, okf::*, subtitle::*};
use rmcp::{ServerHandler, handler::server::wrapper::Parameters};
use std::fs;

#[test]
fn okf_tools_read_initialized_bundle_without_subtitle_registration() {
    let server = SubtitleServer::default();
    let temp = tempfile::tempdir().unwrap();
    crate::project::initialize(temp.path(), "pt-BR", false).unwrap();
    let root = temp.path().join(".agents/knowledge/pt-BR");
    let validate = || {
        server.validate_okf(Parameters(OkfArgs {
            bundle_path: root.clone(),
        }))
    };
    let report = validate().structured_content.unwrap();
    assert_eq!(report["valid"], true, "{report}");
    assert_eq!(report["concept_count"], 3);
    assert_eq!(report["warnings"], serde_json::json!([]), "{report}");
    let path = root.join("glossary.md");
    let content = fs::read_to_string(&path).unwrap() + "\n| ja | 海 | mar | series | | |\n";
    fs::write(&path, &content).unwrap();
    let result = server.search_okf(Parameters(
        serde_json::from_value(serde_json::json!({
            "bundle_path": root, "query": "海"
        }))
        .unwrap(),
    ));
    let found = result.structured_content.unwrap();
    assert_eq!(found["total"], 1, "{found}");
    assert_eq!(found["matches"][0]["path"], "glossary.md");
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
    assert!(server.editable_files.lock().unwrap().is_empty());
    fs::write(&path, content.replace("| pt-BR |", "| es-ES |")).unwrap();
    let mismatch = validate().structured_content.unwrap();
    assert_eq!(mismatch["structure_valid"], true);
    assert_eq!(mismatch["valid"], false);
    fs::write(path, "---\ntype: [\n---\n").unwrap();
    assert_eq!(validate().structured_content.unwrap()["valid"], false);
}

#[test]
fn initialize_project_defaults_to_pt_br_and_reports_errors() {
    let server = SubtitleServer::default();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("New project");
    let request =
        |args| server.initialize_project(Parameters(serde_json::from_value(args).unwrap()));
    let unsupported =
        request(serde_json::json!({"project_path": root, "target_language": "zz-XX"}));
    assert_eq!(unsupported.is_error, Some(true));
    assert!(!root.exists());

    let result = request(serde_json::json!({"project_path": root}));
    let output = result.structured_content.unwrap();
    assert_eq!(output["target_language"], "pt-BR");
    assert_eq!(output["dry_run"], false);
    assert_eq!(output["agents_md"], "created");
    assert!(root.join("AGENTS.md").is_file());
    assert!(root.join(".agents/languages/pt-BR.md").is_file());
    assert!(root.join(".agents/references/journal.md").is_file());
    assert!(root.join(".agents/references/knowledge.md").is_file());
    assert!(root.join(".agents/knowledge/pt-BR/glossary.md").is_file());
    assert!(
        root.join(".agents/references/journal-template.md")
            .is_file()
    );
    assert!(!root.join("journal.md").exists());
    assert!(server.editable_files.lock().unwrap().is_empty());
}

#[test]
fn grouped_signs_share_a_size_and_ignore_dialogue_without_writes() {
    if !std::process::Command::new("ffmpeg")
        .arg("-filters")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("labels.ass");
    let path = file.to_str().unwrap();
    crate::subtitle::create_ass(
        path,
        &crate::subtitle::AssTemplateOptions {
            title: "Labels".into(),
            play_res_x: 640,
            play_res_y: 360,
            font_name: "Arial".into(),
            font_size: Some(24),
        },
    )
    .unwrap();
    let mut data = fs::read_to_string(&file).unwrap();
    let style = data
        .lines()
        .find(|line| line.starts_with("Style: Default,"))
        .unwrap();
    data = data.replace(
        style,
        &format!("{style}\n{}", style.replace("Default,", "SIGN,")),
    );
    for (style, text) in [
        ("SIGN", "a"),
        ("SIGN", "sample label"),
        ("Default", r"{\an5\pos(160,180)}Dialogue"),
    ] {
        data.push_str(&format!(
            "Dialogue: 0,0:00:01.00,0:00:02.00,{style},,0,0,0,,{text}\n"
        ));
    }
    fs::write(&file, &data).unwrap();
    let revision = serde_json::to_value(
        crate::subtitle::get_event_with_context(path, 1, false, &[], 500).unwrap(),
    )
    .unwrap();
    let server = SubtitleServer::default();
    let make = |x| {
        server.analyze_typesetting(Parameters(
            serde_json::from_value(serde_json::json!({
                "ass_path":path, "expected_revision":revision["revision"], "event_id":1,
                "mode":"create","min_font_size":18,"max_font_size":42,"min_scale_x":90,
                "group_targets":[
                    {"event_id":1,"target":{"x":40,"y":150,"width":240,"height":60}},
                    {"event_id":2,"target":{"x":x,"y":150,"width":156,"height":60}}
                ]
            }))
            .unwrap(),
        ))
    };
    let good = make(360);
    let result = good
        .structured_content
        .as_ref()
        .expect("Expected grouped sign proposals");
    assert_eq!(result["fits"], true, "{result}");
    let labels = &result["group_proposals"];
    assert_eq!(labels["1"], result["proposal"]);
    assert_eq!(labels["1"]["font_size"], labels["2"]["font_size"]);
    assert!(
        labels["2"]["raw_text"]
            .as_str()
            .unwrap()
            .ends_with("SAMPLE LABEL")
    );
    let conflict = make(82);
    if let Some(report) = conflict.structured_content {
        assert_eq!(report["fits"], false, "{report}");
        assert!(report.get("group_proposals").is_none());
        assert!(report.get("proposal").is_none());
    } else {
        assert_eq!(conflict.is_error, Some(true));
    }
    assert_eq!(fs::read_to_string(file).unwrap(), data);
    assert!(server.editable_files.lock().unwrap().is_empty());
}

#[test]
fn server_identity_matches_package_metadata() {
    let info = SubtitleServer::default().get_info();
    assert_eq!(info.server_info.name, env!("CARGO_PKG_NAME"));
    assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
    assert!(info.capabilities.tools.is_some());
    assert!(info.instructions.is_some());
}

#[test]
fn mcp_edits_require_a_backup_before_editing_original() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n";
    fs::write(&source, original).unwrap();
    let source_path = source.to_str().unwrap().to_owned();
    let revision = serde_json::to_value(
        crate::subtitle::get_event_with_context(&source_path, 1, false, &[], 500).unwrap(),
    )
    .unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let server = SubtitleServer::default();
    let denied = server.replace_text(Parameters(ReplaceArgs {
        path: source_path.clone(),
        id: 1,
        expected_revision: revision.clone(),
        visible_text: "Changed".into(),
    }));
    assert_eq!(denied.is_error, Some(true));
    let denied_segment = server.replace_segment(Parameters(SegmentArgs {
        path: source_path.clone(),
        id: 1,
        expected_revision: revision.clone(),
        old_text: "Original".into(),
        new_text: "Changed".into(),
    }));
    assert_eq!(denied_segment.is_error, Some(true));
    let denied_batch = server.replace_text_batch(Parameters(BatchArgs {
        path: source_path.clone(),
        expected_revision: revision.clone(),
        edits: vec![BatchEditArgs {
            id: 1,
            visible_text: "Changed".into(),
        }],
    }));
    assert_eq!(denied_batch.is_error, Some(true));
    assert_eq!(fs::read_to_string(&source).unwrap(), original);

    let created = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
        source_path: source_path.clone(),
    }));
    assert_ne!(created.is_error, Some(true));
    let data = created.structured_content.unwrap();
    let editable_path = data["editable_path"].as_str().unwrap().to_owned();
    let backup_path = data["backup_path"].as_str().unwrap().to_owned();
    let prepared_revision = data["revision"].as_str().unwrap().to_owned();
    assert_eq!(
        std::path::Path::new(&editable_path),
        fs::canonicalize(&source_path).unwrap()
    );
    assert_eq!(fs::read_to_string(&backup_path).unwrap(), original);
    assert!(server.require_editable_file(&backup_path).is_err());
    let edited = server.clone().replace_text(Parameters(ReplaceArgs {
        path: editable_path.clone(),
        id: 1,
        expected_revision: prepared_revision,
        visible_text: "Changed".into(),
    }));
    assert_ne!(edited.is_error, Some(true));
    let autosave_path = edited.structured_content.unwrap()["autosave_path"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(fs::read_to_string(&autosave_path).unwrap(), original);
    assert!(server.require_editable_file(&autosave_path).is_err());
    assert!(fs::read_to_string(&source).unwrap().contains("Changed"));
    assert_eq!(fs::read_to_string(&backup_path).unwrap(), original);
    let next = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
        source_path: editable_path.clone(),
    }));
    assert_ne!(next.is_error, Some(true));
    let next_backup = next.structured_content.unwrap()["backup_path"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(
        std::path::Path::new(&next_backup),
        std::path::Path::new(&backup_path)
    );
    assert!(fs::read_to_string(next_backup).unwrap().contains("Changed"));
    assert!(server.require_editable_file(&editable_path).is_ok());
}

#[test]
fn mcp_group_edit_requires_backup_and_updates_all_occurrences() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.ass");
    let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\nDialogue: 0:00:03.00,0:00:04.00,Sign,{\\fnMarker}Hello\n";
    fs::write(&source, original).unwrap();
    let source_path = source.to_str().unwrap().to_owned();
    let server = SubtitleServer::default();
    let listed = server.list_text_groups(Parameters(ListGroupsArgs {
        path: source_path.clone(),
        offset: 0,
        limit: None,
        query: None,
        query_regex: false,
    }));
    assert_ne!(listed.is_error, Some(true));
    let listing = listed.structured_content.unwrap();
    assert_eq!(listing["groups"][0]["occurrences"], 2);
    let denied = server.replace_text_group(Parameters(ReplaceGroupArgs {
        path: source_path.clone(),
        group_id: 1,
        expected_revision: listing["revision"].as_str().unwrap().to_owned(),
        source_text: "Hello".into(),
        translated_text: "Olá".into(),
    }));
    assert_eq!(denied.is_error, Some(true));
    let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
        source_path: source_path.clone(),
    }));
    let backup = prepared.structured_content.unwrap();
    let editable = backup["editable_path"].as_str().unwrap();
    let changed = server.replace_text_group(Parameters(ReplaceGroupArgs {
        path: editable.to_owned(),
        group_id: 1,
        expected_revision: backup["revision"].as_str().unwrap().to_owned(),
        source_text: "Hello".into(),
        translated_text: "Olá".into(),
    }));
    assert_ne!(changed.is_error, Some(true));
    assert_eq!(
        fs::read_to_string(backup["backup_path"].as_str().unwrap()).unwrap(),
        original
    );
    assert_eq!(
        fs::read_to_string(editable).unwrap().matches("Olá").count(),
        2
    );
}

#[test]
fn empty_ass_is_registered_and_existing_destination_is_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("new.ass");
    let server = SubtitleServer::default();
    let args = CreateAssArgs {
        destination_path: destination.display().to_string(),
        title: "Untitled".into(),
        play_res_x: 1920,
        play_res_y: 1080,
        font_name: "Noto Sans CJK JP".into(),
        font_size: None,
    };
    let created = server.create_ass(Parameters(args));
    assert_ne!(created.is_error, Some(true));
    let result = created.structured_content.unwrap();
    let working = result["working_path"].as_str().unwrap();
    assert_eq!(result["total_events"], 0);
    assert!(server.require_editable_file(working).is_ok());
    let original = fs::read_to_string(working).unwrap();
    let repeated = server.create_ass(Parameters(CreateAssArgs {
        destination_path: destination.display().to_string(),
        title: "Different".into(),
        play_res_x: 1920,
        play_res_y: 1080,
        font_name: "Noto Sans CJK JP".into(),
        font_size: None,
    }));
    assert_eq!(repeated.is_error, Some(true));
    assert_eq!(fs::read_to_string(working).unwrap(), original);
}

#[test]
fn create_ass_uses_lato_when_font_is_omitted() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("default.ass");
    let args: CreateAssArgs = serde_json::from_value(serde_json::json!({
        "destination_path": destination.display().to_string()
    }))
    .unwrap();
    let server = SubtitleServer::default();
    let result = server.create_ass(Parameters(args));
    assert_ne!(result.is_error, Some(true));
    let content = fs::read_to_string(destination).unwrap();
    assert!(content.contains("Style: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1"));
}

#[test]
fn mcp_inserts_from_srt_only_into_registered_ass() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.srt");
    let destination = directory.path().join("new.ass");
    fs::write(&source, "1\n00:00:01,000 --> 00:00:02,000\nこんにちは\n").unwrap();
    let created = crate::subtitle::create_ass(
        destination.to_str().unwrap(),
        &crate::subtitle::AssTemplateOptions {
            title: "Untitled".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        },
    )
    .unwrap();
    let server = SubtitleServer::default();
    let args = InsertEventsArgs {
        destination_path: created.working_path.clone(),
        expected_revision: created.revision.clone(),
        source_path: source.display().to_string(),
        source_ids: vec![1],
    };
    let denied = server.insert_events_from_source(Parameters(args));
    assert_eq!(denied.is_error, Some(true));
    assert_eq!(
        fs::read_to_string(&destination)
            .unwrap()
            .matches("Dialogue:")
            .count(),
        0
    );
    server
        .register_editable_file(&created.working_path)
        .unwrap();
    let allowed = server.insert_events_from_source(Parameters(InsertEventsArgs {
        destination_path: created.working_path,
        expected_revision: created.revision,
        source_path: source.display().to_string(),
        source_ids: vec![1],
    }));
    assert_ne!(allowed.is_error, Some(true));
    assert!(
        fs::read_to_string(&destination)
            .unwrap()
            .contains("こんにちは")
    );
}

#[test]
fn mcp_creates_ass_events_only_in_registered_files() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("new.ass");
    let server = SubtitleServer::default();
    let created = server.create_ass(Parameters(CreateAssArgs {
        destination_path: destination.display().to_string(),
        title: "Untitled".into(),
        play_res_x: 1920,
        play_res_y: 1080,
        font_name: "Lato".into(),
        font_size: None,
    }));
    assert_ne!(created.is_error, Some(true));
    let created = created.structured_content.unwrap();
    let working = created["working_path"].as_str().unwrap().to_owned();
    let revision = created["revision"].as_str().unwrap().to_owned();
    let unregistered = directory.path().join("unregistered.ass");
    fs::write(&unregistered, "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n").unwrap();
    let denied = server.create_ass_events(Parameters(CreateAssEventsArgs {
        destination_path: unregistered.display().to_string(),
        expected_revision: revision.clone(),
        events: vec![CreateAssEventArgs {
            start: "0:00:01.00".into(),
            end: "0:00:02.00".into(),
            text: "Hello".into(),
            style: None,
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
        }],
    }));
    assert_eq!(denied.is_error, Some(true));
    let allowed = server.create_ass_events(Parameters(CreateAssEventsArgs {
        destination_path: working.clone(),
        expected_revision: revision,
        events: vec![CreateAssEventArgs {
            start: "0:00:01.00".into(),
            end: "0:00:02.00".into(),
            text: "Hello".into(),
            style: None,
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
        }],
    }));
    assert_ne!(allowed.is_error, Some(true));
    let result = allowed.structured_content.unwrap();
    assert_eq!(result["events"][0]["id"], 1);
    assert!(result["autosave_path"].as_str().is_some());
    assert!(
        fs::read_to_string(working)
            .unwrap()
            .contains("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello")
    );
}

#[test]
fn mcp_ass_event_updates_require_preparation() {
    use sha2::Digest;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("existing.ass");
    let original = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Lato\n[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\n";
    fs::write(&path, original).unwrap();
    let server = SubtitleServer::default();
    let args = serde_json::json!({
        "path": path.display().to_string(),
        "expected_revision": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
        "patches": [{"id": 1, "start": "0:00:01.20"}]
    });
    let denied =
        server.update_ass_events(Parameters(serde_json::from_value(args.clone()).unwrap()));
    assert_eq!(denied.is_error, Some(true));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
        source_path: path.display().to_string(),
    }));
    assert_ne!(prepared.is_error, Some(true));
    let allowed = server.update_ass_events(Parameters(serde_json::from_value(args).unwrap()));
    assert_ne!(allowed.is_error, Some(true));
    assert!(fs::read_to_string(path).unwrap().contains("0:00:01.20"));
}

#[test]
fn complementary_placement_preserves_source_and_returns_only_lettering() {
    use serde_json::json;
    use std::process::Command;

    if !Command::new("ffmpeg")
        .arg("-filters")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(" ass "))
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("card.mkv");
    let file = dir.path().join("labels.ass");
    let filter = "color=white:size=480x270:rate=25:duration=1,drawbox=x=80:y=90:w=60:h=24:color=black:t=fill,drawbox=x=340:y=90:w=60:h=24:color=black:t=fill,drawbox=x=110:y=126:w=34:h=36:color=black:t=fill";
    assert!(
        Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", filter, "-c:v", "ffv1"])
            .arg(&video)
            .status()
            .unwrap()
            .success()
    );
    let path = file.to_str().unwrap();
    crate::subtitle::create_ass(
        path,
        &crate::subtitle::AssTemplateOptions {
            title: "Labels".into(),
            play_res_x: 480,
            play_res_y: 270,
            font_name: "Arial".into(),
            font_size: Some(20),
        },
    )
    .unwrap();
    let mut script = fs::read_to_string(path).unwrap();
    let style = script
        .lines()
        .find(|s| s.starts_with("Style: Default,"))
        .unwrap();
    script = script.replace(
        style,
        &format!("{style}\n{}", style.replace("Default,", "SIGN,")),
    );
    for (style, text) in [
        ("SIGN", "day"),
        ("SIGN", "night"),
        ("Default", r"{\an5\pos(110,148)}Speech"),
    ] {
        script.push_str(&format!(
            "Dialogue: 0,0:00:00.00,0:00:00.96,{style},,0,0,0,,{text}\n"
        ));
    }
    script.push_str("Dialogue: 0,0:00:02.00,0:00:03.00,SIGN,,0,0,0,,{\\an5\\pos(115,135)\\q2\\fs12\\fsp1}EARLIER\n");
    fs::write(path, &script).unwrap();
    let revision =
        serde_json::to_value(crate::subtitle::inspect_ass(path).unwrap()).unwrap()["revision"]
            .clone();
    let server = SubtitleServer::default();
    let run = |mut options: serde_json::Value| {
        options.as_object_mut().unwrap().extend(
            json!({
                "ass_path":path,"expected_revision":revision,"event_id":1,"mode":"create",
                "video_path":video,"complementary":true
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        server
            .analyze_typesetting(Parameters(serde_json::from_value(options).unwrap()))
            .structured_content
            .unwrap()
    };
    let left = json!({"x":50,"y":80,"width":120,"height":44});
    let right = json!({"x":310,"y":80,"width":120,"height":44});
    let single = run(json!({"target":left}));
    assert_eq!(single["fits"], true, "{single}");
    assert_eq!(single["source_target"], left);
    let recurring = run(json!({"target":left,"reference_id":4}));
    assert_eq!(recurring["fits"], true, "{recurring}");
    let raw = recurring["proposal"]["raw_text"].as_str().unwrap();
    assert!(
        raw.contains(r"\pos(115,135)") && raw.contains(r"\fs12\fsp1") && raw.ends_with("DAY"),
        "{raw}"
    );
    let smaller = run(json!({"target":left,"reference_id":4,"max_font_size":10}));
    assert_eq!(smaller["proposal"]["font_size"], 10, "{smaller}");
    assert!(
        smaller["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("reduced reference size"))
    );
    assert!(single.get("mask").is_none());
    assert!(
        single["proposal"]["raw_text"]
            .as_str()
            .unwrap()
            .ends_with("DAY")
    );
    let plan = run(json!({"batch":[
        {"event_id":1,"mask_target":left,"group":"time"},
        {"event_id":2,"mask_target":right,"group":"time"}
    ]}));
    assert_eq!(plan["fits"], true, "{plan}");
    let labels = &plan["batch_results"];
    let day = &labels["1"];
    assert!(day["appearance"].get("outline_rgb").is_none(), "{day}");
    assert!(
        day["proposal"]["raw_text"]
            .as_str()
            .unwrap()
            .contains(r"\bord0")
    );
    assert!(labels["2"]["appearance"].get("outline_rgb").is_none());
    assert_eq!(day["target"]["y"], labels["2"]["target"]["y"]);
    assert!(day["target"]["y"].as_u64().unwrap() < 80);
    assert_eq!(
        day["target"]["x"].as_u64().unwrap() + day["target"]["width"].as_u64().unwrap() / 2,
        110
    );
    assert_eq!(
        labels["1"]["proposal"]["font_size"],
        labels["2"]["proposal"]["font_size"]
    );
    for (id, source) in [("1", left.clone()), ("2", right)] {
        let label = &labels[id];
        assert_eq!(label["source_target"], source);
        assert!(label.get("mask").is_none());
        let b = &label["bounds"];
        let disjoint = |axis: &str, length: &str| {
            let x = b[axis].as_u64().unwrap();
            let a = source[axis].as_u64().unwrap();
            x + b[length].as_u64().unwrap() <= a || a + source[length].as_u64().unwrap() <= x
        };
        assert!(disjoint("x", "width") || disjoint("y", "height"));
    }
    let full_frame = json!({"x":0,"y":0,"width":480,"height":270});
    let fallback = run(json!({"target":full_frame}));
    assert_eq!(fallback["fits"], true, "{fallback}");
    let target = &fallback["target"];
    assert_eq!(
        target["x"].as_u64().unwrap() + target["width"].as_u64().unwrap() / 2,
        240
    );
    assert!(target["y"].as_u64().unwrap() < 20, "{fallback}");
    assert!(
        fallback["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|warning| { warning.as_str().unwrap().contains("top-center placement") })
    );
    for invalid in [
        json!({"target":left,"reference_id":2}),
        json!({"target":left,"reference_id":3}),
        json!({"target":left,"reference_id":4,"min_font_size":16}),
        json!({"target":left,"generate_mask":true}),
        json!({"target":left,"track_motion":true}),
    ] {
        let result = run(invalid);
        assert!(
            result.get("error").is_some() || result["fits"] == false,
            "{result}"
        );
        assert!(result.get("proposal").is_none());
    }
    assert_eq!(fs::read_to_string(path).unwrap(), script);
    assert!(server.editable_files.lock().unwrap().is_empty());
}

#[test]
fn mcp_timing_analysis_and_apply_require_preparation() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("timing.ass");
    let original = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:04.21,0:00:05.13,Default,,0,0,0,,Hello\n";
    fs::write(&path, original).unwrap();
    let server = SubtitleServer::default();
    let analyzed = server.analyze_timing(Parameters(
        serde_json::from_value(serde_json::json!({
            "path": path.display().to_string(),
            "fps": "24000/1001",
            "shot_boundary_frames": [100, 124]
        }))
        .unwrap(),
    ));
    assert_ne!(analyzed.is_error, Some(true));
    let analysis = analyzed.structured_content.unwrap();
    let revision = analysis["revision"].as_str().unwrap().to_owned();
    let proposal = &analysis["proposals"][0];
    assert_eq!(proposal["proposed_start_frame"], 100);
    assert_eq!(proposal["proposed_end_frame"], 124);

    let apply_args = serde_json::json!({
        "path": path.display().to_string(),
        "expected_revision": revision,
        "patches": [{
            "id": proposal["id"],
            "start": proposal["proposed_start"],
            "end": proposal["proposed_end"]
        }]
    });
    let denied = server.apply_timing(Parameters(
        serde_json::from_value(apply_args.clone()).unwrap(),
    ));
    assert_eq!(denied.is_error, Some(true));

    let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
        source_path: path.display().to_string(),
    }));
    assert_ne!(prepared.is_error, Some(true));

    let allowed = server.apply_timing(Parameters(serde_json::from_value(apply_args).unwrap()));
    assert_ne!(allowed.is_error, Some(true));
}
