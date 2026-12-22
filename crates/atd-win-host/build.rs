use std::{env, fs, path::PathBuf, process::Command};

#[path = "../../apps/windows/brand/icon.rs"]
mod brand;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("piu.ico"), brand::icon("../../apps/windows/brand")).unwrap();
    fs::write(out.join("piu.rc"), "101 ICON \"piu.ico\"\n").unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let mut compiler = if msvc && cfg!(windows) {
        let mut cmd = Command::new("rc.exe");
        cmd.args(["/nologo", "/fopiu.res", "piu.rc"]);
        cmd
    } else {
        let mut cmd = Command::new("x86_64-w64-mingw32-windres");
        cmd.args(["-O", if msvc { "res" } else { "coff" }, "piu.rc", "piu.res"]);
        cmd
    };
    assert!(
        compiler
            .current_dir(&out)
            .status()
            .expect("Windows resource compiler")
            .success()
    );
    println!("cargo:rustc-link-arg={}", out.join("piu.res").display());
}
