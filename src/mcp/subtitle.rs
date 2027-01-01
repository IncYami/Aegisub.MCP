use super::*;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ListArgs {
    pub(super) path: String,
    #[serde(default)]
    pub(super) offset: usize,
    #[serde(default)]
    pub(super) limit: Option<usize>,
    #[serde(default)]
    pub(super) query: Option<String>,
    #[serde(default)]
    pub(super) query_regex: bool,
    #[serde(default)]
    pub(super) contexts: Vec<ContextArgs>,
    #[serde(default)]
    pub(super) proximity_ms: Option<u32>,
    #[serde(default)]
    pub(super) start_ms: Option<u64>,
    #[serde(default)]
    pub(super) end_ms: Option<u64>,
    #[serde(default)]
    pub(super) style: Option<String>,
    #[serde(default)]
    pub(super) kind: Option<String>,
    #[serde(default)]
    pub(super) layer: Option<String>,
    #[serde(default)]
    pub(super) include_raw: bool,
    /// Include the ASS layer, actor name, margins, and effect when available.
    #[serde(default)]
    pub(super) include_metadata: bool,
    #[serde(default)]
    pub(super) diagnose_context: bool,
    #[serde(default)]
    pub(super) changed_since_path: Option<String>,
    #[serde(default)]
    pub(super) changed_since_revision: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ListGroupsArgs {
    pub(super) path: String,
    #[serde(default)]
    pub(super) offset: usize,
    #[serde(default)]
    pub(super) limit: Option<usize>,
    #[serde(default)]
    pub(super) query: Option<String>,
    #[serde(default)]
    pub(super) query_regex: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct GetArgs {
    pub(super) path: String,
    pub(super) id: usize,
    #[serde(default)]
    pub(super) include_raw: bool,
    /// Include the ASS layer, actor name, margins, and effect when available.
    #[serde(default)]
    pub(super) include_metadata: bool,
    #[serde(default)]
    pub(super) contexts: Vec<ContextArgs>,
    #[serde(default)]
    pub(super) proximity_ms: Option<u32>,
    #[serde(default)]
    pub(super) diagnose_context: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ContextArgs {
    pub(super) name: String,
    pub(super) path: String,
    /// Restrict this track to selected styles. An empty list accepts all styles.
    #[serde(default)]
    pub(super) styles: Vec<String>,
    /// Select text or drawing. The default excludes drawings.
    #[serde(default)]
    pub(super) kind: Option<String>,
    /// Shift source times for matching only. Positive values move the source later.
    #[serde(default)]
    pub(super) offset_ms: i64,
}

pub(super) fn context_tracks(args: Vec<ContextArgs>) -> Vec<crate::subtitle::ContextTrack> {
    args.into_iter()
        .map(|context| crate::subtitle::ContextTrack {
            name: context.name,
            path: context.path,
            styles: context.styles,
            kind: context.kind,
            offset_ms: context.offset_ms,
        })
        .collect()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ReplaceArgs {
    pub(super) path: String,
    pub(super) id: usize,
    pub(super) expected_revision: String,
    pub(super) visible_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ReplaceGroupArgs {
    pub(super) path: String,
    pub(super) group_id: usize,
    pub(super) expected_revision: String,
    pub(super) source_text: String,
    pub(super) translated_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct SegmentArgs {
    pub(super) path: String,
    pub(super) id: usize,
    pub(super) expected_revision: String,
    pub(super) old_text: String,
    pub(super) new_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct BatchEditArgs {
    pub(super) id: usize,
    pub(super) visible_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct BatchArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) edits: Vec<BatchEditArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct PrepareSubtitleArgs {
    pub(super) source_path: String,
}

#[tool_router(router=subtitle_prepare_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Save a timestamped .ORIGINAL copy of an existing ASS, SSA, SRT or WebVTT subtitle in a sibling .autosave directory, then authorize edits to the original file in this server session. Edits save the displaced version in .autosave with an .AUTOSAVE suffix. Original copies and displaced versions are never edited by MCP tools. Returns editable_path, backup_path and the current revision."
    )]
    pub(super) fn prepare_subtitle(
        &self,
        Parameters(args): Parameters<PrepareSubtitleArgs>,
    ) -> CallToolResult {
        match crate::subtitle::prepare_subtitle(&args.source_path) {
            Ok(prepared) => {
                if let Err(message) = self.register_editable_file(&prepared.editable_path) {
                    return tool_error(message);
                }
                tool_result(Ok(prepared))
            }
            Err(error) => tool_result::<crate::subtitle::PreparedSubtitleResult>(Err(error)),
        }
    }
}

#[tool_router(router=subtitle_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "List ASS Dialogue events or SRT/WebVTT cues. Paginate with offset and limit (max 200); filter by visible-text query, overlapping [start_ms,end_ms), style, ASS layer, or kind=text|drawing. The query is a case-insensitive substring; set query_regex to treat it as a case-insensitive regular expression instead. include_raw returns ASS Text fields in a window. changed_since_path and changed_since_revision compare event positions when counts are unchanged; exact reorders are rejected. Use audit_subtitle for structural changes. Set include_metadata for ASS layer, name, margins, and effect. Each context track accepts styles, kind, and offset_ms. Positive offsets move the source later for matching. Context tracks align by time. Set diagnose_context to true. It adds candidates withheld by ambiguous or insufficient matching. Returns current revision."
    )]
    pub(super) fn list_events(&self, Parameters(args): Parameters<ListArgs>) -> CallToolResult {
        let contexts = context_tracks(args.contexts);
        tool_result(crate::subtitle::list_events_filtered(
            &args.path,
            args.offset,
            args.limit.unwrap_or(50).min(200),
            &contexts,
            args.proximity_ms.unwrap_or(500),
            &crate::subtitle::EventFilters {
                query: args.query,
                query_regex: args.query_regex,
                start_ms: args.start_ms,
                end_ms: args.end_ms,
                style: args.style,
                kind: args.kind,
                layer: args.layer,
                include_raw: args.include_raw,
                include_metadata: args.include_metadata,
                diagnose_context: args.diagnose_context,
                changed_since_path: args.changed_since_path,
                changed_since_revision: args.changed_since_revision,
            },
        ))
    }

    #[tool(
        description = "List subtitle text grouped by exact visible text across the entire ASS, SRT, or WebVTT file. Grouping ignores ASS override tags and does not depend on style, timing, or adjacency. Returns one group per distinct text, including single occurrences, with member IDs, timing, styles, revision, and whether one translation can be applied automatically to every occurrence. The query is a case-insensitive substring; set query_regex to treat it as a case-insensitive regular expression instead. Internal ASS tags that need event-specific placement are flagged. Read-only."
    )]
    pub(super) fn list_text_groups(
        &self,
        Parameters(args): Parameters<ListGroupsArgs>,
    ) -> CallToolResult {
        tool_result(crate::subtitle::list_text_groups(
            &args.path,
            args.offset,
            args.limit.unwrap_or(50).min(200),
            args.query.as_deref(),
            args.query_regex,
        ))
    }

    #[tool(
        description = "Get one ASS Dialogue event or SRT/WebVTT cue by its one-based ID. ASS tags are hidden by default; set include_raw to inspect source text. Set include_metadata for ASS layer, name, margins, and effect. Each context track accepts styles, kind, and offset_ms. Positive offsets move the source later for matching. Context tracks align by time. Set diagnose_context to true. It also reports rejected or ambiguous candidates. Returns the file revision required for editing."
    )]
    pub(super) fn get_event(&self, Parameters(args): Parameters<GetArgs>) -> CallToolResult {
        let contexts = context_tracks(args.contexts);
        tool_result(crate::subtitle::get_event_with_options(
            &args.path,
            args.id,
            args.include_raw,
            args.include_metadata,
            &contexts,
            args.proximity_ms.unwrap_or(500),
            args.diagnose_context,
        ))
    }

    #[tool(
        description = "Replace visible text in an editable subtitle prepared by prepare_subtitle or created by create_ass. Requires the revision from get_event/list_events; fails if the file changed. For ASS, keep every {1}, {2}, etc. tag marker exactly once and in order. Preserves the rest of the file and returns autosave_path for the displaced version."
    )]
    pub(super) fn replace_text(&self, Parameters(args): Parameters<ReplaceArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::replace_text(
            &args.path,
            args.id,
            &args.expected_revision,
            &args.visible_text,
        ))
    }

    #[tool(
        description = "Apply one translation to every occurrence of an exact visible-text group in a registered editable subtitle. Use group_id, source_text, and expected_revision from list_text_groups. Includes dialogue and signs regardless of style or distance in the file. Validates every event before one atomic write; rejects groups containing read-only events or internal ASS tags whose translated placement is ambiguous. Preserves leading and trailing ASS tags, rebuilds supported per-character gradients, and returns autosave_path."
    )]
    pub(super) fn replace_text_group(
        &self,
        Parameters(args): Parameters<ReplaceGroupArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::replace_text_group(
            &args.path,
            args.group_id,
            &args.expected_revision,
            &args.source_text,
            &args.translated_text,
        ))
    }

    #[tool(
        description = "Replace one unique text segment in an editable subtitle prepared by prepare_subtitle or created by create_ass. Requires the current file revision. The search must occur exactly once; in ASS it cannot cross override tags. Returns autosave_path for the displaced version."
    )]
    pub(super) fn replace_segment(
        &self,
        Parameters(args): Parameters<SegmentArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(crate::subtitle::replace_segment(
            &args.path,
            args.id,
            &args.expected_revision,
            &args.old_text,
            &args.new_text,
        ))
    }

    #[tool(
        description = "Atomically replace visible text in multiple events or cues of one editable subtitle prepared by prepare_subtitle or created by create_ass. Every edit must pass validation; duplicate IDs, stale revisions and invalid tag markers reject the entire batch without writing. Returns autosave_path for the displaced version."
    )]
    pub(super) fn replace_text_batch(
        &self,
        Parameters(args): Parameters<BatchArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let edits = args
            .edits
            .into_iter()
            .map(|edit| crate::subtitle::TextEdit {
                id: edit.id,
                visible_text: edit.visible_text,
            })
            .collect::<Vec<_>>();
        tool_result(crate::subtitle::replace_text_batch(
            &args.path,
            &args.expected_revision,
            &edits,
        ))
    }
}
