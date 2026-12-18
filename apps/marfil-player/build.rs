use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=release.txt");
    let version = env!("CARGO_PKG_VERSION");
    let mut release = include_str!("release.txt").split_whitespace();
    assert_eq!(release.next(), Some(version), "run python version.py");
    println!("cargo:rustc-env=MARFIL_BUILD_DATE={}", release.next().unwrap());
    println!("cargo:rerun-if-changed=src/assets/marfil-keys.png");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let keys = image::open("src/assets/marfil-keys.png").expect("Marfil keys");
    let logo = keys.resize_exact(512, 512, image::imageops::FilterType::Lanczos3);
    fs::write(out.join("about.rgba"), logo.into_rgba8().as_raw()).unwrap();

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=src/assets/marfil.ico");
    fs::copy("src/assets/marfil.ico", out.join("marfil.ico")).unwrap();
    let parts = version.replace('.', ",");
    fs::write(out.join("marfil.rc"), format!(r#"1 ICON "marfil.ico"
1 VERSIONINFO
FILEVERSION {parts},0
PRODUCTVERSION {parts},0
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Marfil Player\0"
   VALUE "ProductName", "Marfil Player\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#)).unwrap();
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = fs::read_dir(sdk)
        .unwrap()
        .flatten()
        .map(|v| v.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap();
    assert!(
        Command::new(rc)
            .current_dir(&out)
            .args(["/nologo", "/fo", "marfil.res", "marfil.rc"])
            .status()
            .unwrap()
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("marfil.res").display()
    );
}
