use super::*;
use std::collections::{HashMap, HashSet};

/// Allow small boundary rounding differences while keeping group timing local.
pub(super) const TIMING_TOLERANCE_MS: u64 = 100;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchItem {
    pub event_id: usize,
    /// Static sign from a separate scene in this ASS file. Use the same role in the layout.
    pub reference_id: Option<usize>,
    pub region_id: Option<usize>,
    /// Original lettering bounds for a mask or complementary placement.
    pub mask_target: Option<TargetRect>,
    /// Omit for complementary placement. With masks, omit to expand automatically.
    pub target: Option<TargetRect>,
    /// Set false to keep the ASS style's color, weight and blur.
    pub match_typography: Option<bool>,
    pub group: Option<String>,
}

pub(super) fn validate(
    args: &TypesettingArgs,
    items: &[BatchItem],
    size: (u32, u32),
) -> Result<Vec<Vec<usize>>> {
    if !(1..=16).contains(&items.len()) {
        return Err(error("A batch must contain 1 to 16 items"));
    }
    if !matches!(args.mode, TypesettingMode::Create)
        || args.video_path.is_none()
        || args.generate_mask == args.complementary
    {
        return Err(error(
            "Batch fitting requires create, video_path, and either masks or complementary placement",
        ));
    }
    if args.target.is_some()
        || args.mask_target.is_some()
        || args.region_id.is_some()
        || args.region_ids.is_some()
        || !args.group_targets.is_empty()
        || args.track_motion
    {
        return Err(error(
            "Batch fitting cannot use global targets, regions, groups, or tracking",
        ));
    }
    if items[0].event_id != args.event_id {
        return Err(error("The primary event must be the first batch item"));
    }

    let mut event_ids = HashSet::new();
    let mut region_ids = HashSet::new();
    let mut groups = Vec::<Vec<usize>>::new();
    let mut named_group_indices = HashMap::<&str, usize>::new();

    for (index, item) in items.iter().enumerate() {
        if item.event_id == 0 || !event_ids.insert(item.event_id) {
            return Err(error("Batch event IDs must be distinct and positive"));
        }
        match (item.region_id, item.mask_target.as_ref()) {
            (Some(region_id), None) if region_id > 0 => {
                if !region_ids.insert(region_id) {
                    return Err(error("Batch region IDs must be distinct"));
                }
            }
            (None, Some(mask_target)) if valid_rect(mask_target, size) => {}
            (Some(_), Some(_)) => {
                return Err(error("Use one region_id or mask_target per batch item"));
            }
            (Some(_), None) => {
                return Err(error("Batch region IDs must be positive"));
            }
            (None, Some(_)) => {
                return Err(error("Every mask_target must fit inside PlayRes"));
            }
            (None, None) => {
                return Err(error("Each batch item requires region_id or mask_target"));
            }
        }
        if args.complementary && item.target.is_some() {
            return Err(error("Omit item target for complementary placement"));
        }
        if let Some(target) = item.target.as_ref()
            && !valid_rect(target, size)
        {
            return Err(error("Every target must fit inside PlayRes"));
        }
        if let Some(name) = item.group.as_deref() {
            if name.trim().is_empty() || name.len() > 64 {
                return Err(error("Group names must be nonblank and at most 64 bytes"));
            }
            let group_index = match named_group_indices.get(name) {
                Some(&group_index) => group_index,
                None => {
                    let group_index = groups.len();
                    groups.push(Vec::new());
                    named_group_indices.insert(name, group_index);
                    group_index
                }
            };
            groups[group_index].push(index);
            if groups[group_index].len() > 8 {
                return Err(error("A named batch group cannot exceed 8 items"));
            }
        } else {
            groups.push(vec![index]);
        }
    }
    Ok(groups)
}

/// Return the real shared interval for each layout group.
///
/// Events must overlap in time, and their corresponding boundaries must stay
/// within a small tolerance. The returned interval never extends an event.
pub(super) fn shared_intervals(
    groups: &[Vec<usize>],
    intervals: &[(u64, u64)],
) -> Result<Vec<(u64, u64)>> {
    let mut result = Vec::with_capacity(groups.len());
    for group in groups {
        let mut starts = group.iter().map(|&i| intervals[i].0);
        let first_start = starts.next().ok_or_else(|| error("Empty batch group"))?;
        let (min_start, max_start) = starts.fold((first_start, first_start), |(lo, hi), start| {
            (lo.min(start), hi.max(start))
        });
        let mut ends = group.iter().map(|&i| intervals[i].1);
        let first_end = ends.next().ok_or_else(|| error("Empty batch group"))?;
        let (min_end, max_end) = ends.fold((first_end, first_end), |(lo, hi), end| {
            (lo.min(end), hi.max(end))
        });
        let start = max_start;
        let end = min_end;
        if max_start - min_start > TIMING_TOLERANCE_MS
            || max_end - min_end > TIMING_TOLERANCE_MS
            || start >= end
        {
            return Err(error(
                "Batch events must overlap and have matching intervals within 100 ms",
            ));
        }
        result.push((start, end));
    }
    Ok(result)
}

fn valid_rect(rect: &TargetRect, size: (u32, u32)) -> bool {
    rect.width > 0
        && rect.height > 0
        && rect.x.saturating_add(rect.width) <= size.0
        && rect.y.saturating_add(rect.height) <= size.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> TypesettingArgs {
        serde_json::from_value(serde_json::json!({
            "ass_path": "x.ass",
            "expected_revision": "r1",
            "event_id": 10,
            "video_path": "x.mkv",
            "generate_mask": true,
            "mode": "create"
        }))
        .unwrap()
    }

    fn item(value: serde_json::Value) -> BatchItem {
        serde_json::from_value(value).unwrap()
    }

    fn rect() -> serde_json::Value {
        serde_json::json!({ "x": 1, "y": 2, "width": 10, "height": 8 })
    }

    #[test]
    fn groups_named_items_by_first_appearance_and_keeps_unnamed_singletons() {
        let items = vec![
            item(serde_json::json!({"event_id":10,"region_id":1,"group":"a"})),
            item(serde_json::json!({"event_id":11,"mask_target":rect()})),
            item(serde_json::json!({"event_id":12,"region_id":2,"group":"b"})),
            item(serde_json::json!({"event_id":13,"region_id":3,"group":"a"})),
        ];
        assert_eq!(
            validate(&args(), &items, (100, 100)).unwrap(),
            vec![vec![0, 3], vec![1], vec![2]]
        );
    }

    #[test]
    fn rejects_unknown_fields_and_invalid_rectangles() {
        assert!(
            serde_json::from_value::<BatchItem>(serde_json::json!({
                "event_id": 1, "region_id": 1, "extra": true
            }))
            .is_err()
        );
        let invalid = item(
            serde_json::json!({"event_id":10,"mask_target":{"x":95,"y":0,"width":10,"height":1}}),
        );
        assert!(validate(&args(), &[invalid], (100, 100)).is_err());
    }

    #[test]
    fn enforces_primary_unique_ids_group_size_and_group_name() {
        let wrong_primary = item(serde_json::json!({"event_id":11,"region_id":1}));
        assert!(validate(&args(), &[wrong_primary], (100, 100)).is_err());
        let duplicate = vec![
            item(serde_json::json!({"event_id":10,"region_id":1})),
            item(serde_json::json!({"event_id":10,"region_id":2})),
        ];
        assert!(validate(&args(), &duplicate, (100, 100)).is_err());
        let duplicate_region = vec![
            item(serde_json::json!({"event_id":10,"region_id":1})),
            item(serde_json::json!({"event_id":11,"region_id":1})),
        ];
        assert!(validate(&args(), &duplicate_region, (100, 100)).is_err());
        let too_many = (0..9)
            .map(|n| {
                item(serde_json::json!({
                    "event_id": 10 + n,
                    "region_id": 1 + n,
                    "group": "g"
                }))
            })
            .collect::<Vec<_>>();
        assert!(validate(&args(), &too_many, (100, 100)).is_err());
        let blank = item(serde_json::json!({"event_id":10,"region_id":1,"group":"  "}));
        assert!(validate(&args(), &[blank], (100, 100)).is_err());
    }

    #[test]
    fn shared_intervals_accept_small_differences_and_reject_disjoint_or_distant_events() {
        assert_eq!(
            shared_intervals(&[vec![0, 1]], &[(100, 500), (110, 490)]).unwrap(),
            vec![(110, 490)]
        );
        assert!(shared_intervals(&[vec![0, 1]], &[(100, 500), (500, 900)]).is_err());
        assert!(shared_intervals(&[vec![0, 1]], &[(100, 500), (201, 601)]).is_err());
    }

    #[test]
    fn checks_eleven_groups_with_ten_millisecond_boundary_differences() {
        let groups = vec![(0..11).collect::<Vec<_>>()];
        let intervals = (0..11)
            .map(|i| (100 + i * 10, 900 + i * 10))
            .collect::<Vec<_>>();
        let shared = shared_intervals(&groups, &intervals).unwrap();
        assert_eq!(shared, vec![(200, 900)]);
    }
}
