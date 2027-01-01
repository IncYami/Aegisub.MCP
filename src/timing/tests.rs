use super::{analysis::format_ass_time_us, *};
use crate::subtitle::Document;
use crate::subtitle::{AssTemplateOptions, create_ass, insert_events_from_source};
use crate::video::timeline::*;
use std::fs;
use std::path::PathBuf;

#[test]
fn snaps_22_frame_line_to_24_frame_scene_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("scene.ass");
    let created = create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Scene Test".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();

    let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
    // Scene is frames [100, 124) = 24 frames.
    // Line is frames [101, 123) = 22 frames (1 frame late on start, 1 frame early on end).
    let line_start = format_ass_time_us(timeline.boundary_timestamp_us(101));
    let line_end = format_ass_time_us(timeline.boundary_timestamp_us(123));

    let created_events = crate::subtitle::create_ass_events(
        ass_path.to_str().unwrap(),
        &created.revision,
        &[crate::subtitle::NewAssEvent {
            start: line_start,
            end: line_end,
            style: Some("Default".to_owned()),
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
            text: "Test line in 24-frame scene".to_owned(),
        }],
    )
    .unwrap();

    let analysis = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            fps: Some("24000/1001".to_owned()),
            shot_boundary_frames: vec![100, 124],
            start_window_frames: 4,
            end_window_frames: 4,
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(analysis.proposals.len(), 1);
    let proposal = &analysis.proposals[0];
    assert_eq!(proposal.original_start_frame, 101);
    assert_eq!(proposal.original_end_frame, 123);
    assert_eq!(proposal.proposed_start_frame, 100);
    assert_eq!(proposal.proposed_end_frame, 124);
    assert_eq!(
        proposal.rules_applied,
        vec!["snap_start_to_shot", "snap_end_to_shot"]
    );

    let _applied = apply_timing(
        ass_path.to_str().unwrap(),
        &created_events.revision,
        &[TimingPatch {
            id: proposal.id,
            start: proposal.proposed_start.clone(),
            end: proposal.proposed_end.clone(),
        }],
    )
    .unwrap();
    let updated_doc = Document::open(&ass_path).unwrap();
    assert_eq!(
        updated_doc.events[0].start,
        format_ass_time_us(timeline.boundary_timestamp_us(100))
    );
    assert_eq!(
        updated_doc.events[0].end,
        format_ass_time_us(timeline.boundary_timestamp_us(124))
    );
}

#[test]
fn closes_short_gaps_and_respects_internal_shot_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("gaps.ass");
    let created = create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Gap Test".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();
    let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
    crate::subtitle::create_ass_events(
        ass_path.to_str().unwrap(),
        &created.revision,
        &[
            // Event 1: [10, 30), Event 2: [32, 60) -> 2-frame gap, no shot boundary -> should close!
            crate::subtitle::NewAssEvent {
                start: format_ass_time_us(timeline.frame_start_us(10)),
                end: format_ass_time_us(timeline.frame_start_us(30)),
                style: Some("Default".to_owned()),
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
                text: "Line 1".to_owned(),
            },
            // Event 2: [32, 60), Event 3: [63, 90) -> 3-frame gap, but shot boundary at 61 -> must NOT close!
            crate::subtitle::NewAssEvent {
                start: format_ass_time_us(timeline.frame_start_us(32)),
                end: format_ass_time_us(timeline.frame_start_us(60)),
                style: Some("Default".to_owned()),
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
                text: "Line 2".to_owned(),
            },
            crate::subtitle::NewAssEvent {
                start: format_ass_time_us(timeline.frame_start_us(63)),
                end: format_ass_time_us(timeline.frame_start_us(90)),
                style: Some("Default".to_owned()),
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
                text: "Line 3".to_owned(),
            },
        ],
    )
    .unwrap();

    let analysis = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            fps: Some("24000/1001".to_owned()),
            shot_boundary_frames: vec![61],
            start_window_frames: 1,
            end_window_frames: 0,
            max_gap_frames: 3,
            target_gap_frames: 0,
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(analysis.proposals.len(), 1);
    assert_eq!(analysis.proposals[0].id, 1);
    assert_eq!(analysis.proposals[0].proposed_end_frame, 32);
    assert_eq!(analysis.proposals[0].rules_applied, vec!["close_short_gap"]);
}

#[test]
fn skips_karaoke_transforms_drawings_and_non_default_styles() {
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("skips.ass");
    let content = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\nStyle: Sign,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:03.00,Default,,0,0,0,,{\\k50}Ka{\\k50}ra\nDialogue: 0,0:00:04.00,0:00:06.00,Default,,0,0,0,,{\\p1}m 0 0 l 10 10{\\p0}\nDialogue: 0,0:00:07.00,0:00:09.00,Sign,,0,0,0,,Signboard\n";
    fs::write(&ass_path, content).unwrap();

    let analysis = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            fps: Some("24".to_owned()),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(analysis.analyzed_events, 0);
    assert_eq!(analysis.skipped.len(), 3);
    assert_eq!(analysis.skipped[0].reason, "karaoke_or_transform");
    assert_eq!(analysis.skipped[1].reason, "drawing_event");
    assert_eq!(analysis.skipped[2].reason, "filtered_style");
}

#[test]
fn analyzes_vfr_timecodes_and_keyframes_files() {
    let dir = tempfile::tempdir().unwrap();
    let tc_path = dir.path().join("timecodes.txt");
    let kf_path = dir.path().join("keyframes.txt");
    let ass_path = dir.path().join("vfr.ass");

    // 10 frames at 50ms each: 0, 50, 100, ..., 450, then 100ms each: 550, 650, ...
    let mut tc = String::from("# timecode format v2\n");
    for i in 0..10 {
        tc.push_str(&format!("{}\n", i * 50));
    }
    for i in 0..10 {
        tc.push_str(&format!("{}\n", 500 + i * 100));
    }
    fs::write(&tc_path, tc).unwrap();
    fs::write(&kf_path, "# keyframe format v1\nFPS: 23.976\n2\n12\n").unwrap();

    let created = create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "VFR Test".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();
    crate::subtitle::create_ass_events(
        ass_path.to_str().unwrap(),
        &created.revision,
        &[crate::subtitle::NewAssEvent {
            start: "0:00:00.15".to_owned(), // frame 3 (150ms), 1 frame after keyframe 2 (100ms)
            end: "0:00:00.60".to_owned(),   // frame 11 (600ms), 1 frame before keyframe 12 (700ms)
            style: Some("Default".to_owned()),
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
            text: "VFR line".to_owned(),
        }],
    )
    .unwrap();

    let analysis = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            timecodes_path: Some(tc_path.to_str().unwrap().to_owned()),
            keyframes_path: Some(kf_path.to_str().unwrap().to_owned()),
            start_window_frames: 2,
            end_window_frames: 2,
            min_duration_ms: 200,
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(analysis.timeline_source, "timecodes_v2");
    assert_eq!(analysis.shot_boundary_count, 2);
    assert_eq!(analysis.proposals.len(), 1);
    assert_eq!(analysis.proposals[0].proposed_start_frame, 2);
    assert_eq!(analysis.proposals[0].proposed_end_frame, 12);
    assert_eq!(analysis.proposals[0].proposed_start, "0:00:00.08");
    assert_eq!(analysis.proposals[0].proposed_end, "0:00:00.65");
}

#[test]
fn analyzes_netflix_srt_fixture_for_2_frame_gaps() {
    let srt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("【推しの子】.S03E25.入れ込み.WEBRip.Netflix.ja[cc].srt");
    if !srt_path.exists() {
        return;
    }
    let analysis = analyze_timing(
        srt_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            fps: Some("24000/1001".to_owned()),
            max_gap_frames: 3,
            target_gap_frames: 0,
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(analysis.format, "srt");
    assert!(analysis.total_events > 100);
    // Cues 3 -> 4 (00:00:15,598 -> 00:00:15,682) and 5 -> 6 (00:00:20,311 -> 00:00:20,395) have 2-frame gaps!
    assert!(
        analysis
            .proposals
            .iter()
            .any(|p| p.id == 3 && p.rules_applied == vec!["close_short_gap"])
    );
    assert!(
        analysis
            .proposals
            .iter()
            .any(|p| p.id == 5 && p.rules_applied == vec!["close_short_gap"])
    );

    // Also verify importing cues 3 and 4 into a new ASS and applying the timing proposal works atomically.
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("imported.ass");
    let created = create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Oshi no Ko".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();
    let inserted = insert_events_from_source(
        ass_path.to_str().unwrap(),
        &created.revision,
        srt_path.to_str().unwrap(),
        &[3, 4],
    )
    .unwrap();
    let ass_analysis = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            fps: Some("24000/1001".to_owned()),
            max_gap_frames: 3,
            target_gap_frames: 0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ass_analysis.proposals.len(), 1);
    let p = &ass_analysis.proposals[0];
    let _applied = apply_timing(
        ass_path.to_str().unwrap(),
        &inserted.revision,
        &[TimingPatch {
            id: p.id,
            start: p.proposed_start.clone(),
            end: p.proposed_end.clone(),
        }],
    )
    .unwrap();
    let updated_doc = Document::open(&ass_path).unwrap();
    assert_eq!(updated_doc.events[0].end, "0:00:15.66");
}

#[test]
fn uses_sibling_keyframes_cache_for_video_without_probing() {
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("episode.ass");
    let video_path = dir.path().join("episode.m2ts");
    fs::write(&video_path, b"dummy video bytes").unwrap();

    let created = create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Cache Test".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();
    let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
    crate::subtitle::create_ass_events(
        ass_path.to_str().unwrap(),
        &created.revision,
        &[crate::subtitle::NewAssEvent {
            start: format_ass_time_us(timeline.boundary_timestamp_us(101)),
            end: format_ass_time_us(timeline.boundary_timestamp_us(123)),
            text: "Cached scene line".to_owned(),
            style: None,
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
        }],
    )
    .unwrap();

    let meta = video_cache_meta(&ass_path, &video_path).unwrap();
    let mut times_us = Vec::with_capacity(200);
    for f in 0..200 {
        times_us.push(timeline.frame_start_us(f));
    }
    save_cached_timecodes(&meta, &times_us).unwrap();
    save_cached_keyframes(&meta, 0.35, &[100, 124]).unwrap();

    let result = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            video_path: Some(video_path.to_str().unwrap().to_owned()),
            ..Default::default()
        },
    )
    .unwrap();

    let shared = VideoTimeline::load(&ass_path, &video_path).unwrap();
    assert!(shared.cache_hit());
    assert_eq!(shared.scene_boundaries(), &[100, 124]);
    assert_eq!(shared.frame_count(), times_us.len());
    assert_eq!(result.timeline_source, "keyframes_cache_timecodes");
    assert_eq!(
        result.keyframes_cache_path.as_deref(),
        Some(meta.keyframes_file.to_str().unwrap())
    );
    assert_eq!(
        result.timecodes_cache_path.as_deref(),
        Some(meta.timecodes_file.to_str().unwrap())
    );
    assert_eq!(result.proposals.len(), 1);
    assert_eq!(result.proposals[0].proposed_start_frame, 100);
    assert_eq!(result.proposals[0].proposed_end_frame, 124);
}

#[cfg(unix)]
#[test]
fn rejects_symlink_keyframes_directory() {
    let dir = tempfile::tempdir().unwrap();
    let ass_path = dir.path().join("episode.ass");
    let video_path = dir.path().join("episode.m2ts");
    let target_dir = dir.path().join("real_target");
    fs::create_dir(&target_dir).unwrap();
    fs::write(&video_path, b"dummy video").unwrap();
    std::os::unix::fs::symlink(&target_dir, dir.path().join(".keyframes")).unwrap();

    create_ass(
        ass_path.to_str().unwrap(),
        &AssTemplateOptions {
            title: "Symlink Test".to_owned(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".to_owned(),
            font_size: None,
        },
    )
    .unwrap();

    let err = analyze_timing(
        ass_path.to_str().unwrap(),
        &TimingAnalysisOptions {
            video_path: Some(video_path.to_str().unwrap().to_owned()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("real directory"));
}
