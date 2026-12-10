//! exe にアイコンとバージョン情報を埋め込む。
//! スタートメニュー、タスクマネージャー、エクスプローラーのプロパティで「Ledgebar」として見えるようにする。

fn main() {
    let version = env!("CARGO_PKG_VERSION");
    let mut parts: Vec<u16> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    let commas = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("ledgebar.ico");
    let rc = format!(
        r#"1 ICON "{icon}"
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
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ledgebar.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_required().unwrap();
    println!("cargo:rerun-if-changed=assets/ledgebar.ico");
}
