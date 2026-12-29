use serde::Serialize;
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

const TEMPLATES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/templates.rs"));

#[derive(Debug, Serialize)]
pub(crate) struct ProjectResult {
    project_path: PathBuf,
    target_language: &'static str,
    dry_run: bool,
    created: Vec<&'static str>,
    would_create: Vec<&'static str>,
    unchanged: Vec<&'static str>,
    preserved: Vec<&'static str>,
}

fn profile(language: &str) -> Result<&'static str, String> {
    let tags: Vec<_> = TEMPLATES
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("languages/")?.strip_suffix(".md"))
        .collect();
    tags.iter()
        .copied()
        .find(|tag| tag.eq_ignore_ascii_case(language))
        .ok_or_else(|| {
            format!(
                "Unsupported target language. Available profiles: {}",
                tags.join(", ")
            )
        })
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject junctions and other reparse points as well as symbolic links.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) => Err(format!(
            "Cannot install through a link at {}",
            path.display()
        )),
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Cannot inspect {}: {e}", path.display())),
    }
}

fn check_parents(path: &Path) -> Result<(), String> {
    let parents: Vec<_> = path.ancestors().skip(1).collect();
    for dir in parents.into_iter().rev() {
        if metadata(dir)?.is_some_and(|m| !m.is_dir()) {
            return Err(format!("Expected a directory at {}", dir.display()));
        }
    }
    Ok(())
}

fn install(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.persist_noclobber(path)?;
    Ok(())
}

pub(crate) fn initialize(
    root: &Path,
    language: &str,
    dry_run: bool,
) -> Result<ProjectResult, String> {
    let target_language = profile(language)?;
    if !root.is_absolute()
        || root.file_name().is_none()
        || root.components().any(|part| {
            part == Component::ParentDir
                || part
                    .as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(".agents")
                || part
                    .as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(".autosave")
        })
    {
        return Err(
            "Use an absolute project directory outside .agents and .autosave without '..'.".into(),
        );
    }
    let agents = root.join(".agents");
    let selected = format!("languages/{target_language}.md");
    let mut result = ProjectResult {
        project_path: root.to_owned(),
        target_language,
        dry_run,
        created: Vec::new(),
        would_create: Vec::new(),
        unchanged: Vec::new(),
        preserved: Vec::new(),
    };

    // Check the entire layout before creating even the first directory.
    let mut pending = Vec::new();
    for &(name, bytes) in TEMPLATES {
        if !name.starts_with("skills/") && name != selected {
            continue;
        }
        let destination = agents.join(name);
        check_parents(&destination)?;
        match metadata(&destination)? {
            None if dry_run => result.would_create.push(name),
            None => pending.push((name, destination, bytes)),
            Some(meta) if !meta.is_file() => {
                return Err(format!("Expected a file at {}", destination.display()));
            }
            Some(meta) => {
                if meta.len() == bytes.len() as u64
                    && fs::read(&destination)
                        .map_err(|e| format!("Cannot read {}: {e}", destination.display()))?
                        == bytes
                {
                    result.unchanged.push(name);
                } else {
                    result.preserved.push(name);
                }
            }
        }
    }

    for (name, destination, bytes) in pending {
        check_parents(&destination)?;
        install(&destination, bytes).map_err(|e| {
            format!(
                "Cannot install {}: {e}. Created {} files. Retry to install the missing files.",
                destination.display(),
                result.created.len()
            )
        })?;
        result.created.push(name);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_and_install_match_all_six_skills_and_one_profile() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Série nova").join("Season 1");
        let preview = initialize(&root, "pt-br", true).unwrap();
        assert!(!root.exists());
        assert!(preview.created.is_empty());

        let result = initialize(&root, "pt-BR", false).unwrap();
        assert_eq!(result.created, preview.would_create);
        let agents = root.join(".agents");
        let skills = agents.join("skills");
        assert_eq!(fs::read_dir(&skills).unwrap().count(), 6);
        for name in [
            "technical",
            "translation",
            "review",
            "typesetting",
            "qc",
            "notes",
        ] {
            let skill = skills.join(format!("subtitle-{name}"));
            assert!(skill.join("SKILL.md").is_file());
            assert!(skill.join("agents/openai.yaml").is_file());
            assert!(
                skill
                    .join("references")
                    .read_dir()
                    .unwrap()
                    .next()
                    .is_some()
            );
        }
        assert_eq!(fs::read_dir(agents.join("languages")).unwrap().count(), 1);
        for name in &result.created {
            assert_eq!(
                fs::read(agents.join(name)).unwrap(),
                fs::read(Path::new("templates").join(name)).unwrap()
            );
        }
        let repeat = initialize(&root, "pt-BR", false).unwrap();
        assert!(repeat.created.is_empty());
        assert_eq!(result.created, repeat.unchanged);
    }

    #[test]
    fn preserves_customizations_and_repairs_only_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        initialize(root, "pt-BR", false).unwrap();
        let agents = root.join(".agents");
        let custom = ["languages/pt-BR.md", "skills/subtitle-review/SKILL.md"];
        let missing = "skills/subtitle-notes/references/timing.md";
        for name in custom {
            fs::write(agents.join(name), "Local rules").unwrap();
        }
        fs::write(root.join("AGENTS.md"), "Project").unwrap();
        fs::remove_file(agents.join(missing)).unwrap();
        let preview = initialize(root, "pt-BR", true).unwrap();
        assert_eq!(preview.preserved, custom);
        assert_eq!(preview.would_create, [missing]);
        assert!(!agents.join(missing).exists());
        let result = initialize(root, "pt-BR", false).unwrap();
        assert_eq!(result.created, [missing]);
        assert_eq!(result.preserved, custom);
        assert!(agents.join(missing).is_file());
        for name in custom {
            assert_eq!(
                fs::read_to_string(agents.join(name)).unwrap(),
                "Local rules"
            );
        }
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            "Project"
        );
    }

    #[test]
    fn rejects_invalid_inputs_before_writing() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        for language in ["", "pt", "pt-PT", "../pt-BR"] {
            assert!(
                initialize(&root, language, false)
                    .unwrap_err()
                    .contains("pt-BR")
            );
        }
        for path in [
            PathBuf::from("relative"),
            root.join(".agents"),
            root.join(".autosave/backup"),
            root.join("../other"),
        ] {
            assert!(initialize(&path, "pt-BR", false).is_err());
        }
        assert!(!root.exists());
        let agents = root.join(".agents");
        let conflict = agents.join("skills/subtitle-typesetting/SKILL.md");
        fs::create_dir_all(&conflict).unwrap();
        assert!(initialize(&root, "pt-BR", false).is_err());
        assert!(conflict.is_dir());
        assert!(!agents.join("languages").exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_linked_destinations() {
        let temp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let agents = temp.path().join(".agents");
        fs::create_dir(&agents).unwrap();
        std::os::unix::fs::symlink(outside.path(), agents.join("skills")).unwrap();
        assert!(initialize(temp.path(), "pt-BR", false).is_err());
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
        assert!(!agents.join("languages").exists());
    }
}
