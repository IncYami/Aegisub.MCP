use crate::subtitle::event::{Event, SubtitleFormat};

pub(crate) struct Document {
    pub(crate) content: String,
    pub(crate) events: Vec<Event>,
    pub(crate) revision: String,
}

impl Document {
    pub(crate) fn format(&self) -> SubtitleFormat {
        self.events
            .first()
            .map(|event| event.format)
            .unwrap_or(SubtitleFormat::Ass)
    }
}
