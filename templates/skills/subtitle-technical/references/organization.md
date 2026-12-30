# Event organization

Use the shared [MCP file guide](../../../references/mcp.md) for file reads, writes, audits, and recovery. This reference covers event organization choices.

## Classify events

Use one `[Events]` section. Keep groups logical. Do not insert section labels or empty dialogue events.

For a new project, plan the order before import. For an existing file, keep the physical order unless the user requests sorting and project rules permit it.

| Order | Group | Typical styles |
|---|---|---|
| 1 | Dialogue, narration, and thoughts | `Default`, `Default-Alt` |
| 2 | Songs | `Song`, `Song-JP`, `Song-Romaji`, `OP`, `ED` |
| 3 | Signs and visual effects | `Sign`, `Title` |

Check the style, raw text, timing, layer, nearby events, and available frames. A positioned event can contain dialogue. A sign can use `Default`. A drawing can mask part of the image.

Keep related effects together, including events without visible text. Preserve ambiguous events and report their IDs.

## Sort events safely

1. Check order constraints and references to event IDs. If the master requires a one-to-one match, use filters and keep the physical order. If notes contain IDs, plan the ID mapping before any move.
2. Within each group, sort by start time. Keep the original order for ties. Preserve the relative order of overlapping components that depend on it, especially within one layer. Keep related comments, karaoke templates, and automation blocks together. Never change `Layer` to force a sort order.
3. Prefer a single atomic sort with a preview and a complete ID map. If the server only supports `move_ass_event`, use it for isolated, safe moves. It moves one event and leaves comments in place. Read the new IDs and revision after each move.
4. If a full sort requires unsafe moves, report the limitation. Do not delete and recreate events or copy only their text.
5. Check the event count and compare all complete event lines, including duplicate counts. Verify the old and new IDs and their links to comments. If sorting could change the composition, keep the block in place and report the exception.

Use separate batches for style migration and sorting.

## Add or remove events safely

- For requested new events, use `create_ass_events` on a registered working ASS. Check timing, text, style, and layer.
- For an authorized import, check the source IDs and requested order.
  `insert_events_from_source` copies timing and text into new `Default` events. It omits source style definitions.
- Before an authorized removal with `delete_ass_events`, check comments, effects, notes, and other dependencies.
  Refresh the revision and event IDs. Verify each affected locator.

## Clean up

Identify apparently unused styles, missing definitions, invalid resets, and possible duplicates. Check dependencies before removal.

Preserve drawings, comments, attachments, credits, editor data, and events that only look identical. Remove only items within the requested scope that have no remaining dependencies. Verify the exact changes afterward.
