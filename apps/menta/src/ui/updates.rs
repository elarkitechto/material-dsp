use std::{process::Command, sync::mpsc};

pub const RELEASES: &str = "https://github.com/elarkitechto/material-dsp/releases";

fn version(tag: &str) -> Option<[u32; 3]> {
    let tag = tag.strip_prefix("menta-").unwrap_or(tag);
    let mut parts = tag.trim_start_matches('v').split('.');
    let v = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(v)
}

fn latest(list: &[serde_json::Value]) -> Option<[u32; 3]> {
    list.iter()
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?.to_ascii_lowercase();
            let name = r["name"].as_str().unwrap_or_default().to_ascii_lowercase();
            if r["prerelease"] == true
                || r["draft"] == true
                || !(tag.starts_with("menta-") || name.starts_with("menta "))
            {
                return None;
            }
            version(&tag)
        })
        .max()
}

fn fetch() -> Option<String> {
    #[cfg(windows)]
    let mut curl = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut curl = Command::new("/usr/bin/curl");
    let output = curl
        .args([
            "-q",
            "-fsS",
            "--max-time",
            "10",
            "https://api.github.com/repos/elarkitechto/material-dsp/releases?per_page=100",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let list: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).ok()?;
    let installed = version(env!("MENTA_VERSION"))?;
    Some(match latest(&list) {
        Some(v) if v > installed => format!("Menta {}.{}.{} is available.", v[0], v[1], v[2]),
        Some(_) => "No newer release is available.".into(),
        None => "No Menta releases found on GitHub.".into(),
    })
}

pub fn check() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            fetch().unwrap_or_else(|| "Could not check for updates. Try again later.".into()),
        );
    });
    rx
}

#[test]
fn filters_other_apps_and_previews() {
    let list = serde_json::json!([
        {"tag_name":"marfil-v3.0.0"}, {"tag_name":"menta-v1.0.0","prerelease":true},
        {"tag_name":"menta-v0.1.50"}, {"tag_name":"v0.1.9","name":"Menta 0.1.9"}
    ]);
    assert_eq!(latest(list.as_array().unwrap()), Some([0, 1, 50]));
    assert_eq!(latest(&[]), None);
}
