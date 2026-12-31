use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION is set by Cargo");
    let mut parts: Vec<u16> = version
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    let (major, minor, patch, build) = (parts[0], parts[1], parts[2], parts[3]);

    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set"));
    let icon_path = manifest_dir.join("assets").join("icon.ico");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set"));
    let rc_path = out_dir.join("windows.rc");

    let icon_path = icon_path
        .to_str()
        .expect("manifest path must be valid UTF-8")
        .replace('\\', "/");
    let rc = format!(
        r#"IDI_ICON1 ICON "{icon_path}"
VS_VERSION_INFO VERSIONINFO
 FILEVERSION {major},{minor},{patch},{build}
 PRODUCTVERSION {major},{minor},{patch},{build}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Oliver Sader"
      VALUE "FileDescription", "Otaku Dashboard"
      VALUE "FileVersion", "{version}"
      VALUE "LegalCopyright", "Copyright (C) 2026 Oliver Sader"
      VALUE "InternalName", "otaku-dashboard"
      VALUE "OriginalFilename", "otaku-dashboard.exe"
      VALUE "ProductName", "Otaku Dashboard"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    fs::write(&rc_path, rc).expect("write generated Windows resource script");
    println!("cargo:rerun-if-changed={}", rc_path.display());

    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .expect("embed Windows icon and version resource");
}
