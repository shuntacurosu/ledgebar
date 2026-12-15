fn main() {
    embed_resources();
    embed_examples();
    embed_emoji();
}

fn embed_emoji() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join("emoji-shortcodes.txt");
    let mut rows: Vec<(String, String)> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (name, codes) = l.split_once('\t').unwrap();
            let text = codes.split(' ').map(|c| format!("\\u{{{c}}}")).collect::<String>();
            (name.to_string(), text)
        })
        .collect();
    rows.sort();
    let entries: String = rows.iter().map(|(n, t)| format!("    ({n:?}, \"{t}\"),\n")).collect();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("emoji.rs");
    std::fs::write(out, format!("const BY_NAME: &[(&str, &str)] = &[\n{entries}];\n")).unwrap();
    println!("cargo:rerun-if-changed=data/emoji-shortcodes.txt");
}

/// examples/plugins/ is copied into a new plugin folder; examples/more-plugins/ is only offered in Browse Plugins.
fn embed_examples() {
    let consts: String = [("EXAMPLES", "plugins"), ("MORE_EXAMPLES", "more-plugins")]
        .iter()
        .map(|(name, folder)| {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(folder);
            let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
            files.sort();
            let entries: String = files
                .iter()
                .map(|p| format!("    ({:?}, include_str!({:?})),\n", p.file_name().unwrap().to_str().unwrap(), p.display().to_string()))
                .collect();
            println!("cargo:rerun-if-changed=examples/{folder}");
            format!("pub const {name}: &[(&str, &str)] = &[\n{entries}];\n")
        })
        .collect();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("examples.rs");
    std::fs::write(out, consts).unwrap();
}

fn embed_resources() {
    let version = env!("CARGO_PKG_VERSION");
    let mut parts: Vec<u16> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    let commas = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("ledgebar.ico");
    // Common Controls 6 gives the settings window themed controls (and DarkMode_* themes)
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("ledgebar.manifest");
    let rc = format!(
        r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "shuntacurosu"
      VALUE "FileDescription", "Ledgebar"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "ledgebar"
      VALUE "LegalCopyright", "Copyright (c) 2026 shuntacurosu. MIT License."
      VALUE "OriginalFilename", "ledgebar.exe"
      VALUE "ProductName", "Ledgebar"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "\\\\"),
        manifest = manifest.display().to_string().replace('\\', "\\\\"),
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ledgebar.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_required().unwrap();
    println!("cargo:rerun-if-changed=assets/ledgebar.ico");
    println!("cargo:rerun-if-changed=assets/ledgebar.manifest");
}
