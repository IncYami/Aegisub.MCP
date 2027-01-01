use super::*;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InspectAssArgs {
    pub(super) path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdateAssArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    /// Set Script Info keys to ASS strings. Use null to remove an optional key.
    #[serde(default)]
    pub(super) script_info: std::collections::BTreeMap<String, Option<String>>,
    /// Apply actions in order. Use ASS column names and string values in fields.
    #[serde(default)]
    pub(super) styles: Vec<crate::subtitle::StyleChange>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct CreateAssArgs {
    pub(super) destination_path: String,
    #[serde(default = "default_title")]
    pub(super) title: String,
    #[serde(default = "default_play_res_x")]
    pub(super) play_res_x: u32,
    #[serde(default = "default_play_res_y")]
    pub(super) play_res_y: u32,
    #[serde(default = "default_font_name")]
    pub(super) font_name: String,
    #[serde(default)]
    pub(super) font_size: Option<u32>,
}

pub(super) fn default_title() -> String {
    "Untitled".to_owned()
}

pub(super) fn default_play_res_x() -> u32 {
    1920
}

pub(super) fn default_play_res_y() -> u32 {
    1080
}

pub(super) fn default_font_name() -> String {
    "Lato".to_owned()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct InsertEventsArgs {
    pub(super) destination_path: String,
    pub(super) expected_revision: String,
    pub(super) source_path: String,
    pub(super) source_ids: Vec<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct CreateAssEventArgs {
    pub(super) start: String,
    pub(super) end: String,
    pub(super) text: String,
    #[serde(default)]
    pub(super) style: Option<String>,
    #[serde(default)]
    pub(super) layer: Option<String>,
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(default)]
    pub(super) margin_l: Option<String>,
    #[serde(default)]
    pub(super) margin_r: Option<String>,
    #[serde(default)]
    pub(super) margin_v: Option<String>,
    #[serde(default)]
    pub(super) effect: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct CreateAssEventsArgs {
    pub(super) destination_path: String,
    pub(super) expected_revision: String,
    pub(super) events: Vec<CreateAssEventArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct AssEventPatchArgs {
    pub(super) id: usize,
    #[serde(default)]
    pub(super) start: Option<String>,
    #[serde(default)]
    pub(super) end: Option<String>,
    #[serde(default)]
    pub(super) style: Option<String>,
    #[serde(default)]
    pub(super) layer: Option<String>,
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(default)]
    pub(super) margin_l: Option<String>,
    #[serde(default)]
    pub(super) margin_r: Option<String>,
    #[serde(default)]
    pub(super) margin_v: Option<String>,
    #[serde(default)]
    pub(super) effect: Option<String>,
    #[serde(default)]
    pub(super) raw_text: Option<String>,
    #[serde(default)]
    pub(super) allow_escape_changes: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct UpdateAssEventsArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) patches: Vec<AssEventPatchArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct DeleteAssEventsArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) ids: Vec<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct MoveAssEventArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) id: usize,
    #[serde(default)]
    pub(super) before_id: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct RestoreAssVersionArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) version_path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct AuditPolicyArgs {
    #[serde(default = "default_audit_fields")]
    pub(super) allowed_fields: Vec<String>,
    #[serde(default)]
    pub(super) allowed_event_ids: Vec<usize>,
    #[serde(default)]
    pub(super) allow_non_dialogue_changes: bool,
    #[serde(default)]
    pub(super) allow_event_count_changes: bool,
    #[serde(default)]
    pub(super) allow_reordering: bool,
    #[serde(default)]
    pub(super) allow_gradient_rebuild: bool,
}

pub(super) fn default_audit_fields() -> Vec<String> {
    vec!["Text".to_owned()]
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct AuditArgs {
    pub(super) baseline_path: String,
    pub(super) edited_path: String,
    pub(super) expected_baseline_revision: String,
    pub(super) expected_edited_revision: String,
    #[serde(default)]
    pub(super) policy: Option<AuditPolicyArgs>,
    #[serde(default)]
    pub(super) include_unchanged_ids: bool,
    #[serde(default)]
    pub(super) offset: usize,
    #[serde(default)]
    pub(super) limit: Option<usize>,
}

#[tool_router(router=ass_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Read Script Info, V4+ style definitions, style references and the current revision without registration or file changes."
    )]
    pub(super) fn inspect_ass(
        &self,
        Parameters(args): Parameters<InspectAssArgs>,
    ) -> CallToolResult {
        tool_result(crate::subtitle::inspect_ass(&args.path))
    }

    #[tool(
        description = "Update Script Info and global styles in one registered ASS file. Use the current revision. Create a style from an existing style, update fields, rename with event and reset references, or delete an unused style. The server saves the previous version. Resolution changes do not scale events or styles."
    )]
    pub(super) fn update_ass(&self, Parameters(args): Parameters<UpdateAssArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::update_ass(
            &args.path,
            &args.expected_revision,
            &args.script_info,
            &args.styles,
        ))
    }

    #[tool(
        description = "Create a new empty ASS subtitle with a complete base script, one Default style and an Events format. Requires a destination_path ending in .ass; existing files are never overwritten. Optional title, play_res_x, play_res_y, font_name and font_size customize the base. At 1920x1080 the default style uses Lato 80, bold, near-white text, 3.75 outline, 2.25 shadow, and 120/120/60 margins. Style dimensions scale with script resolution. The returned working_path is registered for edits in this server session."
    )]
    pub(super) fn create_ass(&self, Parameters(args): Parameters<CreateAssArgs>) -> CallToolResult {
        if std::path::Path::new(&args.destination_path)
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return tool_error("Cannot create an editable subtitle inside .autosave");
        }
        let options = crate::subtitle::AssTemplateOptions {
            title: args.title,
            play_res_x: args.play_res_x,
            play_res_y: args.play_res_y,
            font_name: args.font_name,
            font_size: args.font_size,
        };
        match crate::subtitle::create_ass(&args.destination_path, &options) {
            Ok(created) => {
                if let Err(message) = self.register_editable_file(&created.working_path) {
                    return tool_error(message);
                }
                tool_result(Ok(created))
            }
            Err(error) => tool_result::<crate::subtitle::AssCreationResult>(Err(error)),
        }
    }

    #[tool(
        description = "Insert one or more source cues into an editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Pass source_ids such as [1] or [1,2,3], source_path in ASS, SRT or WebVTT, destination_path, and expected_revision. Copies timing and text into new Default-style Dialogue events in the requested order. The imported source is never edited. Plain SRT/WebVTT cues only; ASS override text is retained. The batch is atomic and returns the new revision and autosave_path for the displaced subtitle."
    )]
    pub(super) fn insert_events_from_source(
        &self,
        Parameters(args): Parameters<InsertEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.destination_path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::insert_events_from_source(
            &args.destination_path,
            &args.expected_revision,
            &args.source_path,
            &args.source_ids,
        ))
    }

    #[tool(
        description = "Create one or more Dialogue events directly in an editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Pass destination_path, expected_revision, and an events array with start and end in h:mm:ss.cc format plus raw ASS text. Style defaults to Default; layer, name, margins, and effect are optional. Text may contain commas and valid ASS override tags, including unknown tags, but must remain on one physical line. Use a separate event for a pure vector path with a drawing mode and a final \\p0 block. All events are validated and written atomically using the destination Events Format field order. Returns created events, the new revision, and autosave_path."
    )]
    pub(super) fn create_ass_events(
        &self,
        Parameters(args): Parameters<CreateAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.destination_path) {
            return tool_error(message);
        }
        let events = args
            .events
            .into_iter()
            .map(|event| crate::subtitle::NewAssEvent {
                start: event.start,
                end: event.end,
                text: event.text,
                style: event.style,
                layer: event.layer,
                name: event.name,
                margin_l: event.margin_l,
                margin_r: event.margin_r,
                margin_v: event.margin_v,
                effect: event.effect,
            })
            .collect::<Vec<_>>();
        tool_result(crate::subtitle::create_ass_events(
            &args.destination_path,
            &args.expected_revision,
            &events,
        ))
    }

    #[tool(
        description = "Update fields or raw ASS Text in existing Dialogue events. Only registered .ass files are editable. Pass patches with IDs and selected fields; raw_text replaces the complete Text field, including override tags. Replace a pure drawing only with another supported drawing. ASS escape counts are preserved unless allow_escape_changes is explicitly true. Validates timing, style, fields, override-block structure, and supported positional tags before one atomic write. Requires expected_revision and returns field diffs, new revision, and autosave_path."
    )]
    pub(super) fn update_ass_events(
        &self,
        Parameters(args): Parameters<UpdateAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let patches = args
            .patches
            .into_iter()
            .map(|patch| crate::subtitle::AssEventPatch {
                id: patch.id,
                start: patch.start,
                end: patch.end,
                style: patch.style,
                layer: patch.layer,
                name: patch.name,
                margin_l: patch.margin_l,
                margin_r: patch.margin_r,
                margin_v: patch.margin_v,
                effect: patch.effect,
                raw_text: patch.raw_text,
                allow_escape_changes: patch.allow_escape_changes,
            })
            .collect::<Vec<_>>();
        tool_result(crate::subtitle::update_ass_events(
            &args.path,
            &args.expected_revision,
            &patches,
        ))
    }

    #[tool(
        description = "Delete selected Dialogue events from a registered .ass file in one atomic write. Requires current expected_revision and one or more unique IDs. Preserves all remaining bytes, creates an autosave, and returns removed IDs. Event IDs after a deletion are reassigned by file order; fetch a new revision and IDs before further edits."
    )]
    pub(super) fn delete_ass_events(
        &self,
        Parameters(args): Parameters<DeleteAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::delete_ass_events(
            &args.path,
            &args.expected_revision,
            &args.ids,
        ))
    }

    #[tool(
        description = "Move one Dialogue event before another Dialogue ID in a registered .ass file; omit before_id to move to the end. Preserves non-Dialogue lines in place and rejects moves across differing Events Format definitions. Requires current expected_revision, creates an autosave, and returns the moved event's new position. IDs change with order; fetch them again afterward."
    )]
    pub(super) fn move_ass_event(
        &self,
        Parameters(args): Parameters<MoveAssEventArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::move_ass_event(
            &args.path,
            &args.expected_revision,
            args.id,
            args.before_id,
        ))
    }

    #[tool(
        description = "Restore a registered .ass subtitle from its own sibling .autosave version. Requires current expected_revision and version_path. The currently active file is preserved as a new autosave before restoring the selected version. This restores the entire file; use update_ass_events to undo only selected event fields."
    )]
    pub(super) fn restore_ass_version(
        &self,
        Parameters(args): Parameters<RestoreAssVersionArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::restore_ass_version(
            &args.path,
            &args.expected_revision,
            &args.version_path,
        ))
    }

    #[tool(
        description = "Compare two exact ASS revisions without editing either file. Supply baseline_path and edited_path with both expected revision hashes. Reports changed event fields and tags, additions/removals, order and other-section changes, plus violations of an optional policy. Unchanged Text IDs are summarized as unchanged_text_count; pass include_unchanged_ids to also list them. Default policy allows Text edits only. Results are paginated; a report applies only to its returned revisions."
    )]
    pub(super) fn audit_subtitle(&self, Parameters(args): Parameters<AuditArgs>) -> CallToolResult {
        let policy = args.policy.unwrap_or(AuditPolicyArgs {
            allowed_fields: default_audit_fields(),
            allowed_event_ids: Vec::new(),
            allow_non_dialogue_changes: false,
            allow_event_count_changes: false,
            allow_reordering: false,
            allow_gradient_rebuild: false,
        });
        tool_result(crate::subtitle::audit_subtitle(
            &args.baseline_path,
            &args.edited_path,
            &args.expected_baseline_revision,
            &args.expected_edited_revision,
            &crate::subtitle::AuditPolicy {
                allowed_fields: policy.allowed_fields,
                allowed_event_ids: policy.allowed_event_ids,
                allow_non_dialogue_changes: policy.allow_non_dialogue_changes,
                allow_event_count_changes: policy.allow_event_count_changes,
                allow_reordering: policy.allow_reordering,
                allow_gradient_rebuild: policy.allow_gradient_rebuild,
            },
            args.include_unchanged_ids,
            args.offset,
            args.limit.unwrap_or(50).min(200),
        ))
    }
}
