//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/reinstallme-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/reinstallme)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/reinstallme.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/reinstallme)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-reinstallme-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/reinstallme)
//!
//! Give your command line tools a one-line installer, and let them update
//! themselves.
//!
//! You publish prebuilt release archives on GitHub. Your users want to type
//! one line:
//!
//! ```text
//! curl -fsSL https://udoprog.github.io/<project>/install.sh | sh
//! ```
//!
//! and later run `<project> update` to get the next release. reinstallme
//! does both from a small description of your project, so every project
//! ships the same well-tested installer instead of a hand-edited copy.
//!
//! * **One installer, many projects.** The script is rendered, not copied:
//!   fixes land everywhere on the next build.
//! * **Automated.** The [reinstallme-trug] module renders `install.sh` as
//!   part of your site's [trug] build, so it is published with every
//!   GitHub Pages deploy.
//! * **Pure.** Rendering does no I/O and the default build has no
//!   dependencies, so it runs anywhere, including inside a wasm module.
//! * **Configurable where projects differ.** The supported platforms, the
//!   release tag format, the binaries installed and the Windows note.
//! * **Conventional.** The script installs into
//!   `${<PROJECT>_INSTALL_DIR:-$HOME/.local/bin}` and `<PROJECT>_VERSION`
//!   pins a release.
//!
//! <br>
//!
//! ## How it works
//!
//! Your releases carry archives named `<name>-<version>-<arch>-<os>.tar.gz`
//! with the binaries at the archive root. Their tags are the bare version
//! (`0.1.4`, `v0.1.4`, `2026-05-04`) or the version prefixed with the
//! project's name (`trug-0.1.4`), as tagged for a crate in a workspace;
//! releases of other crates in the same repository are skipped. The newest
//! release is the one with the highest version, not the last one published.
//!
//! The rendered script is plain POSIX `sh` that needs only `tar`, `awk` and
//! `curl` or `wget`. It works out the machine's `<arch>-<os>`, refuses
//! platforms you do not build for with a clear error, asks the GitHub API for
//! the newest release (or the one `<PROJECT>_VERSION` names), downloads the
//! matching archive, installs the binaries and warns when the install directory
//! is not on `PATH`. A script which is interrupted or only partly downloaded
//! leaves the installed binaries as they were, or replaced whole.
//!
//! <br>
//!
//! ## Publishing install.sh with trug
//!
//! The easiest way to ship the script is to let your site build render it.
//! Add the [reinstallme-trug] module to the site's `Trug.toml`:
//!
//! ```toml
//! [[module]]
//! package = "reinstallme-trug"
//! version = "0.1"
//! config = { platforms = ["x86_64-linux", "aarch64-macos"], version = "semver" }
//! ```
//!
//! `trug build` then writes `install.sh` into `dist` next to the rest of the
//! site, and the workflow that deploys your site to GitHub Pages publishes
//! it:
//!
//! ```yaml
//! - uses: udoprog/actions@trug
//! - run: trug build -c site/Trug.toml --release --locked --public-url /<project>/
//! ```
//!
//! The project name and repository default to the site's Rust app; every
//! option is listed in [reinstallme-trug]'s documentation.
//!
//! <br>
//!
//! ## Rendering the script yourself
//!
//! Without trug, describe the project with a [`Script`] and write what
//! [`Script::render`] returns wherever your site is built:
//!
//! ```
//! use reinstallme::{Arch, Os, Platform, Script, Version};
//!
//! let script = Script::new("trug", "udoprog/trug")
//!     .platform(Platform::new(Arch::X86_64, Os::Linux))
//!     .platform(Platform::new(Arch::Aarch64, Os::Macos))
//!     .version(Version::Semver)
//!     .render()?;
//!
//! assert!(script.starts_with("#!/bin/sh\n"));
//! # Ok::<_, reinstallme::Error>(())
//! ```
//!
//! <br>
//!
//! ## Updating in place
//!
//! With the `reinstall` feature, the [`reinstall` module](crate::reinstall)
//! gives an app its own `update` subcommand: it finds the latest of the same
//! releases, downloads the archive for the running platform and replaces the
//! running binary, and the others you name, with those in it.
//!
//! It works in the real filesystem, or in any other which implements
//! [`Filesystem`](crate::fs::Filesystem). To test an update in memory, it is
//! implemented for [terrarium]:
//!
//! * `terrarium-core1` is the feature for terrarium `0.10` and later, through
//!   [terrarium-core] `1.0`.
//! * `terrarium09` is the feature for terrarium `0.9`, and needs Rust 1.95.
//!
//! [reinstallme-trug]: https://docs.rs/reinstallme-trug
//! [terrarium]: https://docs.rs/terrarium
//! [terrarium-core]: https://docs.rs/terrarium-core/1
//! [trug]: https://crates.io/crates/trug

#![no_std]

extern crate alloc;

#[cfg(feature = "reinstall")]
extern crate std;

#[cfg(feature = "reinstall")]
pub mod fs;
#[cfg(feature = "reinstall")]
pub mod reinstall;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// A CPU architecture releases are built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Arch {
    /// `x86_64`.
    X86_64,
    /// `aarch64`.
    Aarch64,
}

impl Arch {
    /// The name used in archive names.
    pub fn as_str(&self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "aarch64",
        }
    }
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An operating system releases are built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Os {
    /// `linux`.
    Linux,
    /// `macos`.
    Macos,
    /// `windows`.
    Windows,
}

impl Os {
    /// The name used in archive names.
    pub fn as_str(&self) -> &'static str {
        match self {
            Os::Linux => "linux",
            Os::Macos => "macos",
            Os::Windows => "windows",
        }
    }
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A platform a release archive is built for, written `<arch>-<os>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Platform {
    /// The architecture.
    pub arch: Arch,
    /// The operating system.
    pub os: Os,
}

impl Platform {
    /// Construct a platform.
    pub const fn new(arch: Arch, os: Os) -> Self {
        Self { arch, os }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.arch, self.os)
    }
}

/// The format of a project's release tags, as described to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Version {
    /// Semantic versions, like `0.1.0`.
    #[default]
    Semver,
    /// Dated tags, like `2026-05-04`.
    Dated,
    /// Either semantic versions or dated tags.
    Any,
}

/// How the script treats Windows, which it never installs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows {
    /// Comment lines in the script header, without the leading `# `.
    pub note: Vec<String>,
    /// What the error tells a Windows user to do instead, in a single line.
    /// `$repo` stands for the repository, `owner/name`; anything else is shown
    /// as it is.
    pub hint: String,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            note: alloc::vec![String::from(
                "Windows is not supported by this script; download the zip from the releases."
            )],
            hint: String::from("use the zip from https://github.com/$repo/releases"),
        }
    }
}

/// An error raised when a [`Script`] is misconfigured.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The repository is not of the form `owner/name`.
    Repo(String),
    /// A name is not safe to put in the script.
    Name(String),
    /// A text put in an error message has a line break.
    LineBreak(String),
    /// No non-Windows platforms are configured.
    NoPlatforms,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Repo(repo) => write!(f, "repository `{repo}` is not of the form `owner/name`"),
            Error::Name(name) => write!(
                f,
                "`{name}` must be non-empty ASCII alphanumerics, `-` or `_`, and not start with `-`"
            ),
            Error::LineBreak(text) => write!(f, "{text:?} must be a single line"),
            Error::NoPlatforms => write!(f, "no platforms the script can install on"),
        }
    }
}

impl core::error::Error for Error {}

/// The description of a project an `install.sh` is rendered from.
#[derive(Debug, Clone)]
pub struct Script {
    name: String,
    binaries: Vec<String>,
    repo: String,
    platforms: Vec<Platform>,
    detect: Vec<Os>,
    version: Version,
    windows: Option<Windows>,
    os_note: Option<String>,
    asset_prefix: bool,
    tag_prefix: Option<String>,
}

impl Script {
    /// Describe the project `name`, released from the GitHub repository
    /// `repo` (`owner/name`).
    ///
    /// The script's header gives its address as
    /// `https://<owner>.github.io/<repository>/install.sh`, the repository's
    /// GitHub Pages site.
    /// Its variables are named after the project in upper case, with `_` for
    /// `-` and in front of a leading digit: `7zip` has `_7ZIP_VERSION`.
    pub fn new(name: impl Into<String>, repo: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            binaries: Vec::new(),
            repo: repo.into(),
            platforms: Vec::new(),
            detect: Vec::new(),
            version: Version::default(),
            windows: Some(Windows::default()),
            os_note: None,
            asset_prefix: false,
            tag_prefix: None,
        }
    }

    /// The installed binary, when it is not named after the project.
    ///
    /// This replaces any binaries set with [`Script::binaries`].
    pub fn binary(mut self, binary: impl Into<String>) -> Self {
        self.binaries = alloc::vec![binary.into()];
        self
    }

    /// The binaries installed from the release archive, when it holds more
    /// than one.
    ///
    /// The first is the primary binary: the script fails when the archive
    /// lacks it. The others are installed when the archive has them and
    /// skipped otherwise. An empty list installs the binary named after the
    /// project. This replaces any binary set with [`Script::binary`].
    ///
    /// An app which updates itself with the `reinstall` feature should give the
    /// same list to [`Update::binaries`](crate::reinstall::Update::binaries).
    /// Otherwise an update leaves all but the running one at the old version.
    ///
    /// ```
    /// use reinstallme::{Arch, Os, Platform, Script};
    ///
    /// let script = Script::new("mediavert", "udoprog/mediavert")
    ///     .binaries(["mediavert", "bookvert", "audiovert"])
    ///     .platform(Platform::new(Arch::X86_64, Os::Linux))
    ///     .render()?;
    ///
    /// assert!(script.contains("for bin in mediavert bookvert audiovert; do"));
    /// # Ok::<_, reinstallme::Error>(())
    /// ```
    pub fn binaries<I>(mut self, binaries: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.binaries = binaries.into_iter().map(Into::into).collect();
        self
    }

    /// Add a platform releases are built for. Windows platforms are ignored,
    /// see [`Script::windows`].
    pub fn platform(mut self, platform: Platform) -> Self {
        self.platforms.push(platform);
        self
    }

    /// Recognise `os` even though no release is built for it, so its users
    /// get the "no prebuilt" error for their architecture. Linux is always
    /// recognised, and Windows is up to [`Script::windows`].
    pub fn detect(mut self, os: Os) -> Self {
        self.detect.push(os);
        self
    }

    /// The format of release tags, which picks the example in the script's
    /// header. The script finds tags of either format whatever this is.
    pub fn version(mut self, version: Version) -> Self {
        self.version = version;
        self
    }

    /// How Windows is handled, or `None` to not mention Windows at all.
    pub fn windows(mut self, windows: Option<Windows>) -> Self {
        self.windows = windows;
        self
    }

    /// A note appended in parentheses to the error for unsupported operating
    /// systems, in a single line like `wolo requires Linux`.
    pub fn os_note(mut self, note: impl Into<String>) -> Self {
        self.os_note = Some(note.into());
        self
    }

    /// Only pick release archives named `<name>-...-<platform>.tar.gz`, for
    /// releases that carry other archives for the same platform.
    ///
    /// Such an archive is always preferred. Without this option, a release
    /// which has none falls back to its first archive for the platform.
    pub fn asset_prefix(mut self, asset_prefix: bool) -> Self {
        self.asset_prefix = asset_prefix;
        self
    }

    /// The name release tags may be prefixed with, as in `<prefix>-0.1.4`,
    /// when it is not the project's name.
    pub fn tag_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.tag_prefix = Some(prefix.into());
        self
    }

    /// Render the `install.sh` script.
    pub fn render(&self) -> Result<String, Error> {
        let name = checked(&self.name, false)?;
        let binaries = match self.binaries.as_slice() {
            [] => alloc::vec![name],
            binaries => binaries
                .iter()
                .map(|b| checked(b, false))
                .collect::<Result<Vec<_>, _>>()?,
        };

        let binary = binaries.first().copied().unwrap_or(name);
        let prefix = checked(self.tag_prefix.as_deref().unwrap_or(name), false)?;

        let (owner, repo_name) = self
            .repo
            .split_once('/')
            .ok_or_else(|| Error::Repo(self.repo.clone()))?;
        checked(owner, true).map_err(|_| Error::Repo(self.repo.clone()))?;
        checked(repo_name, true).map_err(|_| Error::Repo(self.repo.clone()))?;

        let platforms = self
            .platforms
            .iter()
            .filter(|p| p.os != Os::Windows)
            .map(|p| alloc::format!("{p}"))
            .collect::<Vec<_>>();

        if platforms.is_empty() {
            return Err(Error::NoPlatforms);
        }

        let has_os =
            |os: Os| self.platforms.iter().any(|p| p.os == os) || self.detect.contains(&os);

        let digit = name.starts_with(|c: char| c.is_ascii_digit());
        let env: String = digit
            .then_some('_')
            .into_iter()
            .chain(name.chars().map(|c| match c {
                '-' => '_',
                c => c.to_ascii_uppercase(),
            }))
            .collect();

        let mut out = String::new();
        let mut line = |s: &str| {
            out.push_str(s);
            out.push('\n');
        };

        let described = match binaries.as_slice() {
            [binary] if *binary == name => String::from(name),
            binaries => {
                let listed = binaries
                    .iter()
                    .map(|b| alloc::format!("`{b}`"))
                    .collect::<Vec<_>>();
                alloc::format!("{name} ({})", listed.join(", "))
            }
        };

        line("#!/bin/sh");
        line(&alloc::format!(
            "# Installs the latest prebuilt {described} into ${{{env}_INSTALL_DIR:-$HOME/.local/bin}}."
        ));
        line("#");
        line(&alloc::format!(
            "#   curl -fsSL https://{owner}.github.io/{repo_name}/install.sh | sh"
        ));
        line("#");

        let pins = match self.version {
            Version::Semver => "pins a release (the tag, e.g. 0.1.0)",
            Version::Dated => "pins a release (the dated tag, e.g. 2026-05-04)",
            Version::Any => "pins a release tag (e.g. 0.0.7 or 2026-05-04)",
        };

        line(&alloc::format!(
            "# {env}_VERSION {pins} instead of the latest."
        ));

        if let Some(windows) = &self.windows {
            for note in &windows.note {
                for note in note.trim_end_matches(['\r', '\n']).split('\n') {
                    line(&alloc::format!("# {}", note.trim_end_matches('\r')));
                }
            }
        }

        line("");
        line("set -eu");
        line("");
        line(&alloc::format!("repo=\"{}\"", self.repo));
        line(HEAD_BODY.trim_start_matches('\n').trim_end_matches('\n'));
        line(&alloc::format!("    printf '%s\\n' \"{name}-install: $*\""));
        line("}");
        line("");
        line("die() {");
        line(&alloc::format!(
            "    printf '%s\\n' \"{name}-install: error: $*\" >&2"
        ));
        line(DETECT_BODY.trim_start_matches('\n').trim_end_matches('\n'));
        line("    Linux) os=linux ;;");

        if has_os(Os::Macos) {
            line("    Darwin) os=macos ;;");
        }

        if let Some(windows) = &self.windows {
            line(&alloc::format!(
                "    MINGW* | MSYS* | CYGWIN*) die \"this script does not support Windows; {}\" ;;",
                quoted(&windows.hint, "repo")?
            ));
        }

        let os_note = match &self.os_note {
            Some(note) => alloc::format!(" ({})", quoted(note, "")?),
            None => String::new(),
        };

        line(&alloc::format!(
            "    *) die \"no prebuilt {binary} for $machine-$os{os_note}\" ;;"
        ));
        line("    esac");
        line("");
        line("    case \"$machine\" in");
        line("    x86_64 | amd64) arch=x86_64 ;;");
        line("    aarch64 | arm64) arch=aarch64 ;;");
        line(&alloc::format!(
            "    *) die \"no prebuilt {binary} for $machine-$os\" ;;"
        ));
        line("    esac");
        line("");
        line("    # The platforms releases are built for.");
        line("    case \"$arch-$os\" in");
        line(&alloc::format!("    {}) ;;", platforms.join(" | ")));
        line(&alloc::format!(
            "    *) die \"no prebuilt {binary} for $arch-$os\" ;;"
        ));

        let (archive, other) = if self.asset_prefix {
            PREFIXED_ARCHIVE
        } else {
            ANY_ARCHIVE
        };

        let tail = TAIL
            .trim_start_matches('\n')
            .replace("@ARCHIVE@", archive)
            .replace("@OTHER@", other)
            .replace("@BINS@", &binaries.join(" "))
            .replace("@NAME@", name)
            .replace("@ENV@", &env)
            .replace("@PREFIX@", prefix)
            .replace("@BIN@", binary);

        out.push_str(&tail);
        Ok(out)
    }
}

/// Escape `text` to be shown as it is by a double-quoted string in the script,
/// but for references to `variable`, if not empty.
fn quoted(text: &str, variable: &str) -> Result<String, Error> {
    if text.contains(['\r', '\n']) {
        return Err(Error::LineBreak(String::from(text)));
    }

    let mut out = String::new();
    let mut chars = text.chars();

    while let Some(c) = chars.next() {
        let expanded = c == '$'
            && !variable.is_empty()
            && chars.as_str().strip_prefix(variable).is_some_and(|rest| {
                !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            });

        if matches!(c, '"' | '`' | '\\' | '$') && !expanded {
            out.push('\\');
        }

        out.push(c);
    }

    Ok(out)
}

/// Check the name of a project, a binary or a tag's prefix, or with `dot` a
/// part of the repository.
fn checked(name: &str, dot: bool) -> Result<&str, Error> {
    let valid = !name.is_empty()
        && (dot || !name.starts_with('-'))
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || (dot && c == '.'));

    if valid {
        Ok(name)
    } else {
        Err(Error::Name(String::from(name)))
    }
}

const HEAD_BODY: &str = r#"
api="https://api.github.com/repos/$repo/releases"

say() {
"#;

const DETECT_BODY: &str = r#"
    exit 1
}

# Prints the <arch>-<os> pair for this machine, or fails.
detect_platform() {
    os=$(uname -s)
    machine=$(uname -m)

    case "$os" in
"#;

const TAIL: &str = r##"
    esac

    printf '%s\n' "$arch-$os"
}

# Reads a URL to stdout, or to the file given as the second argument.
fetch() {
    if command -v curl >/dev/null 2>&1; then
        if [ $# -gt 1 ]; then
            curl -fsSL -o "$2" "$1"
        else
            curl -fsSL "$1"
        fi
    elif command -v wget >/dev/null 2>&1; then
        if [ $# -gt 1 ]; then
            wget -q -O "$2" "$1"
        else
            wget -q -O - "$1"
        fi
    else
        die "need curl or wget"
    fi
}

# Picks the download URL of the archive for the platform given from release
# JSON on stdin@ARCHIVE@
pick_asset() {
    grep -o '"browser_download_url": *"[^"]*"' |
        sed 's/^[^:]*: *"//; s/"$//' |
        awk -F / -v suffix="-$1.tar.gz" '
            function is_archive(name,    start) {
                start = length(name) - length(suffix) + 1
                return start > 0 && substr(name, start) == suffix
            }
            !is_archive($NF) { next }
            index($NF, "@NAME@-") == 1 && is_archive(substr($NF, length("@NAME@-"))) {
                print
                found = 1
                exit
            }
@OTHER@        '
}

# Picks the newest release's tag from release list JSON on stdin, skipping
# pre-releases: the highest version tagged @PREFIX@-<version>, or when there is
# none, the highest tagged with a bare version. The first wins a tie. Other
# packages' releases are skipped.
pick_tag() {
    grep -o -e '"tag_name": *"[^"]*"' -e '"prerelease": *[a-z]*' |
        awk -F '"' '
            # Splits off the numbers a version starts with, and counts them.
            # Whether anything but a build after a + follows is out["suffix"].
            function numbers(version, out,    n, i) {
                sub(/^v/, "", version)
                sub(/[+].*/, "", version)
                n = split(version, out, /[.-]/)
                i = 1
                while (i <= n && out[i] ~ /^[0-9]+$/) i++
                out["suffix"] = (i <= n)
                return i - 1
            }
            function is_newer(a, b,    as, bs, n, m, i, x, y) {
                n = numbers(a, as)
                m = numbers(b, bs)
                for (i = 1; i <= n || i <= m; i++) {
                    x = i <= n ? as[i] + 0 : 0
                    y = i <= m ? bs[i] + 0 : 0
                    if (x != y) return (x > y)
                }
                return (as["suffix"] < bs["suffix"])
            }
            $2 == "tag_name" { tag = $4 }
            $2 != "prerelease" || $3 !~ /false/ { next }
            tag ~ /^@PREFIX@-v?[0-9]+([.+-]|$)/ {
                version = tag
                sub(/^@PREFIX@-/, "", version)
                if (best == "" || is_newer(version, best)) { best = version; prefixed = tag }
                next
            }
            tag ~ /^v?[0-9]+([.+-]|$)/ {
                if (bare == "" || is_newer(tag, bare)) bare = tag
            }
            END { if (prefixed != "") print prefixed; else if (bare != "") print bare }
        '
}

# Removes the temporary files, however the script ends.
cleanup() {
    trap '' HUP INT TERM
    if [ -n "$stage" ]; then rm -rf "$stage"; fi
    if [ -n "$tmp" ]; then rm -rf "$tmp"; fi
}

# Called on the last line, so that a script cut short does nothing.
main() {
    command -v tar >/dev/null 2>&1 || die "need tar"
    command -v awk >/dev/null 2>&1 || die "need awk"
    command -v curl >/dev/null 2>&1 || command -v wget >/dev/null 2>&1 || die "need curl or wget"

    platform=$(detect_platform)
    dir=${@ENV@_INSTALL_DIR:-$HOME/.local/bin}
    version=${@ENV@_VERSION:-}

    while [ "$dir" != / ] && [ "$dir" != "${dir%/}" ]; do
        dir=${dir%/}
    done

    if [ -n "$version" ]; then
        say "looking up release $version"

        # A version may be tagged with the prefix or without it, and with a v.
        case "$version" in
        @PREFIX@-*) set -- "$version" ;;
        v*) set -- "@PREFIX@-$version" "$version" ;;
        *) set -- "@PREFIX@-$version" "@PREFIX@-v$version" "$version" "v$version" ;;
        esac
    else
        say "looking up the latest release"
        releases=$(fetch "$api?per_page=100") || die "could not read $api"
        tag=$(printf '%s\n' "$releases" | pick_tag) || true
        [ -n "$tag" ] || die "no release of @BIN@ found in $repo"
        set -- "$tag"
    fi

    release=
    for tag in "$@"; do
        release=$(fetch "$api/tags/$tag" 2>/dev/null) && break
        release=
    done

    [ -n "$release" ] || die "could not read release ${version:-$tag} from $api/tags"
    url=$(printf '%s\n' "$release" | pick_asset "$platform") || true
    [ -n "$url" ] || die "no prebuilt @BIN@ for $platform in release $tag"

    tmp=
    stage=
    trap cleanup EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    tmp=$(mktemp -d)

    say "downloading $url"
    fetch "$url" "$tmp/@BIN@.tar.gz" || die "download failed"
    mkdir "$tmp/extract"
    tar -xzf "$tmp/@BIN@.tar.gz" -C "$tmp/extract" || die "could not unpack the archive"
    [ -f "$tmp/extract/@BIN@" ] || die "archive has no @BIN@ binary"

    # Staged inside $dir, so that renaming replaces each binary in one step.
    mkdir -p "$dir" || die "could not create $dir"
    stage=$(mktemp -d "$dir/.@BIN@-install.XXXXXX") || die "could not write to $dir"

    for bin in @BINS@; do
        [ -f "$tmp/extract/$bin" ] || continue
        [ ! -d "$dir/$bin" ] || die "$dir/$bin is a directory"
        cp "$tmp/extract/$bin" "$stage/$bin" || die "could not write to $dir"
        chmod +x "$stage/$bin"
    done

    for bin in @BINS@; do
        [ -f "$stage/$bin" ] || continue
        mv -f "$stage/$bin" "$dir/$bin" || die "could not replace $dir/$bin"
        say "installed $dir/$bin"
    done

    case ":$PATH:" in
    *":$dir:"* | *":$dir/:"*) ;;
    *) say "warning: $dir is not on your PATH; add it to your shell profile" ;;
    esac
}

main "$@"
"##;

/// How the script's `pick_asset` is described and completed when an archive may
/// have another name than the project's.
const ANY_ARCHIVE: (&str, &str) = (
    r#": the first named @NAME@-...-<platform>.tar.gz, or when there is
# none, the first for the platform."#,
    r#"            other == "" { other = $0 }
            END { if (!found && other != "") print other }
"#,
);

/// As [`ANY_ARCHIVE`], with [`Script::asset_prefix`].
const PREFIXED_ARCHIVE: (&str, &str) = (r#": the first named @NAME@-...-<platform>.tar.gz."#, "");
