//! A [trug] build module that renders a project's `install.sh` with
//! [reinstallme].
//!
//! ```toml
//! [[module]]
//! package = "reinstallme-trug"
//! version = "0.1"
//! config = { platforms = ["x86_64-linux", "aarch64-macos"], version = "semver" }
//! ```
//!
//! The module needs no grants. It writes one file, `install.sh`, into the
//! module's `dir` in `dist`.
//!
//! # Config
//!
//! * `platforms` (required): the `<arch>-<os>` pairs releases are built for,
//!   like `x86_64-linux` or `aarch64-macos`. Windows platforms are accepted
//!   and ignored by the script.
//! * `name`: the project name. Defaults to the app's package name.
//! * `repo`: the GitHub repository, `owner/name`. Defaults to the one in the
//!   app's `package.repository` when that is a GitHub URL.
//! * `version`: the release tag format, `semver` (default), `dated` or `any`.
//! * `windows`: `zip` (default) tells Windows users to download the zip from
//!   the releases, `none` leaves Windows out, and a table
//!   `{ note = [...], hint = "..." }` gives the header lines and the error
//!   hint.
//! * `binary`: the installed binary, when it is not named after the project.
//! * `detect`: operating systems to recognise without a release for them.
//! * `os_note`: a note added to the error for unsupported operating systems.
//! * `asset_prefix`: only pick release assets prefixed with `<name>-`.
//! * `tag_prefix`: the name release tags may be prefixed with, as in
//!   `<tag_prefix>-0.1.4`. Defaults to `name`.
//!
//! `name` and `repo` are required when the build has no Rust app.
//!
//! [trug]: https://crates.io/crates/trug
//! [reinstallme]: https://crates.io/crates/reinstallme

use reinstallme::{Arch, Os, Platform, Script, Version, Windows};
use trug_module::musli::Decode;
use trug_module::musli::value::Value;
use trug_module::{Context, Input};

/// The file the module writes.
pub const OUTPUT: &str = "install.sh";

/// The keys [`Config`] knows; musli skips unknown fields, so they are
/// rejected by hand.
const KEYS: &[&str] = &[
    "name",
    "repo",
    "platforms",
    "version",
    "windows",
    "binary",
    "detect",
    "os_note",
    "asset_prefix",
    "tag_prefix",
];

#[derive(Debug, Decode)]
#[musli(crate = trug_module::musli)]
struct Config {
    #[musli(default)]
    name: Option<String>,
    #[musli(default)]
    repo: Option<String>,
    #[musli(default)]
    platforms: Option<Vec<String>>,
    #[musli(default)]
    version: Option<String>,
    #[musli(default)]
    windows: Option<Value>,
    #[musli(default)]
    binary: Option<String>,
    #[musli(default)]
    detect: Vec<String>,
    #[musli(default)]
    os_note: Option<String>,
    #[musli(default)]
    asset_prefix: bool,
    #[musli(default)]
    tag_prefix: Option<String>,
}

/// The table form of `windows`.
#[derive(Debug, Decode)]
#[musli(crate = trug_module::musli)]
struct CustomWindows {
    note: Vec<String>,
    hint: String,
}

/// Render `install.sh` for a module input.
///
/// This is what the module runs, without the context, so it can be called
/// off wasm.
pub fn render(input: &Input) -> Result<String, String> {
    let table: Value = input.config()?;

    if let Some(entries) = table.as_map() {
        for (key, _) in entries {
            match key.as_str() {
                Some(key) if KEYS.contains(&key) => {}
                Some(key) => {
                    return Err(format!(
                        "invalid config: unknown key `{key}`, expected one of `{}`",
                        KEYS.join("`, `")
                    ));
                }
                None => return Err(String::from("invalid config: keys must be strings")),
            }
        }
    }

    let config: Config = input.config()?;

    let package = input.package.as_ref();

    let name = match (config.name, package) {
        (Some(name), _) => name,
        (None, Some(package)) => package.name.clone(),
        (None, None) => {
            return Err(String::from(
                "missing `name` in config: the build has no Rust package to take it from",
            ));
        }
    };

    let repo = match (config.repo, package) {
        (Some(repo), _) => repo,
        (None, Some(package)) => match package.repository.as_deref() {
            Some(url) => github_repo(url).ok_or_else(|| {
                format!("missing `repo` in config: package.repository `{url}` is not a GitHub URL")
            })?,
            None => {
                return Err(String::from(
                    "missing `repo` in config: the package has no `repository`",
                ));
            }
        },
        (None, None) => {
            return Err(String::from(
                "missing `repo` in config: the build has no Rust package to take it from",
            ));
        }
    };

    let platforms = config
        .platforms
        .ok_or_else(|| String::from("missing `platforms` in config"))?;

    let mut script = Script::new(name, repo);

    for platform in &platforms {
        script = script.platform(parse_platform(platform)?);
    }

    for os in &config.detect {
        let os = parse_os(os).ok_or_else(|| format!("unknown os `{os}` in `detect`"))?;
        script = script.detect(os);
    }

    let version = match config.version.as_deref() {
        None | Some("semver") => Version::Semver,
        Some("dated") => Version::Dated,
        Some("any") => Version::Any,
        Some(other) => {
            return Err(format!(
                "unknown `version` `{other}`: expected `semver`, `dated` or `any`"
            ));
        }
    };

    let windows = match config.windows {
        None => Some(Windows::default()),
        Some(windows) => match windows.as_str() {
            Some("zip") => Some(Windows::default()),
            Some("none") => None,
            Some(other) => {
                return Err(format!(
                    "unknown `windows` `{other}`: expected `zip`, `none` or a table with `note` and `hint`"
                ));
            }
            None => {
                let CustomWindows { note, hint } =
                    trug_module::musli::value::decode_text(&windows).map_err(|e| {
                        format!("invalid `windows`: expected `zip`, `none` or a table with `note` and `hint`: {e}")
                    })?;
                Some(Windows { note, hint })
            }
        },
    };

    script = script
        .version(version)
        .windows(windows)
        .asset_prefix(config.asset_prefix);

    if let Some(binary) = config.binary {
        script = script.binary(binary);
    }

    if let Some(prefix) = config.tag_prefix {
        script = script.tag_prefix(prefix);
    }

    if let Some(note) = config.os_note {
        script = script.os_note(note);
    }

    script.render().map_err(|e| e.to_string())
}

/// The module's run function.
pub fn run(input: Input, ctx: &mut Context) -> Result<(), String> {
    let script = render(&input)?;
    ctx.write(OUTPUT, script)?;
    Ok(())
}

trug_module::export!(run);

fn parse_platform(platform: &str) -> Result<Platform, String> {
    let parsed = platform
        .split_once('-')
        .and_then(|(arch, os)| Some(Platform::new(parse_arch(arch)?, parse_os(os)?)));

    parsed.ok_or_else(|| {
        format!("unknown platform `{platform}` in `platforms`: expected `<arch>-<os>` like `x86_64-linux`")
    })
}

fn parse_arch(arch: &str) -> Option<Arch> {
    match arch {
        "x86_64" => Some(Arch::X86_64),
        "aarch64" => Some(Arch::Aarch64),
        _ => None,
    }
}

fn parse_os(os: &str) -> Option<Os> {
    match os {
        "linux" => Some(Os::Linux),
        "macos" => Some(Os::Macos),
        "windows" => Some(Os::Windows),
        _ => None,
    }
}

/// `owner/name` from a GitHub repository URL.
fn github_repo(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;

    if owner.is_empty() || name.is_empty() || name.contains('/') {
        return None;
    }

    Some(format!("{owner}/{name}"))
}
