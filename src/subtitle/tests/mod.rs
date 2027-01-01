use super::ass::{hash, is_drawing};
use super::automation::{GradientPlan, is_per_character_effect};
use super::*;
use std::fs;

mod ass_events;
mod editing;
mod gradients;
mod integrity;
mod queries;

fn ass_fixture() -> std::path::PathBuf {
    std::path::PathBuf::from("tests/fixtures/sample.ass")
}

fn direct_event(start: &str, end: &str, text: &str) -> NewAssEvent {
    NewAssEvent {
        start: start.to_owned(),
        end: end.to_owned(),
        text: text.to_owned(),
        style: None,
        layer: None,
        name: None,
        margin_l: None,
        margin_r: None,
        margin_v: None,
        effect: None,
    }
}

fn ass_patch(id: usize) -> AssEventPatch {
    AssEventPatch {
        id,
        start: None,
        end: None,
        style: None,
        layer: None,
        name: None,
        margin_l: None,
        margin_r: None,
        margin_v: None,
        effect: None,
        raw_text: None,
        allow_escape_changes: false,
    }
}

fn small_ass() -> &'static str {
    "[Script Info]\nTitle: Test\n[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Lato\nStyle: Sign,Lato\n[Events]\nFormat: Start, End, Style, Layer, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,0,,0,0,0,,Hello\\Nworld\nComment: keep this\nDialogue: 0:00:03.00,0:00:04.00,Sign,1,,0,0,0,,Second\nDialogue: 0:00:05.00,0:00:06.00,Default,0,,0,0,0,,Third\n"
}
