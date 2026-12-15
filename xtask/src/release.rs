//! `cargo xtask release [--dry-run] [--skip-ui] [--version <v>]` — build the UI,
//! `sl-server` (with the UI embedded) and `sl-cli`, then package them for the
//! current OS into `target/release-artifacts/` with a `SHA256SUMS` file
//! (backend plan §8, tech-stack §9). The GitHub release workflow produces the
//! same archive names.
//!
//! Linux: `storeline-<ver>-x86_64-unknown-linux-gnu.tar.gz`
//! Windows: `storeline-<ver>-x86_64-pc-windows-msvc.zip`

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const OUT_DIR: &str = "target/release-artifacts";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    dry_run: bool,
    skip_ui: bool,
    version: String,
}

fn parse_args(args: &[String], default_version: &str) -> Result<Options> {
    let mut opts = Options {
        dry_run: false,
        skip_ui: false,
        version: default_version.to_string(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dry-run" => opts.dry_run = true,
            "--skip-ui" => opts.skip_ui = true,
            "--version" => {
                opts.version = it
                    .next()
                    .context("--version needs a value")?
                    .trim_start_matches('v')
                    .to_string();
            }
            _ => bail!("usage: cargo xtask release [--dry-run] [--skip-ui] [--version <v>]"),
        }
    }
    if opts.version.is_empty() {
        bail!("empty version");
    }
    Ok(opts)
}

/// The Rust target triple and archive extension for the OS running `xtask`.
fn host_target() -> Result<(&'static str, &'static str)> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok(("x86_64-unknown-linux-gnu", "tar.gz"))
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Ok(("x86_64-pc-windows-msvc", "zip"))
    } else {
        bail!("release packaging supports x86_64 Linux and Windows only")
    }
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn package_name(version: &str, target: &str) -> String {
    format!("storeline-{version}-{target}")
}

/// One `sha256sum`-compatible line (`<hex>  <file>`).
fn checksum_line(digest_hex: &str, file_name: &str) -> String {
    format!("{digest_hex}  {file_name}\n")
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn describe(cmd: &Command) -> String {
    let mut s = cmd.get_program().to_string_lossy().into_owned();
    for a in cmd.get_args() {
        s.push(' ');
        s.push_str(&a.to_string_lossy());
    }
    s
}

fn run(dry_run: bool, mut cmd: Command) -> Result<()> {
    println!("    $ {}", describe(&cmd));
    if dry_run {
        return Ok(());
    }
    let status = cmd
        .current_dir(root())
        .status()
        .with_context(|| format!("cannot run `{}`", describe(&cmd)))?;
    if !status.success() {
        bail!("`{}` failed", describe(&cmd));
    }
    Ok(())
}

/// `pnpm` is a `.cmd` shim on Windows, which `Command` does not resolve.
pub(crate) fn pnpm(args: &[&str]) -> Command {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "pnpm"]);
        c
    } else {
        Command::new("pnpm")
    };
    cmd.args(args);
    cmd
}

fn sha256_hex(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

fn archive(dry_run: bool, out: &Path, name: &str, ext: &str) -> Result<()> {
    let mut cmd;
    if ext == "zip" {
        cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-Command",
            &format!("Compress-Archive -Path '{name}' -DestinationPath '{name}.zip' -Force"),
        ]);
    } else {
        cmd = Command::new("tar");
        cmd.args(["-czf", &format!("{name}.tar.gz"), name]);
    }
    println!("    $ (in {}) {}", out.display(), describe(&cmd));
    if dry_run {
        return Ok(());
    }
    let status = cmd
        .current_dir(out)
        .status()
        .context("cannot run archiver")?;
    if !status.success() {
        bail!("archiving failed");
    }
    Ok(())
}

pub fn run_release(args: &[String]) -> Result<()> {
    let opts = parse_args(args, env!("CARGO_PKG_VERSION"))?;
    let (target, ext) = host_target()?;
    let name = package_name(&opts.version, target);
    let archive_name = format!("{name}.{ext}");
    let out = root().join(OUT_DIR);
    println!(
        "release: {archive_name}{}",
        if opts.dry_run { " (dry run)" } else { "" }
    );

    if opts.skip_ui {
        println!("==> skip UI build (--skip-ui): using the existing ui/dist");
    } else {
        println!("==> install UI dependencies and build the UI");
        run(
            opts.dry_run,
            pnpm(&["-C", "ui", "install", "--frozen-lockfile"]),
        )?;
        run(opts.dry_run, pnpm(&["-C", "ui", "build"]))?;
    }

    println!("==> build sl-server (embedded UI) and sl-cli");
    let mut build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    build.args([
        "build",
        "--release",
        "--locked",
        "-p",
        "sl-server",
        "--features",
        "sl-server/embed-ui",
        "-p",
        "sl-cli",
    ]);
    run(opts.dry_run, build)?;

    println!("==> package into {OUT_DIR}/");
    let staging = out.join(&name);
    println!(
        "    stage {} <- sl-server, sl-cli, README-run.txt, LICENSE",
        staging.display()
    );
    if !opts.dry_run {
        if staging.exists() {
            std::fs::remove_dir_all(&staging)?;
        }
        std::fs::create_dir_all(&staging)?;
        let release_dir = root().join("target/release");
        for bin in ["sl-server", "sl-cli"] {
            let file = exe(bin);
            std::fs::copy(release_dir.join(&file), staging.join(&file))
                .with_context(|| format!("missing release binary {file}"))?;
        }
        std::fs::copy(
            root().join("packaging/README-run.txt"),
            staging.join("README-run.txt"),
        )?;
        std::fs::copy(root().join("LICENSE"), staging.join("LICENSE"))?;
        let old = out.join(&archive_name);
        if old.exists() {
            std::fs::remove_file(old)?;
        }
    }
    archive(opts.dry_run, &out, &name, ext)?;

    println!("==> checksums");
    if opts.dry_run {
        println!("    would write {OUT_DIR}/SHA256SUMS for {archive_name}");
    } else {
        let digest = sha256_hex(&out.join(&archive_name))?;
        let line = checksum_line(&digest, &archive_name);
        std::fs::write(out.join("SHA256SUMS"), &line)?;
        print!("    {line}");
        std::fs::remove_dir_all(&staging)?;
    }
    println!("release: done");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn defaults_come_from_cargo_version() {
        let o = parse_args(&[], "0.1.0").unwrap();
        assert_eq!(
            o,
            Options {
                dry_run: false,
                skip_ui: false,
                version: "0.1.0".into()
            }
        );
    }

    #[test]
    fn flags_and_version_override() {
        let o = parse_args(
            &args(&["--dry-run", "--skip-ui", "--version", "v0.2.0-main.7"]),
            "0.1.0",
        )
        .unwrap();
        assert!(o.dry_run && o.skip_ui);
        assert_eq!(o.version, "0.2.0-main.7");
    }

    #[test]
    fn unknown_flag_and_missing_value_are_errors() {
        assert!(parse_args(&args(&["--bogus"]), "0.1.0").is_err());
        assert!(parse_args(&args(&["--version"]), "0.1.0").is_err());
    }

    #[test]
    fn archive_names_match_the_workflow() {
        assert_eq!(
            package_name("0.1.0", "x86_64-pc-windows-msvc"),
            "storeline-0.1.0-x86_64-pc-windows-msvc"
        );
    }

    #[test]
    fn checksum_line_is_sha256sum_compatible() {
        assert_eq!(checksum_line("ab12", "a.zip"), "ab12  a.zip\n");
        // SHA-256 of the empty input.
        let empty = hex::encode(Sha256::digest(b""));
        assert_eq!(
            empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
