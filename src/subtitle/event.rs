use serde::Serialize;
use std::{collections::BTreeMap, ops::Range, sync::Arc};

#[derive(Debug)]
pub(crate) struct Event {
    pub(crate) id: usize,
    pub(crate) format: SubtitleFormat,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) style: String,
    pub(crate) layer: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) style_defaults: Option<Arc<BTreeMap<String, String>>>,
    pub(crate) raw_text: String,
    pub(crate) text_range: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SubtitleFormat {
    Ass,
    Srt,
    Vtt,
}
