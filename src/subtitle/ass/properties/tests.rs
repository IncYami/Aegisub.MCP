use super::{StyleChange, inspect_ass, update_ass};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn property_and_style_changes_preserve_unrelated_bytes() {
    let source = FIXTURE
        .replace("Title: Regression", "Title: Regression\n; Title: Keep")
        .replace(
            "Default,,0,0,0,,{\\rAlternate}Hello",
            " *Alternate ,,0,0,0,,{\\rAlternate \\bord2}Hello, Alternate",
        );
    let (_dir, path) = temp_ass(source.as_bytes());
    let info = BTreeMap::from([
        ("Title".into(), None),
        ("WrapStyle".into(), Some("2".into())),
    ]);
    let actions = [change(
        json!({"action":"rename","name":"Alternate","new_name":"Side"}),
    )];
    let saved = update_ass(&path, &revision(&path), &info, &actions).unwrap();
    assert_eq!(
        fs::read_to_string(
            serde_json::to_value(saved).unwrap()["autosave_path"]
                .as_str()
                .unwrap()
        )
        .unwrap(),
        source
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source
            .replace("Title: Regression", "WrapStyle: 2")
            .replace("Alternate", "Side")
            .replace("Hello, Side", "Hello, Alternate")
    );
}

#[test]
fn reject_invalid_values_before_writing() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    let rev = revision(&path);
    for (key, value) in [
        ("WrapStyle", "4"),
        ("PlayResX", "-1"),
        ("Title", "Title\n[Events]"),
        ("YCbCr Matrix", "709"),
    ] {
        let info = BTreeMap::from([(key.into(), Some(value.into()))]);
        assert!(update_ass(&path, &rev, &info, &[]).is_err());
    }
    for fields in [
        json!({"Alignment":"10"}),
        json!({"Fontsize":"NaN"}),
        json!({"Fontname":"A,B"}),
        json!({"Name":"Other"}),
    ] {
        let action = change(json!({"action":"update","name":"Default","fields":fields}));
        assert!(update_ass(&path, &rev, &BTreeMap::new(), &[action]).is_err());
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), FIXTURE);
}

const FIXTURE: &str = "[Script Info]\nTitle: Regression\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,1,2,0,2,20,20,20,1\nStyle: Alternate,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,1,2,0,2,20,20,20,1\nStyle: Unused,Arial,32,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,1,2,0,2,20,20,20,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\rAlternate}Hello\nComment: 0,0:00:02.00,0:00:03.00,Alternate,,0,0,0,,A note\n";

fn temp_ass(content: &[u8]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("working.ass");
    fs::write(&path, content).unwrap();
    (dir, path.to_str().unwrap().to_owned())
}

fn revision(path: &str) -> String {
    serde_json::to_value(inspect_ass(path).unwrap()).unwrap()["revision"]
        .as_str()
        .expect("inspection revision")
        .to_owned()
}

fn change(value: Value) -> StyleChange {
    serde_json::from_value(value).unwrap()
}

fn update(path: &str, rev: &str, changes: Vec<StyleChange>) -> Value {
    let info = BTreeMap::new();
    serde_json::to_value(update_ass(path, rev, &info, &changes).unwrap()).unwrap()
}

#[test]
fn invalid_batch_does_not_write_or_create_autosave() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    let before = fs::read(&path).unwrap();
    let styles = vec![
        change(json!({"action":"rename", "name":"Alternate", "new_name":"Side"})),
        change(json!({"action":"delete", "name":"Missing"})),
    ];
    let result = update_ass(&path, &revision(&path), &BTreeMap::new(), &styles);
    assert!(result.is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(
        !Path::new(&path)
            .parent()
            .unwrap()
            .join(".autosave")
            .exists()
    );
}

#[test]
fn update_preserves_bom_crlf_and_unedited_bytes() {
    let crlf = format!("\u{feff}{}", FIXTURE.replace('\n', "\r\n"));
    let (_dir, path) = temp_ass(crlf.as_bytes());
    let before = fs::read(&path).unwrap();
    let mut info = BTreeMap::new();
    info.insert("Title".to_owned(), Some("Changed".to_owned()));
    let result = update_ass(&path, &revision(&path), &info, &[]).unwrap();
    let after = fs::read(&path).unwrap();
    assert!(after.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(after.windows(2).any(|w| w == b"\r\n"));
    assert_eq!(
        after.iter().filter(|b| **b == b'\n').count(),
        after.windows(2).filter(|w| *w == b"\r\n").count()
    );
    let expected = String::from_utf8(before)
        .unwrap()
        .replace("Title: Regression\r\n", "Title: Changed\r\n")
        .into_bytes();
    assert_eq!(after, expected);
    let serialized = serde_json::to_value(result).unwrap();
    assert!(serialized["revision"].as_str().is_some());
    assert!(serialized["autosave_path"].as_str().is_some());
}

#[test]
fn rename_updates_dialogue_comment_and_inline_reset_references() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    update(
        &path,
        &revision(&path),
        vec![change(json!({
            "action":"rename", "name":"Alternate", "new_name":"Side"
        }))],
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("Dialogue: 0,0:00:01.00,0:00:02.00,Default"));
    assert!(text.contains("{\\rSide}Hello"));
    assert!(text.contains("Comment: 0,0:00:02.00,0:00:03.00,Side"));
    let inspected = serde_json::to_value(inspect_ass(&path).unwrap()).unwrap();
    assert!(inspected["missing_styles"].as_array().unwrap().is_empty());
}

#[test]
fn delete_and_create_styles_in_one_update() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    update(
        &path,
        &revision(&path),
        vec![
            change(json!({"action":"delete", "name":"Unused"})),
            change(
                json!({"action":"create", "name":"New", "based_on":"Default", "fields":{"Fontname":"Noto Sans"}}),
            ),
        ],
    );
    let inspected = serde_json::to_value(inspect_ass(&path).unwrap()).unwrap();
    let styles = inspected["styles"].as_array().unwrap();
    assert_eq!(styles.len(), 3);
    assert!(styles.iter().any(|s| s["name"] == "Default"));
    assert!(!styles.iter().any(|s| s["name"] == "Unused"));
    let created = styles.iter().find(|s| s["name"] == "New").unwrap();
    assert_eq!(created["fields"]["fontname"], "Noto Sans");
}

#[test]
fn delete_rejects_in_use_style_without_writing() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    let before = fs::read(&path).unwrap();
    let result = update_ass(
        &path,
        &revision(&path),
        &BTreeMap::new(),
        &[change(json!({"action":"delete", "name":"Alternate"}))],
    );
    assert!(result.is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn stale_revision_is_rejected_without_a_second_write() {
    let (_dir, path) = temp_ass(FIXTURE.as_bytes());
    let stale = revision(&path);
    update(
        &path,
        &stale,
        vec![change(json!({
            "action":"update", "name":"Default", "fields":{"Fontname":"Noto Sans"}
        }))],
    );
    let after_first = fs::read(&path).unwrap();
    let result = update_ass(&path, &stale, &BTreeMap::new(), &[]);
    assert!(result.is_err());
    assert_eq!(fs::read(&path).unwrap(), after_first);
}
