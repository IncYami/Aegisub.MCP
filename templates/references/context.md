# Compare subtitle tracks

Use time matches to locate evidence. Check meaning, speakers, and visual content separately.
For editorial review alone, use the target text. For viewer notes, inspect only evidence for approved entries.

## Select the tracks

1. Identify the working subtitle, master subtitle, and source of meaning for each content type.
2. Check the episode, cut, and timing at several points. A different opening or recap can shift only part of a track.
3. Use the working subtitle as `path` when its event IDs define the task.
   Add up to eight supporting tracks to `contexts`. Give each track a unique, nonempty `name` and a `path`.
4. If a source revision matters, read that file directly and record its revision. Recheck it before delivery.

For example, request a page of dialogue with `list_events`. Replace the paths and style with the actual inputs.

```json
{
  "path": "/project/working.ass",
  "style": "Default",
  "contexts": [
    {"name": "source", "path": "/project/source.srt"},
    {"name": "master", "path": "/project/master.ass"}
  ],
  "offset": 0,
  "limit": 20,
  "diagnose_context": true,
  "proximity_ms": 0
}
```

The filters apply to the main track. A supporting track can return simultaneous dialogue, signs, and songs.
Use `get_event` on the supporting file with the returned `source_id` to inspect its style and raw text.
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
Check `withheld_ids` even when the server returns an accepted match. A withheld candidate can contain an adjacent clause.

The default proximity window is 500 ms. Set `proximity_ms` to zero to disable nearby matches.
Proximity applies only when no event overlaps. It cannot correct an offset between cuts.
For a known offset, query the corresponding interval in the supporting file with `start_ms` and `end_ms`.
Keep the source timing intact.

## Resolve the passage

- For split or merged dialogue, read the complete thought across both tracks.
  Assign each clause once. Keep intentional repetition and the original reveal order.
- For a sign, confirm the on-screen wording from the designated source or image.
  Simultaneous speech cannot establish the sign text. Check repeated layers before editing.
- For a song, verify the language, translation track, and segmentation. Preserve intentional parallel tracks.
- For a viewer note, distinguish the evidence passage from the reveal point and display interval.
  Recheck all three after a timing or wording change. Never transfer approval by ID alone.

If evidence conflicts, follow the project source policy. During production, record consequential uncertainty in the [episode Journal](journal.md).
For a read-only request, report the unresolved passage in the response.
