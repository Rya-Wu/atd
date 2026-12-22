use std::{env, fs, path::PathBuf, process::Command};

#[path = "../brand/icon.rs"]
mod brand;
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=setup.manifest");
    fs::copy("setup.manifest", out.join("setup.manifest")).unwrap();
    fs::write(out.join("atd.ico"), brand::icon("../brand")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    fs::write(
        out.join("setup.rc"),
        format!(
            r#"
1 24 "setup.manifest"
101 ICON "atd.ico"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Piu Setup"
   VALUE "ProductName", "Piu"
   VALUE "ProductVersion", "{version}"
   VALUE "FileVersion", "{version}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409,1200
 END
END
"#
        ),
    )
    .unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let mut cmd = if msvc && cfg!(windows) {
        let mut c = Command::new("rc.exe");
        c.args(["/nologo", "/fosetup.res", "setup.rc"]);
        c
    } else {
        let mut c = Command::new("x86_64-w64-mingw32-windres");
        c.args([
            "-O",
            if msvc { "res" } else { "coff" },
            "setup.rc",
            "setup.res",
        ]);
        c
    };
    assert!(
        cmd.current_dir(&out)
            .status()
            .expect("Windows resource compiler")
            .success()
    );
    if msvc {
        println!("cargo:rustc-link-arg=/MANIFEST:NO");
    }
    println!("cargo:rustc-link-arg={}", out.join("setup.res").display());
}
