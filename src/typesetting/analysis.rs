use super::*;
use std::path::Path;

pub fn analyze_typesetting(mut args: TypesettingArgs) -> Result<TypesettingResult> {
    let path = Path::new(&args.ass_path);
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("ass"))
    {
        return Err(error("Expected an .ass file"));
    }
    let doc = Document::open(path)?;
    if doc.revision != args.expected_revision {
        return Err(error("Supply the current expected_revision"));
    }
    if let Some(scale) = args.min_scale_x
        && (!(90..=100).contains(&scale) || !matches!(args.mode, TypesettingMode::Create))
    {
        return Err(error("Only create accepts min_scale_x from 90 to 100"));
    }
    let size = frames::play_res(&doc.content)?;
    let lines = ass_lines::dialogue_lines(&doc.content)?;
    if lines.len() != doc.events.len() {
        return Err(error("Inconsistent ASS event layout"));
    }
    let event = doc
        .events
        .iter()
        .find(|e| e.id == args.event_id)
        .ok_or_else(|| error("Unknown event ID"))?;
    if args.font_candidates.is_some()
        && (!matches!(args.mode, TypesettingMode::Create) || args.video_path.is_none())
    {
        return Err(error("font_candidates requires create mode and video_path"));
    }
    if let Some(list) = &args.font_candidates {
        fonts::validate_candidates(list).map_err(error)?;
    }
    if args.collision_padding > size.0.max(size.1) {
        return Err(error("Collision padding exceeds PlayRes"));
    }
    let fonts = render::LocalFonts::new(args.fonts_dir.as_deref())?;
    let start = frames::ms(&event.start)?;
    let end = frames::ms(&event.end)?;
    if start >= end {
        return Err(error("Expected a positive event duration"));
    }
    let sample_ms = args.sample_ms.unwrap_or(start + (end - start) / 2);
    if !(start..end).contains(&sample_ms) {
        return Err(error("Choose sample_ms inside the event"));
    }
    let mut temporal = None;
    let mut preview = None;
    let mut sampled = None;
    if args.temporal {
        temporal::validate(&args, event, end - start)?;
        let video = args.video_path.as_deref().unwrap();
        let (d, f) = detection::detect(video, sample_ms, args.offset_ms, size, args.region_id)?;
        if let Some(sign) = d.selected() {
            let report = temporal::analyze(&args, event, size, sign, sample_ms)?;
            if let Some(patch) = &report.patch {
                preview = Some(temporal::preview(&doc, &lines[event.id - 1], patch)?);
            }
            temporal = Some(report);
        }
        sampled = Some((d, f));
    }
    let doc = preview.unwrap_or(doc);
    let event = &doc.events[args.event_id - 1];
    let lines = if temporal.as_ref().is_some_and(|r| r.patch.is_some()) {
        ass_lines::dialogue_lines(&doc.content)?
    } else {
        lines
    };
    let (start, end) = (frames::ms(&event.start)?, frames::ms(&event.end)?);
    let single_complement = args.complementary && args.batch.is_none();
    if args.reference_id.is_some() && !single_complement {
        return Err(error(
            "Use reference_id with a single complementary sign or set it on each batch item",
        ));
    }
    if args.complementary {
        if !matches!(args.mode, TypesettingMode::Create)
            || args.video_path.is_none()
            || args.generate_mask
            || args.track_motion
            || !args.group_targets.is_empty()
            || args.region_ids.is_some()
            || args.mask_target.is_some()
        {
            return Err(error(
                "Complementary placement requires create, video_path, no mask, and one source per item",
            ));
        }
        if args.batch.is_none() {
            if args.target.is_some() == args.region_id.is_some() {
                return Err(error(
                    "Complementary placement requires target or region_id",
                ));
            }
            let item = BatchItem {
                event_id: args.event_id,
                reference_id: args.reference_id.take(),
                region_id: args.region_id.take(),
                mask_target: args.target.take(),
                target: None,
                match_typography: Some(true),
                group: None,
            };
            args.batch = Some(vec![item]);
        }
    }
    let plan = pipeline::Scene {
        doc: &doc,
        lines: &lines,
        size,
        interval: (start, end),
        sample_ms,
        fonts: &fonts,
    };
    if let Some(items) = &args.batch {
        let mut result = plan.analyze(&args, items)?;
        if single_complement {
            result.proposal = result
                .batch_results
                .remove(&args.event_id)
                .map(|item| item.proposal);
        }
        if Document::open(path)?.revision != doc.revision {
            return Err(error("Revision changed during batch analysis"));
        }
        return Ok(result);
    }
    let grouped = !args.group_targets.is_empty();
    if grouped {
        if !matches!(args.mode, TypesettingMode::Create)
            || !(2..=8).contains(&args.group_targets.len())
            || args.group_targets[0].event_id != args.event_id
            || (args.video_path.is_some() && args.font_candidates.is_none())
            || args.target.is_some()
        {
            return Err(error(
                "Grouped typography requires create, 2 to 8 targets, the primary event first, and per-event targets only",
            ));
        }
        validate_members(
            &doc,
            &lines,
            &args,
            &args.group_targets,
            size,
            (start, end),
            true,
        )?;
        if args.track_motion
            || args.generate_mask
            || args.region_id.is_some()
            || args.region_ids.is_some()
            || args.mask_target.is_some()
        {
            return Err(error(
                "Grouped typography cannot use tracking, masks, or detected regions",
            ));
        }
    }
    if let Some(ids) = &args.region_ids {
        if !args.generate_mask
            || !matches!(args.mode, TypesettingMode::Inspect)
            || args.track_motion
            || args.region_id.is_some()
            || args.mask_target.is_some()
            || args.target.is_some()
        {
            return Err(error(
                "Use region_ids only for static mask inspection with video_path and generate_mask. Omit region_id, target and mask_target",
            ));
        }
        validate_ids(ids, detection::MAX_REGIONS)?;
    }
    if args.mask_target.is_some() && !args.generate_mask {
        return Err(error("mask_target requires generate_mask"));
    }
    if args.generate_mask && args.video_path.is_none() {
        return Err(error("Mask analysis requires video_path"));
    }
    if args.target.is_some() && args.generate_mask {
        if args.region_id.is_some() || args.track_motion {
            return Err(error(
                "Use a detected region for tracking or omit region_id and track_motion",
            ));
        }
    } else if !grouped && args.target.is_some() == args.video_path.is_some() {
        return Err(error("Supply either target or video_path"));
    }
    if args.video_path.is_none() && (args.region_id.is_some() || args.offset_ms != 0) {
        return Err(error("region_id and offset_ms require video_path"));
    }
    if args.video_path.is_some() && matches!(args.mode, TypesettingMode::Adapt) {
        return Err(error("Use a confirmed target for explicit adaptation"));
    }
    if matches!(args.mode, TypesettingMode::Create) && event.raw_text.contains(['{', '}']) {
        return Err(error(
            "Create requires plain text. Preserve existing compositions",
        ));
    }
    if args.track_motion && (args.video_path.is_none() || args.min_scale_x.is_some()) {
        return Err(error(
            "Tracking requires video_path and cannot use min_scale_x",
        ));
    }
    let (mut detection, frame) = match args.video_path.as_deref() {
        None => (None, None),
        Some(video) if args.target.is_some() || grouped => (
            None,
            Some(detection::sample(video, sample_ms, args.offset_ms)?.1),
        ),
        Some(video) => {
            let (d, f) = match sampled {
                Some(pair) => pair,
                None => detection::detect(video, sample_ms, args.offset_ms, size, args.region_id)?,
            };
            (Some(d), Some(f))
        }
    };
    let mut masks = std::collections::BTreeMap::new();
    let mut warnings = Vec::new();
    if let Some(report) = &temporal {
        if let Some(reason) = report.warning {
            warnings.push(reason.into());
        }
        if report.patch.is_some() {
            warnings.push(
                "This preview uses the proposed timing. Review the patch before applying it."
                    .into(),
            );
        }
    }
    if let Some(ids) = &args.region_ids {
        let d = detection
            .as_mut()
            .ok_or_else(|| error("Batch inspection requires video detection"))?;
        validate_ids(ids, d.candidates.len())?;
        d.selected_id = None;
        let mut cache = std::collections::BTreeMap::new();
        for &id in ids {
            let plan = mask_plan::Request {
                video: args.video_path.as_deref().unwrap(),
                offset: args.offset_ms,
                size,
                interval: (start, end),
                anchor: sample_ms,
                source: &d.candidates[id - 1].target,
                motion: None,
            };
            match plan.propose(frame.as_ref().unwrap(), &mut cache)? {
                Ok(mask) => {
                    masks.insert(id, mask);
                }
                Err(reason) => warnings.push(format!("Region {id}: no mask proposed. {reason}")),
            }
        }
    }
    let selected = detection.as_ref().and_then(|d| d.selected());
    let group_primary_target = args.group_targets.first().map(|g| &g.target);
    let Some(t) = args
        .target
        .as_ref()
        .or_else(|| selected.map(|s| &s.target))
        .or(group_primary_target)
    else {
        if Document::open(path)?.revision != doc.revision {
            return Err(error("Revision changed during detection"));
        }
        let message = if args.region_ids.is_some() {
            "Check each returned mask against the source. Fit translated lettering separately."
        } else if detection.as_ref().is_some_and(|d| d.candidates.is_empty()) {
            "No text region found. Try another sample or supply a target."
        } else {
            "Check the candidates. Supply region_id for the same sample or a manual target."
        };
        warnings.push(message.into());
        return Ok(TypesettingResult {
            temporal,
            revision: doc.revision,
            event_id: event.id,
            mode: args.mode,
            target: None,
            source_target: None,
            motion: None,
            mask: None,
            detection,
            fits: false,
            clipping_risk: false,
            sample_ms,
            bounds: None,
            proposal: None,
            font_family: None,
            font_variant: None,
            group_proposals: std::collections::BTreeMap::new(),
            overlaps: vec![],
            batch_results: Default::default(),
            warnings,
            masks,
        });
    };
    if t.width == 0
        || t.height == 0
        || t.x.saturating_add(t.width) > size.0
        || t.y.saturating_add(t.height) > size.1
    {
        return Err(error("Target must fit inside PlayRes"));
    }
    let chosen_variant = if let Some(candidates) = &args.font_candidates {
        let frame = frame
            .as_ref()
            .ok_or_else(|| error("font_candidates requires a sampled video frame"))?;
        let members = if grouped {
            args.group_targets
                .iter()
                .map(|member| (member.event_id, member.target.clone()))
                .collect::<Vec<_>>()
        } else {
            vec![(event.id, args.mask_target.as_ref().unwrap_or(t).clone())]
        };
        Some(family::choose_variant(
            &plan, candidates, &args, &members, frame,
        )?)
    } else {
        None
    };
    let uncertain = temporal.as_ref().is_some_and(|r| r.warning.is_some());
    let (motion, tracked_frames) = if args.track_motion && !uncertain {
        let (Some(video), Some(first), Some(frame)) =
            (args.video_path.as_deref(), selected, frame.as_ref())
        else {
            return Err(error("Select a video region to track"));
        };
        let (report, images) = motion::track(
            video,
            args.offset_ms,
            size,
            (start, end),
            sample_ms,
            first,
            frame,
        )?;
        (Some(report), images)
    } else {
        (None, Vec::new())
    };
    let unsupported_motion = uncertain || motion.as_ref().is_some_and(|track| !track.supported);
    if let Some(warning) = motion.as_ref().and_then(|track| track.warning.as_ref()) {
        warnings.push(warning.clone());
    }
    let mut mask = None;
    if args.generate_mask && !unsupported_motion {
        let source = args.mask_target.as_ref().unwrap_or(t);
        if source.width == 0
            || source.height == 0
            || source.x.saturating_add(source.width) > size.0
            || source.y.saturating_add(source.height) > size.1
        {
            return Err(error("Mask target must fit inside PlayRes"));
        }
        let plan = mask_plan::Request {
            video: args.video_path.as_deref().unwrap(),
            offset: args.offset_ms,
            size,
            interval: (start, end),
            anchor: sample_ms,
            source,
            motion: motion.as_ref(),
        };
        match plan.propose(
            frame.as_ref().unwrap(),
            &mut std::collections::BTreeMap::new(),
        )? {
            Ok(value) => {
                mask = Some(value);
            }
            Err(reason) => warnings.push(format!("No mask proposed. {reason}")),
        }
    }
    // Keep source evidence unchanged. Fit translated text in a separate band
    // that follows the same trajectory when the original remains visible.
    let moving = motion.as_ref().filter(|m| {
        m.supported && m.moving && mask.is_none() && matches!(args.mode, TypesettingMode::Create)
    });
    let nearby = moving.and_then(|m| motion::placement::nearby(m, size, (start, end)));
    let targets = |i: usize, s: &motion::Sample| {
        nearby
            .as_ref()
            .map_or_else(|| s.target.clone(), |(_, rects)| rects[i].clone())
    };
    let source_target = nearby.as_ref().map(|_| t.clone());
    let t = if let (Some((_, rects)), Some(track)) = (&nearby, moving) {
        let i = track
            .samples
            .iter()
            .position(|s| s.time_ms == sample_ms)
            .ok_or_else(|| error("Missing motion anchor"))?;
        &rects[i]
    } else {
        t
    };
    let appearance = moving.map(|track| {
        let rects = track
            .samples
            .iter()
            .enumerate()
            .map(|(i, s)| targets(i, s))
            .collect::<Vec<_>>();
        let source = selected.map(|s| s.foreground_rgb.as_str());
        let mut ink = typography::choose_ink(tracked_frames.iter().zip(&rects), size, source);
        if let (Some(rect), Some(image)) = (&source_target, frame.as_ref()) {
            ink.shadow = typography::estimate_source(image, size, rect).and_then(|a| a.shadow);
        }
        ink
    });
    drop(frame);
    let draw = |id, raw: &str, time| plan.draw_sign(id, raw, time, None);
    let pad = args.collision_padding;
    let mut allowed = args.allow_overlap_ids.clone();
    allowed.extend(args.group_targets.iter().skip(1).map(|g| g.event_id));
    let obstacles = collision::sample(
        &doc,
        event.id,
        (start, end),
        &allowed,
        &args.sign_styles,
        motion.is_some(),
        &draw,
    )?;
    let mut bounds = alpha_bounds(&draw(event.id, &event.raw_text, sample_ms)?);
    let mut overlaps = if collision::animated(&event.raw_text) {
        collision::moving_hits(&obstacles, pad, |time| {
            draw(event.id, &event.raw_text, time)
        })?
    } else {
        bounds
            .as_ref()
            .map(|b| collision::hits(b, &obstacles, pad))
            .unwrap_or_default()
    };
    if !obstacles.is_empty() {
        warnings.push("Collision checks use isolated event bounds at sampled times. Verify automatic stacking and animated layers in the composite.".into());
    }
    let draw = |id, raw: &str, time| plan.draw_sign(id, raw, time, chosen_variant.as_ref());
    let mut proposal = None;
    let mut group_proposals = std::collections::BTreeMap::new();
    let mut fit_failed = unsupported_motion;
    let mut used_top_fallback = false;
    let fits = |b: &PixelRect| within(b, t) && !edge(b, size);
    if grouped {
        let attempt = fit_group(
            &args,
            &plan,
            &args.group_targets,
            GroupStyle {
                variant: chosen_variant.as_ref(),
                reference: None,
            },
            &Default::default(),
            |_, b| !collision::hits(b, &obstacles, pad).is_empty(),
            &draw,
        )?;
        if let Some((proposals, b)) = attempt {
            bounds = b.into_iter().next();
            proposal = proposals.get(&event.id).cloned();
            group_proposals = proposals;
            overlaps.clear();
        } else {
            fit_failed = true;
            warnings.push("No common font size fits. Check the spacing or split long labels at a phrase boundary.".into());
        }
    } else if !matches!(args.mode, TypesettingMode::Inspect) && !unsupported_motion {
        let data = global::parse(&doc.content);
        if !data.malformed.is_empty()
            || !data.duplicate_styles.is_empty()
            || lines[event.id - 1]
                .value("Effect")
                .is_some_and(|v| !v.is_empty())
        {
            return Err(error(
                "Check ASS formats, duplicate styles and event effects before fitting",
            ));
        }
        let style = data
            .styles
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&event.style))
            .ok_or_else(|| error("Missing event style"))?;
        let (mut prefix, tag, suffix, original) = candidate(&event.raw_text, t, args.mode)?;

        if let Some(sign) = selected {
            if let Some(track) = &motion {
                let color = sign.ass_tags.split("\\frz").next().unwrap_or_default();
                let tags = nearby
                    .as_ref()
                    .map_or(track.tags.as_str(), |(tags, _)| tags.as_str());
                let ink = if moving.is_some() { "" } else { color };
                prefix = format!(r"{{\an5\q2{ink}{tags}");
            } else {
                prefix.push_str(&sign.ass_tags);
            }
            if mask.is_none() {
                warnings.push("The source lettering remains visible. Check the composite before applying this proposal.".into());
            }
        }
        if let Some(variant) = chosen_variant.as_ref() {
            prefix.push_str(&variant.tags());
        }
        let mut lo = args.min_font_size.unwrap_or((size.1 / 45).max(8));
        let mut hi = args.max_font_size.unwrap_or((t.height * 2).min(512));
        if lo == 0 || lo > 1024 || hi > 1024 || args.max_font_size.is_some() && lo > hi {
            return Err(error("Use font sizes from 1 to 1024 in ascending order"));
        }
        let adapt = matches!(args.mode, TypesettingMode::Adapt);
        if adapt {
            let prior = original
                .or_else(|| {
                    style
                        .fields
                        .get("fontsize")?
                        .parse::<f64>()
                        .ok()
                        .map(|n| n.floor() as u32)
                })
                .ok_or_else(|| error("Missing original font size"))?;
            if args.min_font_size.is_none() && prior > 0 {
                lo = lo.min(prior);
            }
            hi = hi.min(prior);
        }
        let needs_case = event
            .raw_text
            .rsplit('}')
            .next()
            .is_some_and(|s| uppercase_visible_text(s) != s);
        if !adapt || needs_case || !overlaps.is_empty() || !bounds.as_ref().is_some_and(fits) {
            let minimum = lo;
            let mut blocked = std::collections::BTreeSet::new();
            let mut trial = |font_size: u32, scale_x: Option<u32>| -> Result<Option<_>> {
                let scale = scale_x.map(|x| format!("\\fscx{x}")).unwrap_or_default();
                let ink = appearance
                    .as_ref()
                    .map(|a| a.complementary_tags(font_size))
                    .unwrap_or_default();
                let mut raw_text = format!("{prefix}{ink}{tag}{font_size}{scale}{suffix}");
                let Some(mut b) = alpha_bounds(&draw(event.id, &raw_text, sample_ms)?).filter(fits)
                else {
                    return Ok(None);
                };
                let hits = collision::hits(&b, &obstacles, pad);
                if motion.is_none() && !hits.is_empty() {
                    blocked.extend(hits);
                    if adapt {
                        return Ok(None);
                    }
                    let Some((dx, dy)) = collision::relocate(&b, t, &obstacles, pad) else {
                        return Ok(None);
                    };
                    let (x, y) = ((t.x + t.width / 2) as i32, (t.y + t.height / 2) as i32);
                    raw_text = raw_text.replacen(
                        &format!(r"\pos({x},{y})"),
                        &format!(r"\pos({},{})", x + dx, y + dy),
                        1,
                    );
                    let Some(shifted) =
                        alpha_bounds(&draw(event.id, &raw_text, sample_ms)?).filter(fits)
                    else {
                        return Ok(None);
                    };
                    if !collision::hits(&shifted, &obstacles, pad).is_empty() {
                        return Ok(None);
                    }
                    b = shifted;
                }
                Ok(Some((
                    TypesettingProposal {
                        id: event.id,
                        raw_text,
                        font_size,
                        scale_x,
                    },
                    b,
                )))
            };
            let needs_top = moving.is_some_and(|m| !m.transforming && !m.tags.contains(r"\frz"))
                && nearby.is_none();
            let mut best = if needs_top {
                None
            } else {
                largest(lo, hi, |n| trial(n, None))?
            };
            if best.is_none()
                && let Some(left) = args.min_scale_x
            {
                best = largest(left, 99, |n| trial(minimum, Some(n)))?;
            }
            // Test the other samples only for the winning size. If it fails,
            // repeat the search below that size with all samples enabled.
            if let Some(track) = &motion
                && let Some(initial) = best.take()
            {
                let mut moving_blocked = std::collections::BTreeSet::new();
                let mut valid = |raw: &str, reference: &PixelRect| -> Result<bool> {
                    // A clipped word can disappear entirely and leave a gap at the edge.
                    // Pure translation must preserve the original ink dimensions.
                    let rigid = (args.temporal || moving.is_some()) && !raw.contains(r"\t(");
                    let intact = |b: &PixelRect| {
                        !edge(b, size)
                            && (!rigid
                                || (b.width.abs_diff(reference.width) <= 2
                                    && b.height.abs_diff(reference.height) <= 2))
                    };
                    if args.temporal || moving.is_some() {
                        for time in [start, end - 1] {
                            if !alpha_bounds(&draw(event.id, raw, time)?)
                                .is_some_and(|b| intact(&b))
                            {
                                return Ok(false);
                            }
                        }
                    }
                    for (i, sample) in track.samples.iter().enumerate() {
                        if sample.time_ms == sample_ms {
                            continue;
                        }
                        let check = draw(event.id, raw, sample.time_ms)?;
                        if !alpha_bounds(&check)
                            .is_some_and(|b| within(&b, &targets(i, sample)) && intact(&b))
                        {
                            return Ok(false);
                        }
                    }
                    let hits =
                        collision::moving_hits(&obstacles, pad, |time| draw(event.id, raw, time))?;
                    let clear = hits.is_empty();
                    moving_blocked.extend(hits);
                    Ok(clear)
                };
                best = if valid(&initial.0.raw_text, &initial.1)? {
                    Some(initial)
                } else {
                    largest(minimum, initial.0.font_size - 1, |n| {
                        let fit = trial(n, None)?;
                        if let Some((p, bounds)) = &fit
                            && !valid(&p.raw_text, bounds)?
                        {
                            return Ok(None);
                        }
                        Ok(fit)
                    })?
                };
                blocked.extend(moving_blocked);
            }
            if best.is_none()
                && motion.as_ref().is_some_and(|track| track.supported)
                && selected.is_some()
                && collision::is_sign(&event.style, &args.sign_styles)
            {
                let top = top_center_target(size);
                let (x, y) = (top.x + top.width / 2, top.y + top.height / 2);
                let appearance = typography::complementary(tracked_frames.iter(), size, &top);
                let variant_tags = chosen_variant
                    .as_ref()
                    .map_or_else(String::new, |variant| variant.tags());
                let top_prefix = format!("{{\\an5\\pos({x},{y})\\q2{variant_tags}");
                if let Some(fitted) = fit_fixed_top(FixedTopFit {
                    id: event.id,
                    prefix: &top_prefix,
                    suffix: &suffix,
                    lo,
                    hi,
                    sample_ms,
                    target: &top,
                    size,
                    obstacles: &obstacles,
                    pad,
                    appearance: &appearance,
                    draw: &draw,
                })? {
                    best = Some(fitted);
                    used_top_fallback = true;
                    mask = None;
                    warnings.push("The moving sign does not fit near its source. Used fixed top-center placement; the source lettering remains visible. Preview the composite across the full shot.".into());
                }
            }
            if let Some((p, b)) = best {
                proposal = Some(p);
                bounds = Some(b);
                overlaps.clear();
            } else {
                fit_failed = true;
                overlaps.extend(blocked);
                overlaps.sort_unstable();
                overlaps.dedup();
                warnings.push("No safe fit in the requested size range".into());
            }
        }
    }

    if !overlaps.is_empty() {
        warnings.push(
            "Event bounds conflict at the requested clearance. Check the listed event IDs.".into(),
        );
    }
    if bounds.is_none() {
        warnings.push("No visible pixels at this sample".into());
    }
    if Document::open(path)?.revision != doc.revision {
        return Err(error("Revision changed during analysis"));
    }
    if mask.is_some() {
        warnings.push("Preview the mask below the lettering. Check nearby artwork and unsampled frames before use.".into());
    }
    let output_target = if used_top_fallback {
        top_center_target(size)
    } else {
        t.clone()
    };
    let output_fits = !fit_failed
        && overlaps.is_empty()
        && bounds
            .as_ref()
            .is_some_and(|b| within(b, &output_target) && !edge(b, size));
    Ok(TypesettingResult {
        temporal,
        revision: doc.revision,
        event_id: event.id,
        mode: args.mode,
        target: Some(output_target),
        source_target,
        fits: output_fits,
        motion,
        mask,
        masks,
        clipping_risk: bounds.as_ref().is_none_or(|b| edge(b, size)),
        detection,
        sample_ms,
        bounds,
        proposal,
        font_family: chosen_variant
            .as_ref()
            .map(|variant| variant.family.clone()),
        font_variant: chosen_variant,
        group_proposals,
        batch_results: Default::default(),
        overlaps,
        warnings,
    })
}
