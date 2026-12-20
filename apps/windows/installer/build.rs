use std::{env, fs, path::PathBuf, process::Command};

// ICO accepts PNG frames directly. Package the original app artwork without resampling.
fn icon() -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0, 5, 0];
    let mut images = Vec::new();
    for (size, file) in [
        (16, "16x16"),
        (32, "32x32"),
        (64, "32x32@2x"),
        (128, "128x128"),
        (256, "256x256"),
    ] {
        let path = format!("../assets/icon_{file}.png");
        println!("cargo:rerun-if-changed={path}");
        let image = fs::read(path).expect("Atd icon");
        bytes.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend((image.len() as u32).to_le_bytes());
        bytes.extend(((86 + images.len()) as u32).to_le_bytes());
        images.extend(image);
    }
    bytes.extend(images);
    bytes
}
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=setup.manifest");
    fs::copy("setup.manifest", out.join("setup.manifest")).unwrap();
    fs::write(out.join("atd.ico"), icon()).unwrap();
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
   VALUE "FileDescription", "Atd Setup"
   VALUE "ProductName", "Atd"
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
