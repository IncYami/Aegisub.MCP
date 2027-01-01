use super::*;
#[test]
fn batch_ids_must_match_distinct_regions() {
    for ids in [vec![], vec![0], vec![2, 2], vec![1, 4]] {
        assert!(validate_ids(&ids, 3).is_err());
    }
    assert!(validate_ids(&[3, 1], 3).is_ok());
}

#[test]
fn libass_fits_a_new_sign_without_changing_the_script() {
    use crate::subtitle::{AssTemplateOptions, create_ass};
    if !std::process::Command::new("ffmpeg")
        .arg("-filters")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sign's [1].ass");
    let path = file.to_str().unwrap();
    create_ass(
        path,
        &AssTemplateOptions {
            title: "Sign".into(),
            play_res_x: 320,
            play_res_y: 180,
            font_name: "Arial".into(),
            font_size: Some(24),
        },
    )
    .unwrap();
    let mut content = std::fs::read_to_string(path).unwrap();
    content.push_str("Dialogue: 0,0:00:00.20,0:00:00.80,Default,,0,0,0,,Cafe\n");
    std::fs::write(path, &content).unwrap();
    let revision = crate::subtitle::ass::hash(content.as_bytes());
    let args = TypesettingArgs {
        temporal: false,
        ass_path: path.into(),
        fonts_dir: None,
        font_candidates: None,
        collision_padding: 0,
        allow_overlap_ids: vec![],
        sign_styles: vec![],
        expected_revision: revision.clone(),
        event_id: 1,
        group_targets: vec![],
        batch: None,
        mode: TypesettingMode::Create,
        video_path: None,
        track_motion: false,
        generate_mask: false,
        complementary: false,
        reference_id: None,
        mask_target: None,
        region_id: None,
        region_ids: None,
        offset_ms: 0,
        sample_ms: None,
        target: Some(TargetRect {
            x: 40,
            y: 40,
            width: 240,
            height: 80,
        }),
        min_font_size: Some(24),
        max_font_size: Some(24),
        min_scale_x: None,
    };
    let report = analyze_typesetting(args).unwrap();
    assert!(report.fits);
    assert!(report.proposal.unwrap().raw_text.ends_with("}CAFE"));
    let frames=crate::video::render_frames(serde_json::from_value(serde_json::json!({
        "ass_path":path,"expected_revision":revision,"mode":"subtitles","timestamps_ms":[199,200,800],"include_images":true
    })).unwrap()).unwrap();
    let visible: Vec<_> = frames
        .images
        .iter()
        .map(|bytes| alpha_bounds(&image::load_from_memory(bytes).unwrap().to_rgba8()).is_some())
        .collect();
    assert_eq!(visible, [false, true, false]);
    assert_eq!(std::fs::read_to_string(path).unwrap(), content);
}

#[test]
fn collisions_move_a_new_sign_or_withhold_the_proposal() {
    if !std::process::Command::new("ffmpeg")
        .arg("-filters")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overlap.ass");
    crate::subtitle::create_ass(
        path.to_str().unwrap(),
        &crate::subtitle::AssTemplateOptions {
            title: "Overlap".into(),
            play_res_x: 320,
            play_res_y: 180,
            font_name: "Arial".into(),
            font_size: Some(24),
        },
    )
    .unwrap();
    let mut script = std::fs::read_to_string(&path).unwrap();
    let events = script.find("[Events]").unwrap();
    for style in ["SIGN", "SIGNS", "TS", "Typesetting"] {
        script.insert_str(events,&format!("Style: {style},Arial,24,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n"));
    }
    script.push_str("Dialogue: 1,0:00:00.00,0:00:01.00,SIGN,,0,0,0,,Exit\n");
    script.push_str("Dialogue: 2,0:00:00.80,0:00:01.20,SIGNS,,0,0,0,,{\\an5\\pos(160,90)}BLOCK\n");
    script
        .push_str("Dialogue: 2,0:00:00.80,0:00:01.20,TS,,0,0,0,,{\\an5\\pos(160,90)}ALSO BLOCK\n");
    script.push_str(
        "Dialogue: 2,0:00:00.80,0:00:01.20,Typesetting,,0,0,0,,{\\an5\\pos(160,90)}ALSO BLOCK\n",
    );
    script
        .push_str("Dialogue: 2,0:00:00.80,0:00:01.20,Default,,0,0,0,,{\\an5\\pos(160,90)}SPEECH\n");
    script.push_str("Dialogue: 1,0:00:01.00,0:00:02.00,SIGN,,0,0,0,,{\\an5\\pos(160,90)}AFTER\n");
    std::fs::write(&path, &script).unwrap();
    let analyze = |height, allowed: Vec<usize>| {
        analyze_typesetting(serde_json::from_value(serde_json::json!({
        "ass_path":path,"expected_revision":crate::subtitle::ass::hash(script.as_bytes()),"event_id":1,
        "mode":"create","target":{"x":115,"y":90-height/2,"width":90,"height":height},
        "min_font_size":22,"max_font_size":22,"collision_padding":3,"allow_overlap_ids":allowed
    })).unwrap()).unwrap()
    };
    let blocked = analyze(32, vec![]);
    assert!(!blocked.fits && blocked.proposal.is_none());
    assert_eq!(blocked.overlaps, [2, 3, 4]);
    let shifted = analyze(140, vec![]);
    assert!(shifted.fits && shifted.overlaps.is_empty());
    assert!(!shifted.proposal.unwrap().raw_text.contains(r"\pos(160,90)"));
    assert!(
        analyze(32, vec![2, 3, 4])
            .proposal
            .unwrap()
            .raw_text
            .contains(r"\pos(160,90)")
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), script);
}
#[test]
fn alpha_is_measured_inclusively() {
    let mut img = image::RgbaImage::new(12, 10);
    assert!(alpha_bounds(&img).is_none());
    img.put_pixel(2, 3, image::Rgba([0, 0, 0, 255]));
    img.put_pixel(9, 7, image::Rgba([0, 0, 0, 1]));
    let b = alpha_bounds(&img).unwrap();
    assert_eq!((b.x, b.y, b.width, b.height), (2, 3, 8, 5));
}

#[test]
fn create_protects_existing_compositions() {
    let t = TargetRect {
        x: 20,
        y: 30,
        width: 120,
        height: 40,
    };
    let sign = r"{\pos(30,40)\fs24\bord2}Cafe";
    assert!(candidate(sign, &t, TypesettingMode::Create).is_err());
    assert!(candidate(r"{\move(1,2,3,4)}Cafe", &t, TypesettingMode::Adapt).is_err());
    let (a, b, c, _) = candidate(sign, &t, TypesettingMode::Adapt).unwrap();
    assert_eq!(format!("{a}{b}18{c}"), r"{\pos(30,40)\fs18\bord2}CAFE");
    let (a, b, c, _) = candidate(r"café\h da", &t, TypesettingMode::Create).unwrap();
    assert_eq!(
        format!("{a}{b}18{c}"),
        r"{\an5\pos(80,50)\q2\fs18}CAFÉ\h DA"
    );
    let adapted = candidate(
        r"{\pos(30,40)\fs24}ação\h teste",
        &t,
        TypesettingMode::Adapt,
    )
    .unwrap();
    assert_eq!(
        format!("{}{}18{}", adapted.0, adapted.1, adapted.2),
        r"{\pos(30,40)\fs18}AÇÃO\h TESTE"
    );
    assert_eq!(
        uppercase_visible_text(r"às\hvezes\Nação"),
        r"ÀS\hVEZES\NAÇÃO"
    );
}

#[test]
fn fixed_top_fallback_uses_static_uppercase_text_and_checks_the_target() {
    let size = (320, 180);
    let target = top_center_target(size);
    let draw = |_: usize, raw: &str, _: u64| {
        assert!(raw.contains(r"\an5\pos(160,"));
        assert!(raw.contains(r"\fs18"));
        assert!(!raw.contains(r"\move(") && !raw.contains(r"\t("));
        assert!(raw.ends_with("}LABEL"));
        let mut image = image::RgbaImage::new(size.0, size.1);
        for y in 12..20 {
            for x in 145..175 {
                image.put_pixel(x, y, image::Rgba([255; 4]));
            }
        }
        Ok(image)
    };
    let appearance = typography::complementary(std::iter::empty(), size, &target);
    let fitted = fit_fixed_top(FixedTopFit {
        id: 7,
        prefix: r"{\an5\pos(160,16)\q2",
        suffix: "}LABEL",
        lo: 18,
        hi: 18,
        sample_ms: 500,
        target: &target,
        size,
        obstacles: &[],
        pad: 0,
        appearance: &appearance,
        draw: &draw,
    })
    .unwrap()
    .unwrap();
    assert_eq!(fitted.0.id, 7);
    assert_eq!(fitted.0.font_size, 18);
    assert!(within(&fitted.1, &target));
}
