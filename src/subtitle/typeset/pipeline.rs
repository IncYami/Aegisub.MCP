//! One read-only plan for simultaneous static signs.
use super::*;
use crate::subtitle::{ass_lines, detection, mask_plan, render};
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct Placement {
    pub region_id: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<mask_plan::Proposal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_target: Option<TargetRect>,
    pub target: TargetRect,
    pub bounds: PixelRect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<typography::Appearance>,
    pub proposal: TypesettingProposal,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_variant: Option<crate::subtitle::font_collect::FontVariant>,
}

pub(super) struct Scene<'a> {
    pub doc: &'a Document,
    pub lines: &'a [ass_lines::AssLine],
    pub size: (u32, u32),
    pub interval: (u64, u64),
    pub sample_ms: u64,
    pub fonts: &'a render::LocalFonts,
}

fn pixels(t: &TargetRect) -> PixelRect {
    PixelRect {
        x: t.x,
        y: t.y,
        width: t.width,
        height: t.height,
    }
}

impl Scene<'_> {
    pub(super) fn draw_sign(
        &self,
        id: usize,
        raw: &str,
        time: u64,
        variant: Option<&crate::subtitle::font_collect::FontVariant>,
    ) -> Result<image::RgbaImage> {
        let ass = isolated(self.doc, self.lines, id, raw);
        let (w, h) = self.size;
        if let Some(variant) = variant {
            self.fonts
                .render_verified(&ass, time, w, h, variant)?
                .ok_or_else(|| error("Cannot verify the selected font variant in the fitted sign"))
        } else {
            self.fonts.render(None, Some(&ass), time, 0, w, h)
        }
    }
    pub fn analyze(
        &self,
        args: &TypesettingArgs,
        items: &[BatchItem],
    ) -> Result<TypesettingResult> {
        let groups = batch::validate(args, items, self.size)?;
        let event_intervals = items
            .iter()
            .map(|item| {
                let event = self
                    .doc
                    .events
                    .get(item.event_id.saturating_sub(1))
                    .filter(|event| event.id == item.event_id)
                    .ok_or_else(|| error("Batch item references an unknown event ID"))?;
                Ok((
                    crate::subtitle::frames::ms(&event.start)?,
                    crate::subtitle::frames::ms(&event.end)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let shared_interval =
            batch::shared_intervals(&[(0..items.len()).collect::<Vec<_>>()], &event_intervals)?;
        let (shared_start, shared_end) = shared_interval[0];
        let sample_ms = self.sample_ms.clamp(shared_start, shared_end - 1);
        if sample_ms != self.sample_ms && items.iter().any(|item| item.region_id.is_some()) {
            return Err(error(
                "The primary sample is outside the shared interval. Use source rectangles or select another primary event.",
            ));
        }
        let mut references = BTreeMap::new();
        for item in items {
            if let Some(id) = item.reference_id {
                references.insert(
                    item.event_id,
                    continuity::read(self.doc, args, item.event_id, id)?,
                );
            }
        }
        let video = args
            .video_path
            .as_deref()
            .ok_or_else(|| error("Supply video_path for batch analysis"))?;
        let (detection, frame) = if items.iter().any(|i| i.region_id.is_some()) {
            let (d, f) = detection::detect(video, sample_ms, args.offset_ms, self.size, None)?;
            (Some(d), f)
        } else {
            (None, detection::sample(video, sample_ms, args.offset_ms)?.1)
        };
        let mut members = Vec::new();
        let mut sources = Vec::new();
        for item in items {
            let source = match (item.region_id, &item.mask_target) {
                (Some(id), None) => {
                    &detection
                        .as_ref()
                        .and_then(|d| d.candidates.get(id - 1))
                        .ok_or_else(|| {
                            error(format!(
                                "Event {}: unknown region {id} at this sample",
                                item.event_id
                            ))
                        })?
                        .target
                }
                (None, Some(t)) => t,
                _ => return Err(error("Supply one source rectangle or region per event")),
            };
            sources.push(source);
            members.push(GroupTarget {
                event_id: item.event_id,
                target: item.target.as_ref().unwrap_or(source).clone(),
            });
        }
        validate_members(
            self.doc,
            self.lines,
            args,
            &members,
            self.size,
            self.interval,
            false,
        )?;
        let mut masks = BTreeMap::new();
        let mut cache = BTreeMap::new();
        let mut reserved = Vec::new();
        let mut appearances = BTreeMap::new();
        let mut warnings = Vec::new();
        let mut sources: Vec<TargetRect> = sources.into_iter().cloned().collect();
        if args.complementary {
            let start = event_intervals
                .iter()
                .map(|interval| interval.0)
                .min()
                .unwrap();
            let end = event_intervals
                .iter()
                .map(|interval| interval.1)
                .max()
                .unwrap();
            let inset = 50.min((end - start) / 12);
            for time in [start + inset, end - 1 - inset] {
                if time != sample_ms
                    && let std::collections::btree_map::Entry::Vacant(slot) = cache.entry(time)
                {
                    slot.insert(detection::sample(video, time, args.offset_ms)?.1);
                }
            }
            reserved.extend(
                items
                    .iter()
                    .zip(&sources)
                    .map(|(item, s)| (item.event_id, pixels(s))),
            );
        } else {
            for (index, ((member, item), source)) in
                members.iter_mut().zip(items).zip(&sources).enumerate()
            {
                let id = item.event_id;
                let request = mask_plan::Request {
                    video,
                    offset: args.offset_ms,
                    size: self.size,
                    interval: event_intervals[index],
                    anchor: sample_ms,
                    source,
                    motion: None,
                };
                let mask = request
                    .propose(&frame, &mut cache)?
                    .map_err(|reason| error(format!("Event {id}: no safe mask. {reason}")))?;
                let rect = pixels(&mask.target);
                if let Some((other, _)) = reserved
                    .iter()
                    .find(|(_, b)| collision::intersects(&rect, b, 0))
                {
                    return Err(error(format!(
                        "Masks for events {other} and {id} overlap. Check the source rectangles."
                    )));
                }
                if item.target.is_none() {
                    member.target = mask.target.clone();
                }
                reserved.push((id, rect));
                masks.insert(id, mask);
            }
            for (source, item) in sources.iter_mut().zip(items) {
                *source = masks[&item.event_id].target.clone();
            }
            if items.iter().any(|i| i.target.is_none()) {
                // Use only space that stays clear at all three mask samples.
                let mut areas =
                    expansion::expand(&frame, self.size, &sources, &groups, args.collision_padding);
                for image in cache.values() {
                    for (area, other) in areas.iter_mut().zip(expansion::expand(
                        image,
                        self.size,
                        &sources,
                        &groups,
                        args.collision_padding,
                    )) {
                        let right = (area.x + area.width).min(other.x + other.width);
                        let bottom = (area.y + area.height).min(other.y + other.height);
                        area.x = area.x.max(other.x);
                        area.y = area.y.max(other.y);
                        area.width = right.saturating_sub(area.x);
                        area.height = bottom.saturating_sub(area.y);
                    }
                }
                for ((item, member), area) in items.iter().zip(&mut members).zip(areas) {
                    if item.target.is_none() && area.width > 0 && area.height > 0 {
                        member.target = area;
                    }
                }
            }
            for item in items.iter().filter(|i| i.match_typography.unwrap_or(true)) {
                let id = item.event_id;
                let m = &masks[&id];
                if let Some(style) =
                    typography::estimate(&frame, self.size, &m.target, &m.background_rgb)
                {
                    appearances.insert(id, style);
                } else {
                    warnings.push(format!(
                        "Event {id}: insufficient ink contrast. Check the original style."
                    ));
                }
            }
            for group in &groups {
                let ids: Vec<_> = group.iter().map(|&i| items[i].event_id).collect();
                typography::harmonize(&mut appearances, &ids);
            }
        }
        let draw = |id, raw: &str, time| self.draw_sign(id, raw, time, None);
        let mut allowed = args.allow_overlap_ids.clone();
        allowed.extend(items.iter().map(|i| i.event_id));
        let mut obstacles = BTreeMap::new();
        for (index, item) in items.iter().enumerate() {
            let event_interval = event_intervals[index];
            let allowed_for_item = allowed
                .iter()
                .copied()
                .filter(|&id| id != item.event_id)
                .collect::<Vec<_>>();
            obstacles.insert(
                item.event_id,
                collision::sample(
                    self.doc,
                    item.event_id,
                    event_interval,
                    &allowed_for_item,
                    &args.sign_styles,
                    false,
                    &draw,
                )?,
            );
        }
        let mut top_fallbacks = std::collections::BTreeSet::new();
        let top = TargetRect {
            x: self.size.0 / 20,
            y: self.size.1 / 24,
            width: self.size.0 - 2 * (self.size.0 / 20),
            height: (self.size.1 / 17)
                .max(15)
                .min(self.size.1 - self.size.1 / 24),
        };
        let mut planned = BTreeMap::new();
        if args.complementary {
            for ((item, member), source) in items.iter().zip(&mut members).zip(&sources) {
                let nearby = |image: &image::RgbaImage| {
                    if source.width >= self.size.0 * 9 / 10 && source.height > self.size.1 / 3 {
                        return Vec::new();
                    }
                    let mut areas = expansion::complementary_targets(image, self.size, source);
                    if source.height <= self.size.1 / 3 {
                        let gap = (self.size.1 / 100).max(3);
                        areas.extend(
                            expansion::adaptive_targets(image, self.size, source)
                                .into_iter()
                                .filter(|area| {
                                    source.y.abs_diff(area.y + area.height) <= gap
                                        || area.y.abs_diff(source.y + source.height) <= gap
                                }),
                        );
                    }
                    areas.sort_by_key(|area| area.y + area.height > source.y);
                    areas
                };
                let mut candidates = nearby(&frame);
                for sample in cache.values() {
                    let clear = nearby(sample);
                    candidates.retain(|area| clear.contains(area));
                }
                if let Some(reference) = references.get(&item.event_id) {
                    let frames: Vec<_> = std::iter::once(&frame).chain(cache.values()).collect();
                    expansion::prefer_anchor(
                        &mut candidates,
                        reference.position,
                        self.size,
                        &frames,
                    );
                }
                let available = |area: &TargetRect| {
                    let b = pixels(area);
                    !planned
                        .values()
                        .any(|r| collision::intersects(r, &b, args.collision_padding))
                        && collision::hits(&b, &obstacles[&item.event_id], args.collision_padding)
                            .is_empty()
                };
                member.target = if let Some(area) = candidates.into_iter().find(|area| {
                    let bounds = pixels(area);
                    available(area)
                        && !reserved.iter().any(|(_, original)| {
                            collision::intersects(original, &bounds, args.collision_padding)
                        })
                }) {
                    area
                } else if available(&top) {
                    top_fallbacks.insert(item.event_id);
                    top.clone()
                } else {
                    return Err(error(format!(
                        "Event {}: no clear local or top-center area fits the sign",
                        item.event_id
                    )));
                };
                planned.insert(item.event_id, pixels(&member.target));
                if item.match_typography.unwrap_or(true) {
                    let source_style = (!top_fallbacks.contains(&item.event_id))
                        .then(|| typography::estimate_source(&frame, self.size, source))
                        .flatten();
                    let appearance = typography::complementary_with_source(
                        std::iter::once(&frame).chain(cache.values()),
                        self.size,
                        &member.target,
                        source_style.as_ref(),
                    );
                    appearances.insert(item.event_id, appearance);
                }
            }
        } else {
            for (id, rect) in &reserved {
                let hits = collision::hits(rect, &obstacles[id], 0);
                if !hits.is_empty() {
                    return Err(error(format!(
                        "Mask for event {id} overlaps signs {hits:?}"
                    )));
                }
            }
        }
        let mut results = BTreeMap::new();
        for indices in groups {
            let mut group: Vec<_> = indices.iter().map(|&i| members[i].clone()).collect();
            let mut templates = group
                .iter()
                .filter_map(|member| references.get(&member.event_id));
            let reference = templates.next();
            let variant = if let Some(reference) = reference {
                if templates.any(|other| {
                    other.font_size != reference.font_size
                        || other.family != reference.family
                        || other.bold != reference.bold
                        || other.spacing != reference.spacing
                }) {
                    return Err(error(
                        "Use matching reference faces, spacing and sizes within a group",
                    ));
                }
                family::reference_variant(self, args, &group, reference)?
            } else if let Some(candidates) = &args.font_candidates {
                let visual_members = indices
                    .iter()
                    .map(|&index| (items[index].event_id, sources[index].clone()))
                    .collect::<Vec<_>>();
                Some(family::choose_variant(
                    self,
                    candidates,
                    args,
                    &visual_members,
                    &frame,
                )?)
            } else {
                None
            };
            let variant_draw =
                |id, raw: &str, time| self.draw_sign(id, raw, time, variant.as_ref());
            let fit = |group: &[GroupTarget],
                       appearances: &BTreeMap<_, _>,
                       top_fallbacks: &std::collections::BTreeSet<usize>| {
                let blocked = |id, b: &PixelRect| {
                    !collision::hits(b, &obstacles[&id], args.collision_padding).is_empty()
                        || reserved.iter().any(|(other, mask)| {
                            let protect = if args.complementary {
                                !top_fallbacks.contains(&id)
                            } else {
                                *other != id
                            };
                            protect && collision::intersects(mask, b, 0)
                        })
                        || results.values().any(|prior: &Placement| {
                            collision::intersects(&prior.bounds, b, args.collision_padding)
                        })
                };
                fit_group(
                    args,
                    self,
                    group,
                    GroupStyle {
                        variant: variant.as_ref(),
                        reference,
                    },
                    appearances,
                    blocked,
                    &variant_draw,
                )
            };
            let mut fitted = fit(&group, &appearances, &top_fallbacks)?;
            if fitted.is_none() && args.complementary {
                let top_bounds = pixels(&top);
                for (position, &index) in indices.iter().enumerate() {
                    let item = &items[index];
                    let id = item.event_id;
                    if top_fallbacks.contains(&id)
                        || planned.iter().any(|(&other, bounds)| {
                            other != id
                                && collision::intersects(
                                    bounds,
                                    &top_bounds,
                                    args.collision_padding,
                                )
                        })
                    {
                        continue;
                    }
                    let old_target = std::mem::replace(&mut group[position].target, top.clone());
                    let old_appearance = appearances.remove(&id);
                    if item.match_typography.unwrap_or(true) {
                        appearances.insert(
                            id,
                            typography::complementary_with_source(
                                std::iter::once(&frame).chain(cache.values()),
                                self.size,
                                &top,
                                None,
                            ),
                        );
                    }
                    top_fallbacks.insert(id);
                    fitted = fit(&group, &appearances, &top_fallbacks)?;
                    if fitted.is_some() {
                        members[index].target = top.clone();
                        planned.insert(id, top_bounds.clone());
                        break;
                    }
                    top_fallbacks.remove(&id);
                    appearances.remove(&id);
                    if let Some(old_appearance) = old_appearance {
                        appearances.insert(id, old_appearance);
                    }
                    group[position].target = old_target;
                }
            }
            let Some((mut proposals, bounds)) = fitted else {
                let ids: Vec<_> = group.iter().map(|g| g.event_id).collect();
                return Err(error(format!(
                    "No safe fit for events {ids:?}. Check targets, spacing and font limits."
                )));
            };
            for (index, bounds) in indices.into_iter().zip(bounds) {
                let id = items[index].event_id;
                if top_fallbacks.contains(&id) {
                    warnings.push(format!("Event {id}: used top-center placement. Preview the lettering over the artwork."));
                }
                if let Some(reference) = reference
                    && proposals[&id].font_size != reference.font_size
                {
                    warnings.push(format!(
                        "Event {id}: reduced reference size {} to {} for this group.",
                        reference.font_size, proposals[&id].font_size
                    ));
                }
                if let Some(reference) = references.get(&id) {
                    let target = &members[index].target;
                    if (target.x + target.width / 2, target.y + target.height / 2)
                        != reference.position
                    {
                        warnings.push(format!("Event {id}: used the current scene position instead of the reference anchor."));
                    }
                }
                results.insert(
                    id,
                    Placement {
                        region_id: items[index].region_id,
                        appearance: appearances.remove(&id),
                        mask: masks.remove(&id),
                        source_target: args.complementary.then(|| sources[index].clone()),
                        target: members[index].target.clone(),
                        bounds,
                        proposal: proposals
                            .remove(&id)
                            .ok_or_else(|| error("Missing batch lettering"))?,
                        font_family: variant.as_ref().map(|v| v.family.clone()),
                        font_variant: variant.clone(),
                    },
                );
            }
        }
        let primary = &results[&args.event_id];
        let warning = if args.complementary {
            "Preview the lettering beside the original. Check contrast and nearby artwork."
        } else {
            "Preview all masks below the lettering. Check nearby artwork."
        };
        warnings.push(warning.into());
        Ok(TypesettingResult {
            revision: self.doc.revision.clone(),
            event_id: args.event_id,
            mode: args.mode,
            target: Some(primary.target.clone()),
            source_target: primary.source_target.clone(),
            bounds: Some(primary.bounds.clone()),
            sample_ms,
            fits: true,
            clipping_risk: false,
            overlaps: vec![],
            detection: None,
            motion: None,
            mask: None,
            masks: Default::default(),
            proposal: None,
            font_family: primary.font_family.clone(),
            font_variant: primary.font_variant.clone(),
            group_proposals: Default::default(),
            batch_results: results,
            warnings,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, process::Command};

    #[test]
    fn batch_plans_static_signs_together_or_rejects_the_entire_scene() {
        if !Command::new("ffmpeg")
            .arg("-filters")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("scene.ass");
        let video = dir.path().join("scene.mkv");
        let filter = "color=white:size=320x180:rate=25:duration=1,drawbox=x=40:y=75:w=20:h=12:color=black:t=fill,drawbox=x=240:y=75:w=20:h=12:color=black:t=fill";
        assert!(
            Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", filter, "-c:v", "ffv1"])
                .arg(&video)
                .status()
                .unwrap()
                .success()
        );
        crate::subtitle::create_ass(
            file.to_str().unwrap(),
            &crate::subtitle::AssTemplateOptions {
                title: "Batch".into(),
                play_res_x: 320,
                play_res_y: 180,
                font_name: "Arial".into(),
                font_size: Some(20),
            },
        )
        .unwrap();
        let mut script = fs::read_to_string(&file).unwrap();
        let style = script
            .lines()
            .find(|s| s.starts_with("Style: Default,"))
            .unwrap();
        script = script.replace(
            style,
            &format!("{style}\n{}", style.replace("Default,", "SIGN,")),
        );
        for (index, (style, text)) in [
            ("SIGN", "go"),
            ("SIGN", "north"),
            ("Default", r"{\an5\pos(60,80)}Voice"),
        ]
        .into_iter()
        .enumerate()
        {
            let (start, end) = if index == 1 {
                ("0:00:00.01", "0:00:00.97")
            } else {
                ("0:00:00.00", "0:00:00.96")
            };
            script.push_str(&format!(
                "Dialogue: 1,{start},{end},{style},,0,0,0,,{text}\n"
            ));
        }
        fs::write(&file, &script).unwrap();
        let revision = Document::open(&file).unwrap().revision;
        let analyze = |second_x, second_target, group: &str, families: Option<Vec<&str>>| {
            analyze_typesetting(serde_json::from_value(json!({
            "ass_path":file,"video_path":video,"event_id":1,"expected_revision":revision,
            "mode":"create","generate_mask":true,"min_font_size":18,"max_font_size":18,
            "font_candidates":families,
            "batch":[
                {"event_id":1,"mask_target":{"x":15,"y":60,"width":100,"height":42},"group":"labels"},
                {"event_id":2,"mask_target":{"x":second_x,"y":60,"width":100,"height":42},
                 "target":{"x":second_target,"y":60,"width":100,"height":42},"group":group,"match_typography":false}
            ]
        })).unwrap())
        };
        let run = |x, t, group: &str| analyze(x, t, group, None);
        let out = run(200, 200, "labels").unwrap();
        assert!(
            out.batch_results
                .values()
                .all(|item| item.font_family.is_none() && item.font_variant.is_none())
        );
        assert!(
            out.warnings
                .iter()
                .all(|warning| !warning.to_lowercase().contains("dialogue"))
        );
        #[cfg(windows)]
        {
            let matched = analyze(
                200,
                200,
                "labels",
                Some(vec!["Segoe UI", "P12 nonexistent"]),
            )
            .unwrap();
            for item in matched.batch_results.values() {
                assert_eq!(item.font_family.as_deref(), Some("Segoe UI"));
                let variant = item.font_variant.as_ref().unwrap();
                assert_eq!(variant.family, "Segoe UI");
                assert!(variant.weight > 0);
                assert!(item.proposal.raw_text.contains(&variant.tags()));
                assert_eq!(item.font_variant, matched.font_variant);
                assert_eq!(
                    item.proposal
                        .raw_text
                        .split('\\')
                        .filter(|s| s
                            .strip_prefix('b')
                            .is_some_and(|tag| tag.starts_with(|c: char| c.is_ascii_digit())))
                        .count(),
                    1
                );
            }
            assert!(analyze(200, 200, "labels", Some(vec!["P12 nonexistent"])).is_err());
        }
        assert!(out.fits);
        assert_eq!(out.batch_results.len(), 2);
        let first = &out.batch_results[&1];
        assert!(first.target.width > first.mask.as_ref().unwrap().target.width);
        let second = &out.batch_results[&2];
        assert_eq!((second.target.x, second.target.width), (200, 100));
        assert!(second.appearance.is_none());
        assert!(!second.proposal.raw_text.contains(r"\blur"));
        for (id, text) in [(1, "GO"), (2, "NORTH")] {
            let item = &out.batch_results[&id];
            assert!(item.proposal.raw_text.ends_with(text));
            assert_eq!(item.proposal.font_size, 18);
            assert!(item.mask.as_ref().unwrap().raw_text.contains(r"\p1"));
            assert_eq!(item.mask.as_ref().unwrap().sample_times_ms.len(), 3);
            assert!(within(&item.bounds, &item.target));
        }
        assert!(run(15, 200, "labels").is_err());
        assert!(run(200, 15, "title").is_err());
        assert!(run(120, 200, "labels").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), script);
    }
}
