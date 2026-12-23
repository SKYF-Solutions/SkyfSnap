//! Embeds `assets/skyfSnap.ico` (Resource ID 1) and Windows VersionInfo directly into `skyfSnap.exe`
//! using the Windows SDK Resource Compiler (`rc.exe`) with zero external build-dependency bloat.

fn main() {
    #[cfg(target_os = "windows")]
    embed_windows_icon();
}

#[cfg(target_os = "windows")]
fn embed_windows_icon() {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let ico_path = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("skyfSnap.ico");

    println!("cargo:rerun-if-changed={}", ico_path.display());
    if !ico_path.exists() {
        println!(
            "cargo:warning=skyfSnap.ico not found at {}",
            ico_path.display()
        );
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Windows SDK rc.exe not found; skipping EXE icon embedding");
        return;
    };

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = out_dir.join("skyfsnap.rc");
    let res_file = out_dir.join("skyfsnap.res");

    let ico_escaped = ico_path
        .canonicalize()
        .unwrap_or(ico_path)
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "\\\\");

    let rc_script = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "@skyf.vn"
            VALUE "FileDescription", "SkyfSnap (ss) - Ultra-Fast Screenshot & Screen Recorder"
            VALUE "FileVersion", "0.1.0"
            VALUE "InternalName", "SkyfSnap"
            VALUE "LegalCopyright", "Copyright (C) 2027 @skyf.vn. All rights reserved."
            VALUE "OriginalFilename", "skyfSnap.exe"
            VALUE "ProductName", "SkyfSnap"
            VALUE "ProductVersion", "0.1.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    std::fs::write(&rc_file, rc_script).expect("write skyfsnap.rc");

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_file)
        .arg(&rc_file)
        .status()
        .expect("run rc.exe");

    if !status.success() {
        panic!("rc.exe failed to compile {}", rc_file.display());
    }

    if Path::new(&res_file).exists() {
        println!(
            "cargo:rustc-link-arg-bin=skyfSnap={}",
            res_file.to_string_lossy()
        );
    }
}

#[cfg(target_os = "windows")]
fn find_rc_exe() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    use std::process::Command;

    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }

    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(&kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();

    for ver in versions {
        let candidate = ver.join("x64").join("rc.exe");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}
