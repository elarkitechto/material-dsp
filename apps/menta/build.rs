use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-env-changed=MENTA_PATCH");
    println!("cargo:rerun-if-env-changed=MENTA_DATE");
    let patch = env::var("MENTA_PATCH")
        .unwrap_or_else(|_| "0".into())
        .trim()
        .parse::<u16>()
        .unwrap_or(0);
    let date = env::var("MENTA_DATE").unwrap_or_else(|_| "Development".into());
    println!("cargo:rustc-env=MENTA_VERSION=0.1.{patch}");
    println!("cargo:rustc-env=MENTA_DATE={date}");
    // About always uses the candy silhouette. Only the macOS app icon has a card.
    println!("cargo:rerun-if-changed=assets/candy.png");
    let art = image::open("assets/candy.png").expect("Menta candy");
    let art = {
        let mut bounds = (art.width(), art.height(), 0, 0);
        for (x, y, px) in art.to_rgba8().enumerate_pixels() {
            if px[3] > 150 {
                bounds = (
                    bounds.0.min(x),
                    bounds.1.min(y),
                    bounds.2.max(x),
                    bounds.3.max(y),
                );
            }
        }
        let (x, y, r, b) = bounds;
        let side = (r - x).max(b - y) + 5;
        art.crop_imm(
            ((x + r) / 2).saturating_sub(side / 2),
            ((y + b) / 2).saturating_sub(side / 2),
            side,
            side,
        )
    };
    let render = |n: usize| {
        art.resize_exact(n as u32, n as u32, image::imageops::FilterType::Lanczos3)
            .into_rgba8()
            .into_raw()
    };
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("about.rgba"), render(512)).unwrap();
    let mark = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=assets/mac.png");
        image::open("assets/mac.png").expect("Menta Dock icon")
            .resize_exact(128, 128, image::imageops::FilterType::Lanczos3)
            .into_rgba8().into_raw()
    } else {
        render(128)
    };
    fs::write(out.join("mark.rgba"), mark).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let sizes = [16usize, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut blocks = vec![];
    for n in sizes {
        let pixels = render(n);
        let mut data = vec![];
        for v in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
            data.extend((v as u32).to_le_bytes());
        }
        for line in pixels.chunks(n * 4).rev() {
            for p in line.chunks(4) {
                data.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        data.resize(data.len() + n * n.div_ceil(32) * 4, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + blocks.len()) as u32).to_le_bytes());
        blocks.extend(data);
    }
    ico.extend(blocks);
    fs::write(out.join("menta.ico"), ico).unwrap();
    let resource = format!(
        r#"1 ICON "menta.ico"
1 VERSIONINFO
FILEVERSION 0,1,{patch},0
PRODUCTVERSION 0,1,{patch},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Menta\0"
   VALUE "ProductName", "Menta\0"
   VALUE "FileVersion", "0.1.{patch}\0"
   VALUE "ProductVersion", "0.1.{patch}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
    );
    fs::write(out.join("menta.rc"), resource).unwrap();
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
            .args(["/nologo", "/fo", "menta.res", "menta.rc"])
            .status()
            .unwrap()
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("menta.res").display()
    );
}
