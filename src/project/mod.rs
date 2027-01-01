use serde::Serialize;
use std::borrow::Cow;
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

const TEMPLATES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/templates.rs"));

const PROJECT_INSTRUCTIONS: &str = include_str!("../../templates/AGENTS.md.in");

#[derive(Debug, PartialEq, Eq)]
enum FileState {
    Missing,
    Unchanged,
    Preserved,
}

#[derive(Debug, Serialize)]
pub(crate) struct ProjectResult {
    agents_md: &'static str,
    project_path: PathBuf,
    target_language: &'static str,
    dry_run: bool,
    created: Vec<String>,
    would_create: Vec<String>,
    unchanged: Vec<String>,
    preserved: Vec<String>,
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

fn inspect(path: &Path, bytes: &[u8]) -> Result<FileState, String> {
    check_parents(path)?;
    let Some(meta) = metadata(path)? else {
        return Ok(FileState::Missing);
    };
    if !meta.is_file() {
        return Err(format!("Expected a file at {}", path.display()));
    }
    if meta.len() == bytes.len() as u64
        && fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))? == bytes
    {
        Ok(FileState::Unchanged)
    } else {
        Ok(FileState::Preserved)
    }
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
    let instructions = PROJECT_INSTRUCTIONS.replace("{{target_language}}", target_language);
    let instructions_path = root.join("AGENTS.md");
    let instructions_state = inspect(&instructions_path, instructions.as_bytes())?;
    let mut result = ProjectResult {
        agents_md: match instructions_state {
            FileState::Missing if dry_run => "would_create",
            FileState::Missing => "created",
            FileState::Unchanged => "unchanged",
            FileState::Preserved => "preserved",
        },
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
        let relevant = name.starts_with("skills/")
            || name.starts_with("references/")
            || name == selected
            || name == "knowledge/index.md.in"
            || name == "knowledge/glossary.md.in"
            || name == "knowledge/characters.md.in"
            || name == "knowledge/decisions.md.in";
        if !relevant {
            continue;
        }
        let (destination_name, rendered) = if let Some(filename) = name.strip_prefix("knowledge/") {
            let destination_name = format!(
                "knowledge/{target_language}/{}",
                filename.trim_end_matches(".in")
            );
            let text = std::str::from_utf8(bytes)
                .map_err(|e| format!("Invalid knowledge template {name}: {e}"))?
                .replace("{{target_language}}", target_language);
            (destination_name, Cow::Owned(text.into_bytes()))
        } else {
            (name.to_owned(), Cow::Borrowed(bytes))
        };
        let destination = agents.join(&destination_name);
        match inspect(&destination, &rendered)? {
            FileState::Missing if dry_run => result.would_create.push(destination_name),
            FileState::Missing => pending.push((Some(destination_name), destination, rendered)),
            FileState::Unchanged => result.unchanged.push(destination_name),
            FileState::Preserved => result.preserved.push(destination_name),
        }
    }

    // Publish the instructions only after their skill and profile links can resolve.
    if !dry_run && instructions_state == FileState::Missing {
        pending.push((
            None,
            instructions_path,
            Cow::Owned(instructions.into_bytes()),
        ));
    }
    for (name, destination, bytes) in pending {
        check_parents(&destination)?;
        install(&destination, bytes.as_ref()).map_err(|e| {
            format!(
                "Cannot install {}: {e}. Created {} files. Retry to install the missing files.",
                destination.display(),
                result.created.len()
            )
        })?;
        if let Some(name) = name {
            result.created.push(name);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_and_install_match_skills_profile_and_shared_references() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Série nova").join("Season 1");
        let preview = initialize(&root, "pt-br", true).unwrap();
        assert!(!root.exists());
        assert!(preview.created.is_empty());
        assert_eq!(preview.agents_md, "would_create");

        let result = initialize(&root, "pt-BR", false).unwrap();
        assert_eq!(result.created, preview.would_create);
        assert_eq!(result.agents_md, "created");
        let instructions = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert!(instructions.contains("(.agents/languages/pt-BR.md)"));
        assert!(!instructions.contains("{{"));
        assert!(!root.join(".agents/AGENTS.md").exists());
        let agents = root.join(".agents");
        let skills = agents.join("skills");
        assert_eq!(fs::read_dir(&skills).unwrap().count(), 5);
        for name in ["technical", "translation", "review", "typesetting", "notes"] {
            assert!(instructions.contains(&format!("(.agents/skills/subtitle-{name}/SKILL.md)")));
            let skill = skills.join(format!("subtitle-{name}"));
            let text = fs::read_to_string(skill.join("SKILL.md")).unwrap();
            for guide in ["context", "journal", "knowledge", "mcp"] {
                assert!(text.contains(&format!("(../../references/{guide}.md)")));
            }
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
        assert!(!skills.join("subtitle-qc").exists());
        assert_eq!(fs::read_dir(agents.join("languages")).unwrap().count(), 1);
        let references = agents.join("references");
        assert_eq!(fs::read_dir(&references).unwrap().count(), 5);
        for name in [
            "references/journal.md",
            "references/journal-template.md",
            "references/knowledge.md",
            "references/mcp.md",
            "references/context.md",
        ] {
            assert!(result.created.iter().any(|path| path == name));
            assert!(agents.join(name).is_file());
            assert!(instructions.contains(&format!("(.agents/{name})")));
        }
        for name in ["index.md", "glossary.md", "characters.md", "decisions.md"] {
            let installed = agents.join("knowledge/pt-BR").join(name);
            let source =
                fs::read_to_string(Path::new("templates/knowledge").join(format!("{name}.in")))
                    .unwrap();
            let expected = source.replace("{{target_language}}", "pt-BR");
            assert_eq!(fs::read_to_string(installed).unwrap(), expected);
            let path = format!("knowledge/pt-BR/{name}");
            assert!(result.created.contains(&path));
            assert!(instructions.contains(&format!("(.agents/{path})")));
            if name == "index.md" {
                assert!(expected.contains("okf_version: \"0.3\""));
            } else {
                assert!(expected.lines().nth(1).unwrap().starts_with("type: "));
            }
            assert!(expected.contains("pt-BR") && !expected.contains("{{"));
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        assert!(!root.join(".agents/journal.md").exists());
        for name in &result.created {
            if !name.starts_with("knowledge/") {
                assert_eq!(
                    fs::read(agents.join(name)).unwrap(),
                    fs::read(Path::new("templates").join(name)).unwrap()
                );
            }
        }
        let repeat = initialize(&root, "pt-BR", false).unwrap();
        assert!(repeat.created.is_empty());
        assert_eq!(result.created, repeat.unchanged);
        assert_eq!(repeat.agents_md, "unchanged");
    }

    #[test]
    fn preserves_customizations_and_repairs_only_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        initialize(root, "pt-BR", false).unwrap();
        let agents = root.join(".agents");
        let custom = [
            "knowledge/pt-BR/glossary.md",
            "languages/pt-BR.md",
            "references/context.md",
            "references/journal.md",
            "references/mcp.md",
            "skills/subtitle-review/SKILL.md",
        ];
        let missing = "skills/subtitle-notes/references/timing.md";
        for name in custom {
            fs::write(agents.join(name), "Local rules").unwrap();
        }
        fs::write(root.join("AGENTS.md"), "Project").unwrap();
        fs::remove_file(agents.join(missing)).unwrap();
        let preview = initialize(root, "pt-BR", true).unwrap();
        assert_eq!(preview.agents_md, "preserved");
        assert_eq!(preview.preserved, custom);
        assert_eq!(preview.would_create, [missing]);
        assert!(!agents.join(missing).exists());
        let result = initialize(root, "pt-BR", false).unwrap();
        assert_eq!(result.created, [missing]);
        assert_eq!(result.agents_md, "preserved");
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
    fn upgrade_adds_shared_guides_without_touching_episode_records() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        initialize(root, "pt-BR", false).unwrap();
        let agents = root.join(".agents");
        let missing = [
            "references/context.md",
            "references/journal-template.md",
            "references/journal.md",
            "references/knowledge.md",
            "references/mcp.md",
        ];
        for name in missing {
            fs::remove_file(agents.join(name)).unwrap();
        }
        let record = root.join("Example.01.pt-BR.Journal.md");
        fs::write(&record, "N001").unwrap();
        let preview = initialize(root, "pt-BR", true).unwrap();
        assert_eq!(preview.would_create, missing);
        assert_eq!(initialize(root, "pt-BR", false).unwrap().created, missing);
        assert_eq!(fs::read_to_string(record).unwrap(), "N001");
    }

    #[test]
    fn new_install_preserves_legacy_qc_files_without_installing_or_linking_qc() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let qc = root.join(".agents/skills/subtitle-qc/SKILL.md");
        fs::create_dir_all(qc.parent().unwrap()).unwrap();
        fs::write(&qc, "legacy local QC skill").unwrap();

        let preview = initialize(root, "pt-BR", true).unwrap();
        assert!(
            !preview
                .would_create
                .iter()
                .any(|path| path.starts_with("skills/subtitle-qc/"))
        );
        assert!(!root.join("AGENTS.md").exists());

        let result = initialize(root, "pt-BR", false).unwrap();
        assert_eq!(fs::read_to_string(&qc).unwrap(), "legacy local QC skill");
        let instructions = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert!(!instructions.contains("subtitle-qc"));
        assert_eq!(
            result
                .created
                .iter()
                .filter(|path| path.ends_with("/SKILL.md"))
                .count(),
            5
        );
    }

    #[test]
    fn project_upgrade_only_adds_missing_instructions() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let installed = initialize(root, "pt-BR", false).unwrap();
        let path = root.join("AGENTS.md");
        fs::remove_file(&path).unwrap();
        let preview = initialize(root, "pt-BR", true).unwrap();
        assert_eq!(preview.agents_md, "would_create");
        assert!(preview.would_create.is_empty());
        assert!(!path.exists());

        let upgrade = initialize(root, "pt-br", false).unwrap();
        assert_eq!(upgrade.agents_md, "created");
        assert!(upgrade.created.is_empty());
        assert_eq!(upgrade.unchanged, installed.created);
        assert!(path.is_file());
    }

    #[test]
    fn knowledge_upgrade_preserves_other_languages_and_user_entries() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let knowledge = root.join(".agents/knowledge");
        let other = knowledge.join("es-ES/glossary.md");
        let local = knowledge.join("pt-BR/characters.md");
        for path in [&other, &local] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "Custom entries").unwrap();
        }
        let result = initialize(root, "PT-br", false).unwrap();
        assert_eq!(result.preserved, ["knowledge/pt-BR/characters.md"]);
        assert!(knowledge.join("pt-BR/glossary.md").is_file());
        assert!(!knowledge.join("es-ES/decisions.md").exists());
        for path in [other, local] {
            assert_eq!(fs::read_to_string(path).unwrap(), "Custom entries");
        }
    }

    #[test]
    fn knowledge_conflict_prevents_partial_installation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let lang = root.join(".agents/knowledge/pt-BR");
        fs::create_dir_all(lang.join("glossary.md")).unwrap();
        for preview in [true, false] {
            assert!(initialize(root, "pt-BR", preview).is_err());
            assert!(!lang.join("characters.md").exists());
            assert!(!root.join("AGENTS.md").exists());
            assert!(!root.join(".agents/skills").exists());
        }
    }

    #[test]
    fn project_instructions_conflict_prevents_partial_installation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("AGENTS.md")).unwrap();
        for dry_run in [true, false] {
            assert!(
                initialize(root, "pt-BR", dry_run)
                    .unwrap_err()
                    .contains("AGENTS.md")
            );
            assert!(!root.join(".agents").exists());
        }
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
        assert!(!root.join("AGENTS.md").exists());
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
        assert!(!temp.path().join("AGENTS.md").exists());
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
        assert!(!agents.join("languages").exists());
    }
}
