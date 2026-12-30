use std::{env, fs, io, path::Path};

fn collect(dir: &Path, files: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(&path, files)?;
        } else if kind.is_file()
            && (matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("md" | "yaml")
            ) || path.to_string_lossy().ends_with(".md.in"))
        {
            let relative = path.strip_prefix("templates").unwrap();
            files.push(
                relative
                    .to_str()
                    .expect("UTF-8 template path")
                    .replace('\\', "/"),
            );
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=templates");
    let mut files = Vec::new();
    collect(Path::new("templates/skills"), &mut files)?;
    collect(Path::new("templates/languages"), &mut files)?;
    collect(Path::new("templates/references"), &mut files)?;
    collect(Path::new("templates/knowledge"), &mut files)?;
    files.sort();
    let mut table = String::from("&[\n");
    for name in files {
        let source = format!("/templates/{name}");
        table.push_str(&format!(
            "    ({name:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {source:?})) as &[u8]),\n"
        ));
    }
    table.push_str("]\n");
    let output = env::var_os("OUT_DIR").unwrap();
    fs::write(Path::new(&output).join("templates.rs"), table)
}
