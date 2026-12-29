use super::{prepare_subtitle, replace_text};
use std::{fs, os::windows::fs::OpenOptionsExt};

const SAMPLE: &str = "\u{feff}[Events]\r\nFormat: Start, End, Style, Text\r\nDialogue: 0:00:01.00,0:00:02.00,Default,Original 日本語\r\n";

fn autosaves(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(directory.join(".autosave"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".AUTOSAVE.ass"))
        })
        .collect()
}

#[test]
fn open_handle_without_delete_sharing_blocks_edit_without_autosave_candidate() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("locked.ass");
    fs::write(&source, SAMPLE).unwrap();
    let prepared = prepare_subtitle(source.to_str().unwrap()).unwrap();

    let handle = fs::OpenOptions::new()
        .read(true)
        // Allow reads and writes, but deny FILE_SHARE_DELETE so ReplaceFileW fails.
        .share_mode(0x1 | 0x2)
        .open(&source)
        .unwrap();
    assert!(replace_text(&prepared.editable_path, 1, &prepared.revision, "Blocked").is_err());
    assert_eq!(fs::read(&source).unwrap(), SAMPLE.as_bytes());
    assert!(autosaves(directory.path()).is_empty());

    drop(handle);
    assert_eq!(fs::read(&source).unwrap(), SAMPLE.as_bytes());
    let edited = replace_text(&prepared.editable_path, 1, &prepared.revision, "Allowed").unwrap();
    assert!(fs::read_to_string(&source).unwrap().contains("Allowed"));
    assert_eq!(fs::read(&edited.autosave_path).unwrap(), SAMPLE.as_bytes());
}

#[test]
fn unicode_path_keeps_original_and_each_displaced_revision_across_edits() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("字幕-épisode.ass");
    fs::write(&source, SAMPLE).unwrap();
    let prepared = prepare_subtitle(source.to_str().unwrap()).unwrap();
    assert_eq!(fs::read(&prepared.backup_path).unwrap(), SAMPLE.as_bytes());

    let first = replace_text(&prepared.editable_path, 1, &prepared.revision, "第一版").unwrap();
    let first_content = fs::read(&source).unwrap();
    let second = replace_text(&prepared.editable_path, 1, &first.revision, "二版").unwrap();

    assert_eq!(fs::read(&prepared.backup_path).unwrap(), SAMPLE.as_bytes());
    assert_eq!(fs::read(&first.autosave_path).unwrap(), SAMPLE.as_bytes());
    assert_eq!(fs::read(&second.autosave_path).unwrap(), first_content);
    assert!(
        fs::read(&source)
            .unwrap()
            .windows("二版".len())
            .any(|part| part == "二版".as_bytes())
    );
    assert_eq!(autosaves(directory.path()).len(), 2);
}
