use super::ass::hash;
use super::{Document, PreparedSubtitleResult, Result, error};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn autosave_dir(path: &Path) -> Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| error("Subtitle path has no parent"))?;
    let directory = parent.join(".autosave");
    match fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(error("Autosave path must be a real directory"));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&directory)
                    .map_err(|e| error(format!("Cannot inspect autosave directory: {e}")))?;
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(error("Autosave path must be a real directory"));
                }
            }
            Err(e) => return Err(error(format!("Cannot create autosave directory: {e}"))),
        },
        Err(e) => return Err(error(format!("Cannot inspect autosave directory: {e}"))),
    }
    Ok(directory)
}

pub(super) fn utc_timestamp(now: SystemTime) -> Result<String> {
    let elapsed = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| error("System clock predates the Unix epoch"))?;
    let seconds = elapsed.as_secs();
    let days =
        i64::try_from(seconds / 86_400).map_err(|_| error("System clock date is out of range"))?;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let hour = seconds % 86_400 / 3_600;
    let minute = seconds % 3_600 / 60;
    let second = seconds % 60;
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}-{minute:02}-{second:02}.{:09}Z",
        elapsed.subsec_nanos()
    ))
}

fn versioned_filename(
    source_path: &std::path::Path,
    stamp: &str,
    marker: &str,
    collision: usize,
) -> String {
    let stem = source_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("subtitle");
    let extension = source_path
        .extension()
        .and_then(|value| value.to_str())
        .expect("Subtitle extension was validated");
    let suffix = if collision == 0 {
        String::new()
    } else {
        format!("-{collision}")
    };
    format!("{stem}.{stamp}{suffix}.{marker}.{extension}")
}

pub fn prepare_subtitle(source: &str) -> Result<PreparedSubtitleResult> {
    let source_path = fs::canonicalize(source)
        .map_err(|e| error(format!("Cannot resolve source subtitle: {e}")))?;
    if source_path
        .components()
        .any(|component| component.as_os_str() == ".autosave")
    {
        return Err(error(
            "Files inside .autosave cannot be prepared for editing",
        ));
    }
    let document = Document::open(&source_path)?;
    let directory = autosave_dir(&source_path)?;
    let stamp = utc_timestamp(SystemTime::now())?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".subtitle-original-")
        .tempfile_in(&directory)
        .map_err(|e| error(format!("Cannot create temporary original copy: {e}")))?;
    temporary
        .write_all(document.content.as_bytes())
        .map_err(|e| error(format!("Cannot write subtitle original copy: {e}")))?;
    temporary
        .as_file()
        .set_permissions(
            fs::metadata(&source_path)
                .map_err(|e| error(format!("Cannot read subtitle permissions: {e}")))?
                .permissions(),
        )
        .map_err(|e| error(format!("Cannot preserve subtitle permissions: {e}")))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|e| error(format!("Cannot sync subtitle original copy: {e}")))?;
    let current_source = fs::read(&source_path)
        .map_err(|e| error(format!("Cannot recheck source subtitle: {e}")))?;
    if hash(&current_source) != document.revision {
        return Err(error(
            "Source subtitle changed while creating the original copy",
        ));
    }
    let backup_path = {
        let mut collision = 0;
        loop {
            let path = directory.join(versioned_filename(
                &source_path,
                &stamp,
                "ORIGINAL",
                collision,
            ));
            match temporary.persist_noclobber(&path) {
                Ok(_) => break path,
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    temporary = e.file;
                    collision += 1;
                }
                Err(e) => {
                    return Err(error(format!(
                        "Cannot save subtitle original copy: {}",
                        e.error
                    )));
                }
            }
        }
    };
    #[cfg(not(windows))]
    fs::File::open(&directory)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| error(format!("Cannot sync autosave directory: {e}")))?;
    Ok(PreparedSubtitleResult {
        editable_path: source_path.display().to_string(),
        backup_path: backup_path.display().to_string(),
        revision: document.revision,
        total_events: document.events.len(),
    })
}

pub(super) fn lock_for_edit(path: &Path) -> Result<fs::File> {
    let directory = autosave_dir(path)?;
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| error("Subtitle filename is not UTF-8"))?;
    let lock_path = directory.join(format!(".{filename}.lock"));
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|e| error(format!("Cannot open subtitle edit lock: {e}")))?;
    lock.try_lock()
        .map_err(|e| error(format!("Subtitle is already locked for editing: {e}")))?;
    Ok(lock)
}

#[cfg(target_os = "linux")]
fn exchange(left: &Path, right: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    unsafe extern "C" {
        fn renameat2(
            olddirfd: i32,
            oldpath: *const std::ffi::c_char,
            newdirfd: i32,
            newpath: *const std::ffi::c_char,
            flags: u32,
        ) -> i32;
    }

    let left = CString::new(left.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid path"))?;
    let right = CString::new(right.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid path"))?;
    const AT_FDCWD: i32 = -100;
    const RENAME_EXCHANGE: u32 = 2;
    // SAFETY: Both paths are valid NUL-terminated C strings and remain alive for the call.
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            left.as_ptr(),
            AT_FDCWD,
            right.as_ptr(),
            RENAME_EXCHANGE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn exchange(left: &Path, right: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileW, ReplaceFileW};

    const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn move_file(source: &Path, destination: &Path) -> std::io::Result<()> {
        let source_wide = wide(source);
        let destination_wide = wide(destination);
        // SAFETY: Both paths are NUL-terminated UTF-16 strings that remain alive for the call.
        if unsafe { MoveFileW(source_wide.as_ptr(), destination_wide.as_ptr()) } != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    let parent = right.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Autosave path has no parent",
        )
    })?;
    let recovery_dir = tempfile::Builder::new()
        .prefix(".subtitle-recovery-")
        .tempdir_in(parent)
        .map_err(|e| {
            std::io::Error::new(
                e.kind(),
                format!(
                    "Cannot reserve recovery directory in {}: {e}",
                    parent.display()
                ),
            )
        })?
        .keep();
    let recovery = recovery_dir.join("displaced");
    let left_wide = wide(left);
    let right_wide = wide(right);
    let recovery_wide = wide(&recovery);
    // SAFETY: All paths are NUL-terminated UTF-16 strings that remain alive for the call.
    let replaced = unsafe {
        ReplaceFileW(
            left_wide.as_ptr(),
            right_wide.as_ptr(),
            recovery_wide.as_ptr(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if replaced == 0 {
        let replace_error = std::io::Error::last_os_error();
        if replace_error.raw_os_error() == Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) {
            match move_file(&recovery, left) {
                Ok(()) => {
                    let _ = fs::remove_dir(&recovery_dir);
                    return Err(std::io::Error::new(
                        replace_error.kind(),
                        format!(
                            "ReplaceFileW failed with {ERROR_UNABLE_TO_MOVE_REPLACEMENT_2}; the original was restored: {replace_error}"
                        ),
                    ));
                }
                Err(restore_error) => {
                    if !recovery.exists() {
                        let _ = fs::remove_dir(&recovery_dir);
                    }
                    return Err(std::io::Error::new(
                        replace_error.kind(),
                        format!(
                            "ReplaceFileW failed with {ERROR_UNABLE_TO_MOVE_REPLACEMENT_2}; restoring from recovery path {} failed: {restore_error}; original error: {replace_error}",
                            recovery.display()
                        ),
                    ));
                }
            }
        }
        if !recovery.exists() {
            let _ = fs::remove_dir(&recovery_dir);
        }
        let recovery_note = if recovery.exists() {
            format!("; displaced file preserved at {}", recovery.display())
        } else {
            String::new()
        };
        return Err(std::io::Error::new(
            replace_error.kind(),
            format!(
                "ReplaceFileW failed for {} with candidate {}{recovery_note}: {replace_error}",
                left.display(),
                right.display()
            ),
        ));
    }

    if let Err(e) = move_file(&recovery, right) {
        return Err(std::io::Error::new(
            e.kind(),
            format!(
                "Subtitle was replaced, but moving the displaced version from recovery path {} to autosave path {} failed: {e}",
                recovery.display(),
                right.display()
            ),
        ));
    }
    let _ = fs::remove_dir(&recovery_dir);
    Ok(())
}

#[cfg(not(any(target_os = "linux", windows)))]
fn exchange(_left: &Path, _right: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(
        "Atomic subtitle exchange requires Linux or Windows",
    ))
}

#[cfg(not(windows))]
fn sync_directories(path: &Path, autosave_dir: &Path) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| error("Subtitle path has no parent"))?;
    fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| error(format!("Cannot sync subtitle directory: {e}")))?;
    fs::File::open(autosave_dir)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| error(format!("Cannot sync autosave directory: {e}")))?;
    Ok(())
}

#[cfg(windows)]
fn sync_directories(_path: &Path, _autosave_dir: &Path) -> Result<()> {
    Ok(())
}

fn exchange_and_validate(
    path: &Path,
    autosave_path: &Path,
    expected_revision: &str,
    output: &str,
) -> Result<()> {
    if let Err(e) = exchange(path, autosave_path) {
        #[cfg(windows)]
        {
            let output_hash = hash(output.as_bytes());
            let original_is_active = fs::read(path)
                .map(|current| hash(&current) == expected_revision)
                .unwrap_or(false);
            let candidate_is_unswapped = fs::read(autosave_path)
                .map(|candidate| hash(&candidate) == output_hash)
                .unwrap_or(false);
            if original_is_active && candidate_is_unswapped {
                return match fs::remove_file(autosave_path) {
                    Ok(()) => Err(error(format!(
                        "Cannot exchange subtitle; original remains unchanged and candidate was removed from {}: {e}",
                        autosave_path.display()
                    ))),
                    Err(remove_error) => Err(error(format!(
                        "Cannot exchange subtitle; original remains unchanged and candidate remains at {}: {remove_error}; exchange error: {e}",
                        autosave_path.display()
                    ))),
                };
            }
        }
        return Err(error(format!(
            "Cannot exchange subtitle with autosave at {}: {e}",
            autosave_path.display()
        )));
    }

    let directory = autosave_path
        .parent()
        .ok_or_else(|| error("Autosave path has no parent"))?;
    let displaced = fs::read(autosave_path).map_err(|e| {
        error(format!(
            "Subtitle was exchanged but displaced version at {} cannot be read: {e}",
            autosave_path.display()
        ))
    })?;
    if hash(&displaced) != expected_revision {
        let output_is_active = fs::read(path)
            .map(|current| hash(&current) == hash(output.as_bytes()))
            .unwrap_or(false);
        if output_is_active {
            match exchange(path, autosave_path) {
                Ok(()) => {
                    sync_directories(path, directory).map_err(|e| {
                        error(format!(
                            "Subtitle was restored but directory sync failed; inspect {}: {e}",
                            autosave_path.display()
                        ))
                    })?;
                    return Err(error(format!(
                        "Revision conflict: subtitle changed during edit; original restored and MCP candidate retained at {}",
                        autosave_path.display()
                    )));
                }
                Err(rollback_error) => {
                    let sync_note = sync_directories(path, directory)
                        .err()
                        .map(|sync_error| format!("; directory sync also failed: {sync_error}"))
                        .unwrap_or_default();
                    return Err(error(format!(
                        "Revision conflict: rollback failed; inspect active subtitle {} and saved versions near {}: {rollback_error}{sync_note}",
                        path.display(),
                        autosave_path.display()
                    )));
                }
            }
        }
        sync_directories(path, directory).map_err(|e| {
            error(format!(
                "Subtitle versions were retained but directory sync failed; inspect {}: {e}",
                autosave_path.display()
            ))
        })?;
        return Err(error(format!(
            "Revision conflict: displaced subtitle retained at {}; inspect both versions",
            autosave_path.display()
        )));
    }
    sync_directories(path, directory).map_err(|e| {
        error(format!(
            "Subtitle was exchanged but directory sync failed; inspect {}: {e}",
            autosave_path.display()
        ))
    })?;
    Ok(())
}

pub(super) fn write_with_autosave(
    path: &Path,
    expected_revision: &str,
    output: &str,
) -> Result<PathBuf> {
    let directory = autosave_dir(path)?;
    let mut candidate = tempfile::NamedTempFile::new_in(&directory)
        .map_err(|e| error(format!("Cannot create autosave candidate: {e}")))?;
    candidate
        .as_file()
        .set_permissions(
            fs::metadata(path)
                .map_err(|e| error(format!("Cannot read subtitle permissions: {e}")))?
                .permissions(),
        )
        .map_err(|e| error(format!("Cannot preserve subtitle permissions: {e}")))?;
    candidate
        .write_all(output.as_bytes())
        .map_err(|e| error(format!("Cannot write autosave candidate: {e}")))?;
    candidate
        .as_file()
        .sync_all()
        .map_err(|e| error(format!("Cannot sync autosave candidate: {e}")))?;

    let current = fs::read(path).map_err(|e| error(format!("Cannot recheck subtitle: {e}")))?;
    if hash(&current) != expected_revision {
        return Err(error("Revision conflict: subtitle changed during edit"));
    }

    let stamp = utc_timestamp(SystemTime::now())?;
    let mut collision = 0;
    let autosave_path = loop {
        let destination = directory.join(versioned_filename(path, &stamp, "AUTOSAVE", collision));
        match candidate.persist_noclobber(&destination) {
            Ok(_) => break destination,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                candidate = e.file;
                collision += 1;
            }
            Err(e) => {
                return Err(error(format!(
                    "Cannot reserve autosave version: {}",
                    e.error
                )));
            }
        }
    };
    if let Err(e) = sync_directories(path, &directory) {
        let _ = fs::remove_file(&autosave_path);
        return Err(e);
    }
    exchange_and_validate(path, &autosave_path, expected_revision, output)?;
    Ok(autosave_path)
}

#[cfg(all(test, any(target_os = "linux", windows)))]
mod tests {
    use super::*;

    #[test]
    fn edit_lock_rejects_a_second_writer() {
        let directory = tempfile::tempdir().unwrap();
        let subtitle = directory.path().join("episode.ass");
        fs::write(&subtitle, "Original").unwrap();
        let first = lock_for_edit(&subtitle).unwrap();
        assert!(lock_for_edit(&subtitle).is_err());
        drop(first);
        assert!(lock_for_edit(&subtitle).is_ok());
    }

    #[test]
    fn exchange_keeps_external_edit_when_revision_changes_at_commit() {
        let directory = tempfile::tempdir().unwrap();
        let subtitle = directory.path().join("episode.ass");
        let autosave = directory.path().join("episode.AUTOSAVE.ass");
        fs::write(&subtitle, "Original").unwrap();
        fs::write(&autosave, "MCP edit").unwrap();
        let expected_revision = hash(b"Original");
        fs::write(&subtitle, "External edit").unwrap();

        let result = exchange_and_validate(&subtitle, &autosave, &expected_revision, "MCP edit");
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&subtitle).unwrap(), "External edit");
        assert_eq!(fs::read_to_string(&autosave).unwrap(), "MCP edit");
    }
}
