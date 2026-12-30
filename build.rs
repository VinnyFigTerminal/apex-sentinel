use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/apex-sentinel.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let numeric = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    fs::copy("assets/apex-sentinel.ico", out.join("app.ico")).unwrap();
    fs::write(
        out.join("app.rc"),
        format!(
            r#"
1 ICON "app.ico"
1 VERSIONINFO
 FILEVERSION {numeric}
 PRODUCTVERSION {numeric}
 FILEFLAGSMASK 0x3f
 FILEFLAGS 0
 FILEOS 0x40004
 FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "CompanyName", "Apex IT\0"
   VALUE "ProductName", "Apex Sentinel\0"
   VALUE "FileDescription", "Apex Sentinel - Network inventory\0"
   VALUE "InternalName", "apex-sentinel\0"
   VALUE "OriginalFilename", "apex-sentinel.exe\0"
   VALUE "LegalCopyright", "Apex IT contributors (MIT)\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let (mut cmd, resource) = if msvc {
        let mut cmd = Command::new("rc.exe");
        cmd.args(["/nologo", "/foapp.res", "app.rc"]);
        (cmd, "app.res")
    } else {
        let mut cmd = Command::new("windres");
        cmd.args(["-O", "coff", "app.rc", "app.o"]);
        (cmd, "app.o")
    };
    let result = cmd
        .current_dir(&out)
        .status()
        .expect("Windows resources require rc.exe (Windows SDK) or windres (MinGW-w64) in PATH");
    assert!(result.success(), "Windows resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=apex-sentinel={}",
        out.join(resource).display()
    );
}
