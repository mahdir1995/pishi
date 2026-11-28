//! Self-update from GitHub Releases, without extra crates: the system `curl` downloads
//! (built into macOS and Windows 10+), `serde_json` reads the release list.
//!
//! - macOS: the release's `*.app.tar.gz` replaces the installed `.app` bundle. A file the
//!   app downloads itself gets no quarantine flag, so no `xattr -cr` is needed afterwards.
//! - Windows: the `*-setup.exe` runs silently over the current install, then the app restarts.
//!
//! The repository has to be public (the app downloads without credentials).

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub page: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// "v1.2.3" / "1.2.3" -> (1, 2, 3)
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut it = v.split(['.', '-', '+']).map(|p| p.parse::<u64>());
    Some((it.next()?.ok()?, it.next()?.ok()?, it.next().and_then(|r| r.ok()).unwrap_or(0)))
}

/// Which release asset this OS installs from.
pub fn asset_matches(name: &str) -> bool {
    if cfg!(target_os = "macos") {
        name.ends_with(".app.tar.gz")
    } else if cfg!(windows) {
        name.ends_with("-setup.exe")
    } else {
        false
    }
}

/// Pick the newest release asset for this OS that is newer than `current`.
pub fn pick(json: &str, current: &str, matches: impl Fn(&str) -> bool) -> Result<Option<Found>, String> {
    let rel: Release = serde_json::from_str(json).map_err(|e| format!("bad release data: {e}"))?;
    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    let (Some(new), Some(cur)) = (parse_version(&rel.tag_name), parse_version(current)) else {
        return Ok(None);
    };
    if new <= cur {
        return Ok(None);
    }
    Ok(rel.assets.iter().find(|a| matches(&a.name)).map(|a| Found {
        version: rel.tag_name.trim_start_matches(['v', 'V']).to_string(),
        url: a.browser_download_url.clone(),
        size: a.size,
        page: rel.html_url.clone(),
    }))
}

fn curl() -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Ask GitHub for the latest release of `repo` ("owner/name").
pub fn check(repo: &str, current: &str) -> Result<Option<Found>, String> {
    let out = curl()
        .args(["-sSfL", "--max-time", "20", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: desktop-app-updater"])
        .arg(format!("https://api.github.com/repos/{repo}/releases/latest"))
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("GitHub: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    pick(&String::from_utf8_lossy(&out.stdout), current, asset_matches)
}

#[allow(dead_code)]
fn download(url: &str, to: &Path, size: u64) -> Result<(), String> {
    let st = curl()
        .args(["-sSfL", "--max-time", "600", "-H", "User-Agent: desktop-app-updater", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    if !st.success() {
        return Err("download failed".into());
    }
    let got = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
    if got == 0 || (size > 0 && got != size) {
        return Err(format!("download incomplete ({got} of {size} bytes)"));
    }
    Ok(())
}

/// Single-quote a path for /bin/sh.
#[allow(dead_code)]
fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', r"'\''"))
}

/// Download and install. On success a helper process finishes the job and restarts the
/// app, and the caller must quit right away.
pub fn install(found: &Found, app: &str) -> Result<(), String> {
    let dir: PathBuf = std::env::temp_dir().join(format!("{app}-update-{}", found.version));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    install_os(found, &dir)
}

#[cfg(target_os = "macos")]
fn install_os(found: &Found, dir: &Path) -> Result<(), String> {
    // .../Name.app/Contents/MacOS/binary -> .../Name.app
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bundle = exe.ancestors().nth(3).ok_or("not inside an .app bundle")?.to_path_buf();
    if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return Err("not inside an .app bundle".into());
    }
    let archive = dir.join("update.tar.gz");
    download(&found.url, &archive, found.size)?;
    let unpacked = dir.join("x");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let ok = Command::new("/usr/bin/tar").arg("-xzf").arg(&archive).arg("-C").arg(&unpacked).status().map_err(|e| e.to_string())?;
    if !ok.success() {
        return Err("could not unpack the update".into());
    }
    let new_app = std::fs::read_dir(&unpacked)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .ok_or("no app in the update")?;
    // swap the bundles (the running copy keeps working from the moved one); the old one is
    // parked next to it (same volume, so the rename can't fail half-way)
    let parent = bundle.parent().ok_or("no parent folder")?;
    let old = parent.join(format!(".{}-old.app", bundle.file_stem().and_then(|s| s.to_str()).unwrap_or("app")));
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&bundle, &old).map_err(|e| format!("can't replace {} ({e})", bundle.display()))?;
    if let Err(e) = Command::new("/bin/mv").arg(&new_app).arg(&bundle).status().map_err(|e| e.to_string()).and_then(|s| if s.success() { Ok(()) } else { Err("mv failed".into()) }) {
        let _ = std::fs::rename(&old, &bundle); // put the old one back
        return Err(e);
    }
    let script = format!("sleep 1; /usr/bin/open {}; sleep 5; /bin/rm -rf {} {}", sh_quote(&bundle), sh_quote(&old), sh_quote(dir));
    Command::new("/bin/sh").arg("-c").arg(script).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(windows)]
fn install_os(found: &Found, dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let setup = dir.join("setup.exe");
    download(&found.url, &setup, found.size)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // wait for this process to quit, install silently over it, start the new version
    let script = format!("ping -n 3 127.0.0.1 >nul & \"{}\" /S & start \"\" \"{}\"", setup.display(), exe.display());
    Command::new("cmd").raw_arg(format!("/C \"{script}\"")).creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn install_os(_found: &Found, _dir: &Path) -> Result<(), String> {
    Err("updates are only supported on macOS and Windows".into())
}

/// Open a web page in the default browser.
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("/usr/bin/open").arg(url).spawn();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("cmd").args(["/C", "start", "", url]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = url;
}

#[cfg(test)]
mod tests {
    use super::*;

    const REL: &str = r#"{"tag_name":"v0.5.0","html_url":"https://github.com/o/r/releases/tag/v0.5.0","draft":false,"prerelease":false,
      "assets":[{"name":"App_0.5.0_universal.dmg","browser_download_url":"https://x/dmg","size":10},
                {"name":"App_universal.app.tar.gz","browser_download_url":"https://x/tgz","size":20},
                {"name":"App_0.5.0_x64-setup.exe","browser_download_url":"https://x/exe","size":30}]}"#;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.4.0"), Some((0, 4, 0)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1.2.3-beta"), Some((1, 2, 3)));
        assert!(parse_version("v1.10.0") > parse_version("v1.9.9"));
        assert_eq!(parse_version("nope"), None);
    }

    #[test]
    fn picks_the_right_asset_only_when_newer() {
        let mac = pick(REL, "0.4.0", |n| n.ends_with(".app.tar.gz")).unwrap().unwrap();
        assert_eq!((mac.version.as_str(), mac.url.as_str(), mac.size), ("0.5.0", "https://x/tgz", 20));
        let win = pick(REL, "0.4.0", |n| n.ends_with("-setup.exe")).unwrap().unwrap();
        assert_eq!(win.url, "https://x/exe");
        assert_eq!(pick(REL, "0.5.0", |_| true).unwrap(), None);
        assert_eq!(pick(REL, "0.6.1", |_| true).unwrap(), None);
        assert!(pick("{oops", "0.1.0", |_| true).is_err());
        let pre = REL.replace("\"prerelease\":false", "\"prerelease\":true");
        assert_eq!(pick(&pre, "0.1.0", |_| true).unwrap(), None);
    }
}
