mod package;
mod release;

use std::env;
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::{Command, ExitCode};

use release::Version;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const MODULE_ID: &str = "k60e_hotspot_saver";
const MODULE_FILES: [&str; 11] = [
    "module.prop",
    "customize.sh",
    "boot-completed.sh",
    "action.sh",
    "hotspot.sh",
    "service.sh",
    "uninstall.sh",
    "webroot/index.html",
    "webroot/style.css",
    "webroot/app.js",
    "webroot/material-symbols-LICENSE.txt",
];
const MATERIAL_SYMBOLS: &str = "webroot/material-symbols.woff2";
const TARGET: &str = "aarch64-unknown-linux-musl";
const BINARY: &str = "hotspot-saver";

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("packager lives under tools/packager");
    match build(root) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Packaging failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn build(root: &Path) -> Result<()> {
    let mut payload = Vec::new();
    for name in MODULE_FILES {
        let data = fs::read(root.join("module").join(name))?;
        if data.contains(&b'\r') || !data.ends_with(b"\n") || data.starts_with(b"\xef\xbb\xbf") {
            return Err(format!("{name} must be LF-terminated without a BOM").into());
        }
        payload.push((name, data));
    }

    let props = release::properties(std::str::from_utf8(&payload[0].1)?)?;
    if props.get("id") != Some(&MODULE_ID) {
        return Err("Invalid module ID".into());
    }
    let version = Version::parse(&props)?;
    let head = git(root, &["rev-parse", "HEAD"])?;
    let archive = archive_name(version, head.trim())?;
    let output = if let Some(path) = env::var_os("GITHUB_OUTPUT").filter(|path| !path.is_empty()) {
        let push_ref = if env::var("GITHUB_EVENT_NAME").as_deref() == Ok("push") {
            Some(env::var("GITHUB_REF")?)
        } else {
            None
        };
        let outputs = workflow_outputs(
            root,
            version,
            &archive,
            push_ref.as_deref(),
            &env::var("PUSH_BEFORE").unwrap_or_default(),
        )?;
        Some((path, outputs))
    } else {
        None
    };

    payload.push((
        MATERIAL_SYMBOLS,
        fs::read(root.join("module").join(MATERIAL_SYMBOLS))?,
    ));
    payload.push((BINARY, build_binary(root)?));
    let dist = root.join("dist");
    let digest = package::write(&dist, &archive, &payload)?;
    if let Some((path, outputs)) = output {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?
            .write_all(outputs.as_bytes())?;
    }
    println!("{digest}  {}", dist.join(archive).display());
    Ok(())
}

fn archive_name(version: Version<'_>, head: &str) -> Result<String> {
    let short = head.get(..7).ok_or("Expected a Git commit hash")?;
    Ok(format!("{MODULE_ID}-{}-{short}.zip", &version.tag[1..]))
}

fn workflow_outputs(
    root: &Path,
    version: Version<'_>,
    archive: &str,
    push_ref: Option<&str>,
    before: &str,
) -> Result<String> {
    let mut tag = None;
    if let Some(git_ref) = push_ref {
        let history = if git_ref == "refs/heads/main"
            && !before.is_empty()
            && before != "0000000000000000000000000000000000000000"
        {
            git(root, &["show", &format!("{before}:module/module.prop")])?
        } else {
            String::new()
        };
        let previous = if history.is_empty() {
            None
        } else {
            Some(Version::parse(&release::properties(&history)?)?)
        };
        tag = release::tag(version, git_ref, previous)?;
    }
    Ok(format!(
        "archive={archive}\ntag={}\nversion_code={}\n",
        tag.unwrap_or(""),
        version.code,
    ))
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {} failed: {}", args[0], stderr.trim()).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn build_binary(root: &Path) -> Result<Vec<u8>> {
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            TARGET,
            "--target-dir",
            "target",
            "--bin",
            BINARY,
        ])
        .status()?;
    if !status.success() {
        return Err(format!("ARM64 Cargo build failed with {status}").into());
    }
    let data = fs::read(
        root.join("target")
            .join(TARGET)
            .join("release")
            .join(BINARY),
    )?;
    package::check_elf(&data)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_zip_and_emits_workflow_outputs() {
        let props = release::properties("version=v1.1.0\nversionCode=10100\n").unwrap();
        let version = Version::parse(&props).unwrap();
        let archive = archive_name(version, "f50f7627a44df05c74ce1e3910ce5078e0398a77").unwrap();
        assert_eq!(archive, "k60e_hotspot_saver-1.1.0-f50f762.zip");

        let root = Path::new(".");
        let push = workflow_outputs(root, version, &archive, Some("refs/tags/v1.1.0"), "").unwrap();
        assert_eq!(
            push,
            format!("archive={archive}\ntag=v1.1.0\nversion_code=10100\n")
        );
        let other_event = workflow_outputs(root, version, &archive, None, "unused").unwrap();
        assert_eq!(
            other_event,
            format!("archive={archive}\ntag=\nversion_code=10100\n")
        );
    }

    #[test]
    fn compares_main_pushes_with_the_supplied_commit() {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        git(root, &["init", "--quiet"]).unwrap();
        fs::create_dir(root.join("module")).unwrap();
        fs::write(
            root.join("module/module.prop"),
            "id=k60e_hotspot_saver\nversion=v1.0.0\nversionCode=10000\n",
        )
        .unwrap();
        git(root, &["add", "module/module.prop"]).unwrap();
        git(
            root,
            &[
                "-c",
                "user.name=Packager test",
                "-c",
                "user.email=fixture@example.invalid",
                "commit",
                "--quiet",
                "--no-gpg-sign",
                "-m",
                "Fixture version",
            ],
        )
        .unwrap();

        let props = release::properties("version=v1.1.0\nversionCode=10100\n").unwrap();
        let current = Version::parse(&props).unwrap();
        let before = git(root, &["rev-parse", "HEAD"]).unwrap();
        let archive = archive_name(current, before.trim()).unwrap();
        let outputs = workflow_outputs(
            root,
            current,
            &archive,
            Some("refs/heads/main"),
            before.trim(),
        )
        .unwrap();
        assert_eq!(
            outputs,
            format!("archive={archive}\ntag=v1.1.0\nversion_code=10100\n")
        );
    }
}
