# Compare subtitle tracks

Use time matches to locate evidence. Check meaning, speakers, and visual content separately.
For editorial review alone, use the target text. For viewer notes, inspect only evidence for approved entries.

## Select the tracks

1. Identify the working subtitle, master subtitle, and source of meaning for each content type.
2. Check the episode, cut, and timing at several points. A different opening or recap can shift only part of a track.
3. Use the working subtitle as `path` when its event IDs define the task.
   Add up to eight supporting tracks to `contexts`. Give each track a unique, nonempty `name` and a `path`.
4. Check `context_revisions` by track name. If a source revision changes between pages, verify the affected passages again.

For example, request a page of dialogue with `list_events`. Replace the paths and style with the actual inputs.

```json
{
  "path": "/project/working.ass",
  "style": "Default",
  "contexts": [
    {"name": "source", "path": "/project/source.srt"},
    {"name": "master", "path": "/project/master.ass", "styles": ["Default"], "kind": "text", "offset_ms": 0}
  ],
  "offset": 0,
  "limit": 20,
  "diagnose_context": true,
  "proximity_ms": 0
}
```

Top-level filters select main events. Set these optional fields separately for each supporting track.

- Use `styles` for a list of accepted style names. Omit it or use an empty list for all styles.
- Use `kind: "text"` by default. For masks, request `kind: "drawing"` separately. Drawing matches have empty text.
- Use `offset_ms` only for a verified constant shift. Positive values move the supporting track later for matching.
  For example, use `-800` when the source is 800 ms late. Returned source times stay unchanged.

Check the match style, kind, layer, and actor name when available.
For complete ASS fields, call `get_event` on the supporting file with `source_id` as `id` and `include_metadata: true`.
For an isolated check, use `get_event` on the working file with `id` and the same `contexts`.

## Interpret each result

| Method or diagnostic status | Action |
|---|---|
| `exact` | Check the function of the event even when both boundaries match. |
| `overlap` | Check `overlap_ms`, the complete clause, and adjacent events. |
| `proximity` | Check `distance_ms` and the scene. Confirm the speaker and sequence before using nearby text. |
| `multiple_matches` | Inspect each accepted event. Separate consecutive clauses from simultaneous layers. |
| `ambiguous_or_insufficient_overlap` | Inspect `candidate_ids` in the source track. Leave unresolved meaning open. |
| `no_candidate` | Check the cut and source coverage. Search a wider time range directly in the source. |

Read accepted matches in `contexts` under each track name.
With `diagnose_context: true`, inspect `context_diagnostics` for each track.
If a clause seems incomplete or contradictory, check adjacent events first. Inspect relevant `withheld_ids` only if needed.

The default proximity window is 500 ms. Set `proximity_ms` to zero to disable nearby matches.
Proximity applies only when no event overlaps. It cannot correct an offset between cuts.
For a variable offset or a server without track filters, query the corresponding interval in the supporting file with `start_ms` and `end_ms`.
Keep the source timing intact.

## Resolve the passage

- For split or merged dialogue, read the complete thought across both tracks.
  Assign each clause once. Keep intentional repetition and the original reveal order.
- For a sign, confirm the on-screen wording from the designated source or image.
  Simultaneous speech cannot establish the sign text. Check repeated layers before editing.
- For a song, verify the language, translation track, and segmentation. Preserve intentional parallel tracks.
- For a viewer note, distinguish the evidence passage from the reveal point and display interval.
  Recheck all three after a timing or wording change. Never transfer approval by ID alone.

If evidence conflicts, follow the project source policy. Report consequential uncertainty in the response or requested [episode Journal](journal.md).
For a read-only request, report the unresolved passage in the response.
