//! Replace the running binary with the latest GitHub release, for an app's
//! `update` subcommand.
//!
//! It reads the newest release of a repository, compares its tag with the
//! running version, downloads the archive for this platform
//! (`<name>-<version>-<arch>-<os>.tar.gz`, `.zip` on Windows, binary at the
//! root) and renames the new binary over the running one. On Windows the
//! running executable is first moved aside to `<name>.old.exe`. Other binaries
//! in the archive are replaced too when named with [`Update::binaries`].
//!
//! Tags may be semantic versions (`1.2.3`, `v1.2.3`) or dated (`2026-05-04`,
//! `2026-05-04-1`), see [`is_newer`], optionally prefixed with the app's name
//! (`trug-1.2.3`) as tagged for a crate in a workspace. Releases whose tags
//! are not versions, like other crates' (`trug-module-0.1.1`), drafts and
//! pre-releases are skipped.
//!
//! A download is compared to the SHA-256 digest GitHub has for the file, where
//! it has one, before anything is replaced. An app with a saved GitHub token
//! can give it to [`Update::token`] for a higher rate limit.
//!
//! Networking is blocking; async apps call it from
//! `tokio::task::spawn_blocking` or similar.
//!
//! Files are accessed through a [`Filesystem`]. [`Update::check`],
//! [`Pending::install`], [`extract`] and [`replace`] use the real one, and
//! each has a variant ending in `_with` which is given another, such as one in
//! memory in a test.
//!
//! # Examples
//!
//! Progress is reported through a [`Reporter`], silent by default, so an app
//! can show it in its own style: printed lines, a progress bar, its own
//! logging.
//!
//! ```no_run
//! use reinstallme::reinstall::{Check, Event, Reporter, Update};
//!
//! let reporter = Reporter::new(|event| match event {
//!     Event::Downloading { name, version, .. } => println!("Downloading {name} {version}"),
//!     Event::DownloadProgress { done, total: Some(total), .. } => {
//!         eprint!("\r{} / {} KiB", done / 1024, total / 1024)
//!     }
//!     Event::Downloaded { .. } => eprintln!(),
//!     Event::Replacing { exe } => println!("Replacing {}", exe.display()),
//!     _ => {}
//! });
//!
//! let update = Update::new("trug", "udoprog/trug", env!("CARGO_PKG_VERSION"))
//!     .force(false)
//!     .reporter(reporter);
//!
//! match update.check()? {
//!     Check::UpToDate { current, .. } => println!("trug {current} is up to date"),
//!     Check::Available(pending) => {
//!         let (from, to) = (pending.current().to_owned(), pending.latest().to_owned());
//!         pending.install()?;
//!         println!("trug updated from {from} to {to}");
//!     }
//! }
//! # Ok::<_, reinstallme::reinstall::Error>(())
//! ```

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use std::env::consts::EXE_SUFFIX;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::blocking::{Client, Request, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::fs::{Filesystem, Real};
use crate::{Arch, Os, Platform};

impl Platform {
    /// The platform this binary was built for, if releases are built for it.
    pub fn current() -> Option<Self> {
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            return None;
        };

        let os = if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            return None;
        };

        Some(Self::new(arch, os))
    }

    /// How the name of this platform's release archive ends, like
    /// `-x86_64-linux.tar.gz` or `-x86_64-windows.zip`.
    pub fn archive_suffix(&self) -> String {
        let ext = match self.os {
            Os::Windows => "zip",
            _ => "tar.gz",
        };

        format!("-{self}.{ext}")
    }
}

/// Whether `latest` is newer than `current`.
///
/// Compares the leading numeric segments split on `.` and `-` after an
/// optional `v`, ignoring trailing zeros, so `1.2.3` and dated `2026-05-04`
/// tags both order as expected. With the same numbers, one followed by
/// anything else, like `1.2.3-rc.1`, is older than one which is not, but two
/// such are not told apart. A build, like `+abc`, is ignored. `None` if either
/// is not a version, as with a build from source.
pub fn is_newer(latest: &str, current: &str) -> Option<bool> {
    Some(parse_version(latest)? > parse_version(current)?)
}

/// Ordered by its numbers, and then with a suffix before without.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ParsedVersion {
    numbers: Vec<u64>,
    is_final: bool,
}

fn parse_version(version: &str) -> Option<ParsedVersion> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let version = version.split('+').next().unwrap_or(version);

    let mut numbers = Vec::new();
    let mut is_final = true;

    for part in version.split(['.', '-']) {
        let Ok(number) = part.parse::<u64>() else {
            is_final = false;
            break;
        };

        numbers.push(number);
    }

    if numbers.is_empty() {
        return None;
    }

    while numbers.len() > 1 && numbers.last() == Some(&0) {
        numbers.pop();
    }

    Some(ParsedVersion { numbers, is_final })
}

/// The version a release tag names: the tag without a leading `<prefix>-`
/// when a version follows it, and without a leading `v`.
pub fn tag_version<'a>(tag: &'a str, prefix: &str) -> &'a str {
    let tag = strip_tag_prefix(tag, prefix).unwrap_or(tag);
    tag.strip_prefix('v').unwrap_or(tag)
}

fn strip_tag_prefix<'a>(tag: &'a str, prefix: &str) -> Option<&'a str> {
    tag.strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('-'))
        .filter(|rest| parse_version(rest).is_some())
}

/// The newest of `releases` tagged `<prefix>-<version>`, or when there are
/// none, the newest tagged with a bare version. Drafts and pre-releases are
/// skipped, and the first wins a tie.
pub fn latest<'a>(releases: &'a [Release], prefix: &str) -> Option<&'a Release> {
    let mut prefixed: Option<(&Release, ParsedVersion)> = None;
    let mut bare: Option<(&Release, ParsedVersion)> = None;

    for release in releases {
        if release.draft || release.prerelease {
            continue;
        }

        let (best, version) = match strip_tag_prefix(&release.tag_name, prefix) {
            Some(version) => (&mut prefixed, version),
            None => (&mut bare, release.tag_name.as_str()),
        };

        let Some(version) = parse_version(version) else {
            continue;
        };

        if best.as_ref().is_none_or(|(_, best)| version > *best) {
            *best = Some((release, version));
        }
    }

    prefixed.or(bare).map(|(release, _)| release)
}

/// A GitHub release, as the releases API returns it.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct Release {
    /// The release's tag, like `v1.2.3`, `trug-1.2.3` or `2026-05-04`.
    pub tag_name: String,
    /// Whether the release is a draft.
    #[serde(default)]
    pub draft: bool,
    /// Whether the release is a pre-release.
    #[serde(default)]
    pub prerelease: bool,
    /// Files attached to the release.
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    /// The version the tag names, see [`tag_version`].
    pub fn version(&self, prefix: &str) -> &str {
        tag_version(&self.tag_name, prefix)
    }

    /// The archive of `name` for `platform`.
    pub fn asset(&self, name: &str, platform: Platform) -> Option<&Asset> {
        let suffix = platform.archive_suffix();

        self.assets.iter().find(|a| {
            a.name
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('-') && rest.ends_with(&suffix))
        })
    }
}

/// A file attached to a [`Release`].
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct Asset {
    /// The file name.
    pub name: String,
    /// Where to download it from.
    pub browser_download_url: String,
    /// The digest of the file as `<algorithm>:<hex>`, like `sha256:9f86d0…`,
    /// if GitHub recorded one.
    #[serde(default)]
    pub digest: Option<String>,
}

impl Asset {
    /// The hex digits of the SHA-256 digest. `None` without a digest or for
    /// another algorithm, an error if it is malformed.
    fn sha256(&self) -> Result<Option<&str>, Error> {
        let Some(digest) = &self.digest else {
            return Ok(None);
        };

        let Some((algorithm, hex)) = digest.split_once(':') else {
            return Ok(None);
        };

        if !algorithm.eq_ignore_ascii_case("sha256") {
            return Ok(None);
        }

        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::MalformedDigest {
                name: self.name.clone(),
                digest: digest.clone(),
            });
        }

        Ok(Some(hex))
    }
}

/// An error raised while updating.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The HTTP client could not be built.
    Client(reqwest::Error),
    /// A request failed.
    Http {
        /// The requested URL.
        url: String,
        /// The error.
        source: reqwest::Error,
    },
    /// A response was not the expected JSON.
    Json {
        /// The requested URL.
        url: String,
        /// The error.
        source: serde_json::Error,
    },
    /// A file operation failed.
    Io {
        /// The file operated on.
        path: PathBuf,
        /// The error.
        source: io::Error,
    },
    /// A zip archive could not be read.
    Zip {
        /// The archive.
        path: PathBuf,
        /// The error.
        source: zip::result::ZipError,
    },
    /// The archive has no binary at its root.
    MissingBinary {
        /// The archive.
        path: PathBuf,
        /// The binary looked for.
        binary: String,
    },
    /// The SHA-256 digest GitHub gives for a file is not one.
    MalformedDigest {
        /// The file name.
        name: String,
        /// The digest given.
        digest: String,
    },
    /// The downloaded file is not the one GitHub has the digest of.
    DigestMismatch {
        /// The file name.
        name: String,
        /// The SHA-256 digest GitHub gives, in hex.
        expected: String,
        /// The SHA-256 digest of what was downloaded, in hex.
        actual: String,
    },
    /// Releases are not built for the platform this binary runs on.
    UnsupportedPlatform,
    /// The repository has no release whose tag is a version.
    NoRelease {
        /// The repository.
        repo: String,
    },
    /// The latest release has no archive for this platform.
    NoAsset {
        /// The release's version.
        version: String,
        /// The platform.
        platform: Platform,
    },
    /// The versions cannot be compared and the update was not forced.
    Incomparable {
        /// The latest release's version.
        latest: String,
        /// The running version.
        current: String,
    },
    /// The executable is installed by a package manager or installer, which
    /// should update it instead.
    Managed {
        /// The executable.
        exe: PathBuf,
    },
    /// Some of the binaries were replaced before one could not be. The running
    /// executable, which is replaced last, is still the old one, so the update
    /// can be run again.
    PartlyReplaced {
        /// The binaries which were replaced.
        replaced: Vec<PathBuf>,
        /// Why the next one was not.
        source: Box<Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Client(_) => write!(f, "building the HTTP client"),
            Error::Http { url, .. } => write!(f, "requesting {url}"),
            Error::Json { url, .. } => write!(f, "reading the response from {url}"),
            Error::Io { path, .. } | Error::Zip { path, .. } => write!(f, "{}", path.display()),
            Error::MissingBinary { path, binary } => {
                write!(f, "{}: no {binary} in the archive", path.display())
            }
            Error::MalformedDigest { name, digest } => {
                write!(f, "{name}: malformed digest {digest:?}")
            }
            Error::DigestMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "{name}: the download has the SHA-256 digest {actual}, expected {expected}"
            ),
            Error::UnsupportedPlatform => write!(f, "no prebuilt releases for this platform"),
            Error::NoRelease { repo } => write!(f, "{repo} has no versioned release"),
            Error::NoAsset { version, platform } => {
                write!(
                    f,
                    "the latest release {version} has no archive for {platform}"
                )
            }
            Error::Incomparable { latest, current } => write!(
                f,
                "cannot tell whether {latest} is newer than this build ({current}); force the update to install it anyway"
            ),
            Error::Managed { exe } => write!(
                f,
                "{} is managed by a package manager or installer; update it through that instead",
                exe.display()
            ),
            Error::PartlyReplaced { replaced, .. } => {
                write!(f, "not all binaries were replaced, only ")?;

                for (n, path) in replaced.iter().enumerate() {
                    if n > 0 {
                        write!(f, ", ")?;
                    }

                    write!(f, "{}", path.display())?;
                }

                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Client(source) | Error::Http { source, .. } => Some(source),
            Error::Json { source, .. } => Some(source),
            Error::Io { source, .. } => Some(source),
            Error::Zip { source, .. } => Some(source),
            Error::PartlyReplaced { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A step of [`Pending::install`], sent to a [`Reporter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event<'a> {
    /// The download of the archive started. `total` is its size in bytes when
    /// the server says.
    Downloading {
        /// The app's name.
        name: &'a str,
        /// The version being downloaded.
        version: &'a str,
        /// The size of the archive in bytes, if known.
        total: Option<u64>,
    },
    /// Bytes of the archive received so far. Sent at most about ten times a
    /// second, and once more when the download ends.
    DownloadProgress {
        /// The app's name.
        name: &'a str,
        /// Bytes received so far.
        done: u64,
        /// The size of the archive in bytes, if known.
        total: Option<u64>,
    },
    /// The archive was downloaded.
    Downloaded {
        /// The app's name.
        name: &'a str,
        /// The version downloaded.
        version: &'a str,
    },
    /// The binaries are being extracted from the archive.
    Extracting {
        /// The app's name.
        name: &'a str,
    },
    /// The new binary is being renamed over the executable `exe`. Sent for each
    /// binary replaced, see [`Update::binaries`].
    Replacing {
        /// The executable being replaced.
        exe: &'a Path,
    },
}

type Callback = dyn Fn(&Event<'_>) + Send + Sync;

/// Where [`Event`]s go; [`Reporter::default`] drops them.
#[derive(Clone, Default)]
pub struct Reporter(Option<Arc<Callback>>);

impl Reporter {
    /// A reporter calling `callback` with each event.
    pub fn new(callback: impl Fn(&Event<'_>) + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(callback)))
    }

    /// Send `event` to the callback, if any.
    pub fn emit(&self, event: &Event<'_>) {
        if let Some(callback) = &self.0 {
            callback(event);
        }
    }
}

impl fmt::Debug for Reporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() {
            "Reporter(..)"
        } else {
            "Reporter(silent)"
        })
    }
}

/// How long to wait for a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long to wait for the server to answer, and then for more of the answer.
const TIMEOUT: Duration = Duration::from_secs(60);

/// How often [`Event::DownloadProgress`] is sent at most.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Copy the download of `name` `version` from `from` to `to`, reporting
/// [`Event::Downloading`], throttled [`Event::DownloadProgress`] and
/// [`Event::Downloaded`]. Returns the SHA-256 digest of the bytes copied, in
/// lowercase hex.
fn download(
    reporter: &Reporter,
    name: &str,
    version: &str,
    total: Option<u64>,
    from: &mut impl Read,
    to: &mut impl Write,
) -> io::Result<String> {
    reporter.emit(&Event::Downloading {
        name,
        version,
        total,
    });

    let mut buf = [0u8; 64 * 1024];
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut last = Instant::now();

    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };

        let chunk = buf
            .get(..n)
            .ok_or_else(|| io::Error::other("read more than the buffer holds"))?;
        to.write_all(chunk)?;
        hasher.update(chunk);
        done = done.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));

        if last.elapsed() >= PROGRESS_INTERVAL {
            last = Instant::now();
            reporter.emit(&Event::DownloadProgress { name, done, total });
        }
    }

    to.flush()?;
    reporter.emit(&Event::DownloadProgress { name, done, total });
    reporter.emit(&Event::Downloaded { name, version });
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_owned(),
        source,
    }
}

/// A GitHub token, kept out of `Debug` output.
#[derive(Clone)]
struct Token(String);

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(..)")
    }
}

/// How to update an app from its GitHub releases.
///
/// An app whose `install.sh` installs several binaries, see
/// [`Script::binaries`](crate::Script::binaries), gives the same ones to
/// [`Update::binaries`].
#[derive(Debug, Clone)]
pub struct Update {
    name: String,
    binaries: Vec<String>,
    repo: String,
    current: String,
    tag_prefix: Option<String>,
    force: bool,
    platform: Option<Platform>,
    token: Option<Token>,
    reporter: Reporter,
}

impl Update {
    /// Update `name`, released from the GitHub repository `repo`
    /// (`owner/name`), whose running version is `current`.
    pub fn new(name: &str, repo: &str, current: &str) -> Self {
        Self {
            name: name.to_owned(),
            binaries: Vec::new(),
            repo: repo.to_owned(),
            current: current.to_owned(),
            tag_prefix: None,
            force: false,
            platform: None,
            token: None,
            reporter: Reporter::default(),
        }
    }

    /// The binary in the archive, without `.exe`, when it is not named like
    /// the project.
    ///
    /// This replaces any binaries set with [`Update::binaries`].
    pub fn binary(mut self, binary: &str) -> Self {
        self.binaries = alloc::vec![binary.to_owned()];
        self
    }

    /// The binaries in the archive, without `.exe`, when it holds more than
    /// one. Should be those given to
    /// [`Script::binaries`](crate::Script::binaries).
    ///
    /// The first is the running executable: the update fails when the archive
    /// lacks it. The others are replaced where they exist beside it, and left
    /// as they are when the archive lacks them. One which does not exist is not
    /// added, since the user may have removed it, so a binary which is new in a
    /// release is only installed by running `install.sh` again.
    ///
    /// An empty list updates the binary named after the project. This replaces
    /// any binary set with [`Update::binary`].
    ///
    /// ```
    /// use reinstallme::reinstall::Update;
    ///
    /// let update = Update::new("mediavert", "udoprog/mediavert", "0.1.0")
    ///     .binaries(["mediavert", "bookvert", "audiovert"]);
    /// ```
    pub fn binaries<I>(mut self, binaries: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.binaries = binaries.into_iter().map(Into::into).collect();
        self
    }

    /// The name release tags may be prefixed with, as in `<prefix>-0.1.4`,
    /// when it is not `name`.
    pub fn tag_prefix(mut self, prefix: &str) -> Self {
        self.tag_prefix = Some(prefix.to_owned());
        self
    }

    /// Install the latest release even if it is not newer than the running
    /// version, or the versions cannot be compared.
    pub fn force(mut self, force: bool) -> Self {
        self.force = force;
        self
    }

    /// Install the archive of another platform than the current one.
    pub fn platform(mut self, platform: Platform) -> Self {
        self.platform = Some(platform);
        self
    }

    /// A GitHub token to look up releases with, for the higher rate limit of
    /// an account.
    ///
    /// It is only sent to the GitHub API, never with the download, so it does
    /// not give access to the archives of a private repository. If GitHub
    /// rejects it as expired or revoked, the lookup is repeated without it.
    pub fn token(mut self, token: &str) -> Self {
        self.token = Some(Token(token.to_owned()));
        self
    }

    /// Where [`Pending::install`] reports its progress; silent by default.
    pub fn reporter(mut self, reporter: Reporter) -> Self {
        self.reporter = reporter;
        self
    }

    /// Look up the newest release and whether it should be installed.
    ///
    /// Refuses to replace an executable a package manager or installer owns:
    /// under `/usr` (but not `/usr/local`) on Unix, under `Program Files` on
    /// Windows.
    ///
    /// Fails if GitHub does not answer, or takes more than a minute to send the
    /// list of releases.
    pub fn check(&self) -> Result<Check, Error> {
        self.check_with(&Real)
    }

    /// Like [`Update::check`], but look up the running executable in `fs`,
    /// which must have something at the path of [`std::env::current_exe`].
    pub fn check_with<F>(&self, fs: &F) -> Result<Check, Error>
    where
        F: Filesystem,
    {
        let exe = std::env::current_exe()
            .and_then(|exe| fs.canonicalize(&exe))
            .map_err(io_error(Path::new("current executable")))?;

        if is_managed(fs, &exe) {
            return Err(Error::Managed { exe });
        }

        let platform = self
            .platform
            .or_else(Platform::current)
            .ok_or(Error::UnsupportedPlatform)?;

        let client = self.client(TIMEOUT)?;

        let releases = self.releases(&client, |request| client.execute(request))?;

        let prefix = self.tag_prefix.as_deref().unwrap_or(&self.name);
        let release = latest(&releases, prefix).ok_or_else(|| Error::NoRelease {
            repo: self.repo.clone(),
        })?;
        let latest = release.version(prefix);

        if !self.force {
            match is_newer(latest, &self.current) {
                Some(true) => {}
                Some(false) => {
                    return Ok(Check::UpToDate {
                        current: self.current.clone(),
                        latest: latest.to_owned(),
                    });
                }
                None => {
                    return Err(Error::Incomparable {
                        latest: latest.to_owned(),
                        current: self.current.clone(),
                    });
                }
            }
        }

        let asset = release
            .asset(&self.name, platform)
            .ok_or_else(|| Error::NoAsset {
                version: latest.to_owned(),
                platform,
            })?
            .clone();

        Ok(Check::Available(Pending {
            client,
            name: self.name.clone(),
            binaries: self.file_names(),
            current: self.current.clone(),
            latest: latest.to_owned(),
            asset,
            exe,
            reporter: self.reporter.clone(),
        }))
    }

    /// The file names of the binaries, the running executable's first.
    fn file_names(&self) -> Vec<String> {
        let names = match self.binaries.as_slice() {
            [] => core::slice::from_ref(&self.name),
            names => names,
        };

        names.iter().map(|n| format!("{n}{EXE_SUFFIX}")).collect()
    }

    /// The blocking client applies `timeout` until the headers arrive, and then
    /// anew to each read of the body, so that a stalled download fails and a
    /// slow one does not. Set on a request it would limit the whole transfer.
    fn client(&self, timeout: Duration) -> Result<Client, Error> {
        Client::builder()
            .user_agent(format!("{}/{}", self.name, self.current))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(timeout)
            .build()
            .map_err(Error::Client)
    }

    /// Ask the GitHub API for the releases, making requests with `send`.
    fn releases(
        &self,
        client: &Client,
        mut send: impl FnMut(Request) -> reqwest::Result<Response>,
    ) -> Result<Vec<Release>, Error> {
        let url = format!(
            "https://api.github.com/repos/{}/releases?per_page=100",
            self.repo
        );
        let http_error = |source| Error::Http {
            url: url.clone(),
            source,
        };

        let mut response = request(client, &url, self.token.as_ref())
            .and_then(&mut send)
            .map_err(http_error)?;

        if self.token.is_some() && response.status() == StatusCode::UNAUTHORIZED {
            response = request(client, &url, None)
                .and_then(&mut send)
                .map_err(http_error)?;
        }

        let body = response
            .error_for_status()
            .and_then(|r| r.bytes())
            .map_err(http_error)?;
        serde_json::from_slice(&body).map_err(|source| Error::Json { url, source })
    }
}

/// What [`Update::check`] found.
#[derive(Debug)]
pub enum Check {
    /// The running version is the latest.
    UpToDate {
        /// The running version.
        current: String,
        /// The latest release's version.
        latest: String,
    },
    /// A release to install.
    Available(Pending),
}

/// A release ready to be installed over the running executable.
#[derive(Debug)]
pub struct Pending {
    client: Client,
    name: String,
    binaries: Vec<String>,
    current: String,
    latest: String,
    asset: Asset,
    exe: PathBuf,
    reporter: Reporter,
}

impl Pending {
    /// The running version.
    pub fn current(&self) -> &str {
        &self.current
    }

    /// The version to be installed.
    pub fn latest(&self) -> &str {
        &self.latest
    }

    /// The archive to be downloaded.
    pub fn asset(&self) -> &Asset {
        &self.asset
    }

    /// The executable to be replaced.
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Download the archive and replace the running executable, and the others
    /// of [`Update::binaries`] beside it, with the binaries in it. Each step is
    /// reported to the [`Reporter`] given to [`Update::reporter`].
    ///
    /// If GitHub has a SHA-256 digest for the archive and the download does
    /// not match it, if nothing more of it arrives for a minute, or if a binary
    /// cannot be extracted, nothing is replaced. The running executable is
    /// replaced last. If that or one of the others fails after some have been
    /// replaced, the error is [`Error::PartlyReplaced`].
    pub fn install(self) -> Result<(), Error> {
        self.install_with(&Real)
    }

    /// Like [`Pending::install`], but download to and replace the executable
    /// in `fs`, which should be the filesystem given to
    /// [`Update::check_with`].
    pub fn install_with<F>(self, fs: &F) -> Result<(), Error>
    where
        F: Filesystem,
    {
        self.install_from(fs, || self.fetch(|request| self.client.execute(request)))
    }

    /// Request the archive with `send`. Returns its size, if known, and its
    /// contents.
    fn fetch(
        &self,
        send: impl FnOnce(Request) -> reqwest::Result<Response>,
    ) -> Result<(Option<u64>, Response), Error> {
        let url = &self.asset.browser_download_url;
        let response = request(&self.client, url, None)
            .and_then(send)
            .and_then(|r| r.error_for_status())
            .map_err(|source| Error::Http {
                url: url.clone(),
                source,
            })?;
        Ok((response.content_length(), response))
    }

    /// Install the archive which `open` returns the size, if known, and the
    /// contents of.
    fn install_from<F, R>(
        &self,
        fs: &F,
        open: impl FnOnce() -> Result<(Option<u64>, R), Error>,
    ) -> Result<(), Error>
    where
        F: Filesystem,
        R: Read,
    {
        let dir = self.exe.parent().ok_or_else(|| Error::Io {
            path: self.exe.clone(),
            source: io::Error::other("the executable has no directory"),
        })?;

        // Next to the executable, so the new binary is renamed into place on
        // the same filesystem.
        let work = dir.join(format!(".{}-update{}", self.name, std::process::id()));
        _ = fs.remove_dir_all(&work);
        fs.create_dir_all(&work).map_err(io_error(&work))?;

        let result = self.install_in(fs, &work, open);
        _ = fs.remove_dir_all(&work);
        result
    }

    fn install_in<F, R>(
        &self,
        fs: &F,
        work: &Path,
        open: impl FnOnce() -> Result<(Option<u64>, R), Error>,
    ) -> Result<(), Error>
    where
        F: Filesystem,
        R: Read,
    {
        let expected = self.asset.sha256()?;

        let ext = if self.asset.name.ends_with(".zip") {
            "zip"
        } else {
            "tar.gz"
        };

        let archive = work.join(format!("archive.{ext}"));
        let (total, mut contents) = open()?;
        let mut file = fs.create(&archive).map_err(io_error(&archive))?;
        let actual = download(
            &self.reporter,
            &self.name,
            &self.latest,
            total,
            &mut contents,
            &mut file,
        )
        .map_err(io_error(&archive))?;
        drop(file);

        if let Some(expected) = expected
            && !actual.eq_ignore_ascii_case(expected)
        {
            return Err(Error::DigestMismatch {
                name: self.asset.name.clone(),
                expected: expected.to_ascii_lowercase(),
                actual,
            });
        }

        self.reporter.emit(&Event::Extracting { name: &self.name });
        let mut replaced = Vec::new();

        for (new, exe) in self.extract_binaries(fs, &archive, work)? {
            self.reporter.emit(&Event::Replacing { exe: &exe });

            if let Err(error) = replace_with(fs, &new, &exe) {
                if replaced.is_empty() {
                    return Err(error);
                }

                return Err(Error::PartlyReplaced {
                    replaced,
                    source: Box::new(error),
                });
            }

            replaced.push(exe);
        }

        Ok(())
    }

    /// Extract the binaries to be replaced into `work`. Returns the path of
    /// each and of what it replaces.
    ///
    /// The running executable is last. Its version decides whether there is
    /// something to update, so if another cannot be replaced, the next update
    /// tries again.
    fn extract_binaries<F>(
        &self,
        fs: &F,
        archive: &Path,
        work: &Path,
    ) -> Result<Vec<(PathBuf, PathBuf)>, Error>
    where
        F: Filesystem,
    {
        let (binary, others) = self
            .binaries
            .split_first()
            .ok_or_else(|| Error::MissingBinary {
                path: archive.to_owned(),
                binary: self.name.clone(),
            })?;

        let first = work.join(binary);
        extract_with(fs, archive, binary, &first)?;

        let mut files = Vec::new();

        for name in others {
            let new = work.join(name);
            let exe = self.exe.with_file_name(name);

            // Named twice, or what the running executable was renamed to.
            if new == first || exe == self.exe || files.iter().any(|(other, _)| *other == new) {
                continue;
            }

            match fs.canonicalize(&exe) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(io_error(&exe)(error)),
            }

            match extract_with(fs, archive, name, &new) {
                Ok(()) => files.push((new, exe)),
                Err(Error::MissingBinary { .. }) => {}
                Err(error) => return Err(error),
            }
        }

        files.push((first, self.exe.clone()));
        Ok(files)
    }
}

fn request(client: &Client, url: &str, token: Option<&Token>) -> reqwest::Result<Request> {
    let mut request = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json");

    if let Some(Token(token)) = token {
        request = request.bearer_auth(token);
    }

    request.build()
}

fn is_managed<F>(fs: &F, exe: &Path) -> bool
where
    F: Filesystem,
{
    if cfg!(windows) {
        let dirs = ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from);
        return is_below(fs, exe, dirs);
    }

    exe.starts_with("/usr") && !exe.starts_with("/usr/local")
}

/// Whether the canonical path `exe` is in one of `dirs`.
///
/// They are canonicalized too, since on Windows that turns `C:\` into
/// `\\?\C:\`, which is not a prefix of the same path without it.
fn is_below<F>(fs: &F, exe: &Path, dirs: impl IntoIterator<Item = PathBuf>) -> bool
where
    F: Filesystem,
{
    dirs.into_iter()
        .filter(|dir| !dir.as_os_str().is_empty())
        .any(|dir| exe.starts_with(fs.canonicalize(&dir).unwrap_or(dir)))
}

/// Extract `binary` from the root of `archive` to `to`.
///
/// The archive is a zip if its name ends in `.zip`, else a gzipped tarball.
pub fn extract(archive: &Path, binary: &str, to: &Path) -> Result<(), Error> {
    extract_with(&Real, archive, binary, to)
}

/// Like [`extract`], but in `fs`.
pub fn extract_with<F>(fs: &F, archive: &Path, binary: &str, to: &Path) -> Result<(), Error>
where
    F: Filesystem,
{
    let file = fs.open(archive).map_err(io_error(archive))?;
    let missing = || Error::MissingBinary {
        path: archive.to_owned(),
        binary: binary.to_owned(),
    };

    if archive.extension().is_some_and(|e| e == "zip") {
        let zip_error = |source| Error::Zip {
            path: archive.to_owned(),
            source,
        };

        let mut zip = zip::ZipArchive::new(io::BufReader::new(file)).map_err(zip_error)?;

        let mut entry = match zip.by_name(binary) {
            Ok(entry) => entry,
            Err(zip::result::ZipError::FileNotFound) => return Err(missing()),
            Err(error) => return Err(zip_error(error)),
        };

        return write(fs, &mut entry, to);
    }

    let gz = flate2::read::GzDecoder::new(io::BufReader::new(file));
    let mut tar = tar::Archive::new(gz);

    for entry in tar.entries().map_err(io_error(archive))? {
        let mut entry = entry.map_err(io_error(archive))?;

        if !entry.header().entry_type().is_file() {
            continue;
        }

        let path = entry.path().map_err(io_error(archive))?;

        let mut components = path
            .components()
            .filter(|c| !matches!(c, Component::CurDir));

        let is_binary = matches!(
            (components.next(), components.next()),
            (Some(Component::Normal(name)), None) if name == binary
        );

        if is_binary {
            return write(fs, &mut entry, to);
        }
    }

    Err(missing())
}

fn write<F>(fs: &F, from: &mut impl Read, to: &Path) -> Result<(), Error>
where
    F: Filesystem,
{
    let mut out = fs.create(to).map_err(io_error(to))?;
    io::copy(from, &mut out).map_err(io_error(to))?;
    out.flush().map_err(io_error(to))
}

/// Rename `new` over the executable `exe`, making it executable on Unix.
///
/// On Windows, where a running executable cannot be replaced, `exe` is first
/// moved aside to `<name>.old.exe`, and restored if the rename fails.
pub fn replace(new: &Path, exe: &Path) -> Result<(), Error> {
    replace_with(&Real, new, exe)
}

/// Like [`replace`], but in `fs`.
pub fn replace_with<F>(fs: &F, new: &Path, exe: &Path) -> Result<(), Error>
where
    F: Filesystem,
{
    fs.set_executable(new).map_err(io_error(new))?;

    if cfg!(windows) {
        return replace_running(fs, new, exe);
    }

    fs.rename(new, exe).map_err(io_error(exe))
}

/// Replace `exe` by first moving it aside, restoring it on failure.
fn replace_running<F>(fs: &F, new: &Path, exe: &Path) -> Result<(), Error>
where
    F: Filesystem,
{
    let old = exe.with_extension("old.exe");
    _ = fs.remove_file(&old);
    fs.rename(exe, &old).map_err(io_error(exe))?;

    if let Err(error) = fs.rename(new, exe) {
        _ = fs.rename(&old, exe);
        return Err(io_error(exe)(error));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use terrarium09::Memory;

    use super::*;

    fn memory(files: &[(&str, &[u8])]) -> (Memory, terrarium09::Filesystem) {
        let memory = Memory::new();

        for (path, data) in files {
            memory.put(path, data).unwrap();
        }

        let fs = memory.clone().into();
        (memory, fs)
    }

    fn count(fs: &terrarium09::Filesystem, dir: &str) -> usize {
        fs.read_dir(dir).unwrap().count()
    }

    fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut builder = tar::Builder::new(gz);

        for (name, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }

        builder.into_inner().unwrap().finish().unwrap()
    }

    fn pending() -> Pending {
        Pending {
            client: Client::new(),
            name: "trug".into(),
            binaries: alloc::vec!["trug".into()],
            current: "0.1.0".into(),
            latest: "0.2.0".into(),
            asset: Asset {
                name: "trug-0.2.0-x86_64-linux.tar.gz".into(),
                browser_download_url: "https://example.com/trug.tar.gz".into(),
                digest: None,
            },
            exe: "/bin/trug".into(),
            reporter: Reporter::default(),
        }
    }

    fn release(names: &[&str]) -> Release {
        Release {
            tag_name: "v0.2.0".into(),
            draft: false,
            prerelease: false,
            assets: names
                .iter()
                .map(|n| Asset {
                    name: (*n).into(),
                    browser_download_url: format!("https://example.com/{n}"),
                    digest: None,
                })
                .collect(),
        }
    }

    #[test]
    fn compares_semver() {
        let newer = |a, b| is_newer(a, b).unwrap();
        assert!(newer("0.1.1", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn compares_pre_releases() {
        let newer = |a, b| is_newer(a, b).unwrap();
        assert!(newer("1.0.0", "1.0.0-rc.1"));
        assert!(newer("v1.0", "1.0.0-rc.1"));
        assert!(newer("1.0.1-rc.1", "1.0.0"));
        assert!(newer("1.0.0-1", "1.0.0-rc.1"));
        assert!(newer("2026-05-04", "2026-05-04-nightly"));
        assert!(!newer("1.0.0-rc.1", "1.0.0"));
        assert!(!newer("1.0.0-rc.1", "1.0.0-rc.1"));
        assert!(!newer("1.0.0-rc.2", "1.0.0-rc.1"));
        assert!(!newer("0.9.9", "1.0.0-rc.1"));
    }

    #[test]
    fn ignores_builds() {
        let newer = |a, b| is_newer(a, b).unwrap();
        assert!(!newer("0.1.3", "0.1.3+abc"));
        assert!(!newer("0.1.3+abc", "0.1.3"));
        assert!(!newer("0.1.3+1", "0.1.3+0.build-9"));
        assert!(newer("0.1.4", "0.1.3+abc"));
        assert!(newer("0.1.3", "0.1.3-rc.1+abc"));
        assert!(newer("2+abc", "1"));
        assert!(is_newer("+1", "0.1.0").is_none());
    }

    #[test]
    fn compares_dated() {
        let newer = |a, b| is_newer(a, b).unwrap();
        assert!(newer("2026-05-04", "2026-05-03"));
        assert!(newer("2026-05-04", "2026-04-30"));
        assert!(newer("2026-05-04-1", "2026-05-04"));
        assert!(!newer("2026-05-04", "2026-05-04"));
        assert!(!newer("2026-05-04-nightly", "2026-05-04"));
        assert!(newer("2026-05-04", "0.0.8"));
    }

    #[test]
    fn rejects_non_versions() {
        assert!(is_newer("0.1.0", "git-abc1234").is_none());
        assert!(is_newer("nightly", "0.1.0").is_none());
        assert!(is_newer("", "0.1.0").is_none());
    }

    #[test]
    fn strips_tag_prefixes() {
        assert_eq!(tag_version("trug-0.1.4", "trug"), "0.1.4");
        assert_eq!(tag_version("trug-v0.1.4", "trug"), "0.1.4");
        assert_eq!(tag_version("v0.1.4", "trug"), "0.1.4");
        assert_eq!(tag_version("0.1.4", "trug"), "0.1.4");
        assert_eq!(tag_version("trug-2026-05-04", "trug"), "2026-05-04");
        assert_eq!(tag_version("2026-05-04", "trug"), "2026-05-04");
        assert_eq!(
            tag_version("trug-module-0.1.1", "trug"),
            "trug-module-0.1.1"
        );
        assert_eq!(tag_version("trug-module-0.1.1", "trug-module"), "0.1.1");
        assert_eq!(tag_version("trugx-0.1.4", "trug"), "trugx-0.1.4");
        assert!(is_newer(tag_version("trug-0.1.4", "trug"), "0.1.3").unwrap());
    }

    fn releases(tags: &[(&str, bool)]) -> Vec<Release> {
        tags.iter()
            .map(|&(tag, prerelease)| Release {
                tag_name: tag.into(),
                draft: false,
                prerelease,
                assets: Vec::new(),
            })
            .collect()
    }

    fn latest_tag<'a>(releases: &'a [Release], prefix: &str) -> Option<&'a str> {
        latest(releases, prefix).map(|r| r.tag_name.as_str())
    }

    #[test]
    fn picks_the_latest_prefixed_release() {
        let list = releases(&[
            ("trug-module-0.1.1", false),
            ("trug-0.2.0-pre1", true),
            ("trug-0.1.4", false),
            ("nightly", false),
            ("0.1.3", false),
            ("v0.1.2", false),
        ]);

        assert_eq!(latest_tag(&list, "trug"), Some("trug-0.1.4"));
        assert_eq!(latest_tag(&list, "trug-module"), Some("trug-module-0.1.1"));
        assert_eq!(latest_tag(&list, "other"), Some("0.1.3"));

        let list = releases(&[("0.1.5", false), ("trug-0.1.4", false)]);
        assert_eq!(latest_tag(&list, "trug"), Some("trug-0.1.4"));
    }

    #[test]
    fn picks_the_latest_bare_release() {
        let list = releases(&[("0.1.3", false), ("v0.1.4", false), ("0.1.2", false)]);
        assert_eq!(latest_tag(&list, "trug"), Some("v0.1.4"));

        let list = releases(&[("2026-05-04", false), ("2026-05-04-1", false)]);
        assert_eq!(latest_tag(&list, "kick"), Some("2026-05-04-1"));

        let list = releases(&[
            ("0.2.0-rc.1", false),
            ("0.2.0+abc", false),
            ("0.2.0", false),
        ]);
        assert_eq!(latest_tag(&list, "trug"), Some("0.2.0+abc"));

        let mut list = releases(&[("trug-module-0.1.1", false), ("nightly", false)]);
        assert_eq!(latest_tag(&list, "trug"), None);

        list.push(Release {
            draft: true,
            ..releases(&[("trug-0.1.4", false)]).remove(0)
        });
        assert_eq!(latest_tag(&list, "trug"), None);
    }

    #[test]
    fn names_platform_archives() {
        let suffix = |arch, os| Platform::new(arch, os).archive_suffix();
        assert_eq!(suffix(Arch::X86_64, Os::Linux), "-x86_64-linux.tar.gz");
        assert_eq!(suffix(Arch::Aarch64, Os::Macos), "-aarch64-macos.tar.gz");
        assert_eq!(suffix(Arch::X86_64, Os::Windows), "-x86_64-windows.zip");
    }

    #[test]
    fn selects_the_platform_asset() {
        let release = release(&[
            "trug-0.2.0-x86_64-linux.tar.gz",
            "trug-0.2.0-aarch64-macos.tar.gz",
            "trug-0.2.0-x86_64-windows.zip",
            "trugx-0.2.0-aarch64-linux.tar.gz",
            "trug-0.2.0-1.fc45.x86_64.rpm",
            "checksums.txt",
        ]);

        let name = |arch, os| {
            release
                .asset("trug", Platform::new(arch, os))
                .map(|a| a.name.as_str())
        };

        assert_eq!(release.version("trug"), "0.2.0");
        assert_eq!(
            name(Arch::X86_64, Os::Linux),
            Some("trug-0.2.0-x86_64-linux.tar.gz")
        );
        assert_eq!(
            name(Arch::Aarch64, Os::Macos),
            Some("trug-0.2.0-aarch64-macos.tar.gz")
        );
        assert_eq!(
            name(Arch::X86_64, Os::Windows),
            Some("trug-0.2.0-x86_64-windows.zip")
        );
        assert_eq!(name(Arch::Aarch64, Os::Linux), None);
        assert_eq!(name(Arch::X86_64, Os::Macos), None);
    }

    #[test]
    fn parses_the_releases_api() {
        let json = br#"[{"tag_name":"2026-05-04","assets":[{"name":"wolo-2026-05-04-x86_64-linux.tar.gz","browser_download_url":"https://example.com/a","size":1}],"draft":false,"prerelease":false}]"#;
        let releases: Vec<Release> = serde_json::from_slice(json).unwrap();
        let release = latest(&releases, "wolo").unwrap();
        assert_eq!(release.version("wolo"), "2026-05-04");
        assert!(
            release
                .asset("wolo", Platform::new(Arch::X86_64, Os::Linux))
                .is_some()
        );
    }

    #[test]
    fn parses_asset_digests() {
        let digest = |field: &str| {
            let json =
                format!(r#"{{"name":"a","browser_download_url":"https://example.com/a"{field}}}"#);
            serde_json::from_str::<Asset>(&json).unwrap().digest
        };

        assert_eq!(
            digest(r#","digest":"sha256:abc""#).as_deref(),
            Some("sha256:abc")
        );
        assert_eq!(digest(r#","digest":null"#), None);
        assert_eq!(digest(""), None);
    }

    fn sha256(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn respond(status: u16, body: impl Into<Vec<u8>>) -> reqwest::Result<Response> {
        let response = http::Response::builder()
            .status(status)
            .body(body.into())
            .unwrap();
        Ok(response.into())
    }

    fn authorization(request: &Request) -> Option<String> {
        let value = request.headers().get(reqwest::header::AUTHORIZATION)?;
        Some(value.to_str().unwrap().to_owned())
    }

    /// Look up releases, answering with each of `statuses` in turn. Returns
    /// the result and the `Authorization` of each request.
    fn look_up(
        update: &Update,
        statuses: &[u16],
    ) -> (Result<Vec<Release>, Error>, Vec<Option<String>>) {
        let mut seen = Vec::new();

        let result = update.releases(&Client::new(), |request| {
            assert_eq!(request.url().host_str(), Some("api.github.com"));
            let status = statuses[seen.len()];
            seen.push(authorization(&request));
            respond(status, r#"[{"tag_name":"v0.2.0"}]"#)
        });

        (result, seen)
    }

    #[test]
    fn sends_the_token_to_the_api() {
        let update = Update::new("trug", "udoprog/trug", "0.1.0");
        let (result, seen) = look_up(&update, &[200]);
        assert_eq!(result.unwrap().len(), 1);
        assert_eq!(seen, [None]);

        let (result, seen) = look_up(&update.token("s3cret"), &[200]);
        assert_eq!(result.unwrap().len(), 1);
        assert_eq!(seen, [Some("Bearer s3cret".to_owned())]);
    }

    #[test]
    fn retries_without_a_rejected_token() {
        let update = Update::new("trug", "udoprog/trug", "0.1.0");
        let (result, seen) = look_up(&update, &[401]);
        assert!(matches!(result, Err(Error::Http { .. })));
        assert_eq!(seen, [None]);

        let update = update.token("s3cret");
        let bearer = Some("Bearer s3cret".to_owned());

        let (result, seen) = look_up(&update, &[401, 200]);
        assert_eq!(result.unwrap().len(), 1);
        assert_eq!(seen, [bearer.clone(), None]);

        let (result, seen) = look_up(&update, &[401, 401]);
        assert!(matches!(result, Err(Error::Http { .. })));
        assert_eq!(seen, [bearer.clone(), None]);

        let (result, seen) = look_up(&update, &[403]);
        assert!(matches!(result, Err(Error::Http { .. })));
        assert_eq!(seen, [bearer]);
    }

    #[test]
    fn hides_the_token() {
        let update = Update::new("trug", "udoprog/trug", "0.1.0").token("s3cret");
        let debug = format!("{update:?}");
        assert!(debug.contains("Token(..)"), "{debug}");
        assert!(!debug.contains("s3cret"), "{debug}");

        // One a header cannot hold, so the request cannot be built.
        let invalid = update.clone().token("s3cret\n");

        for (update, statuses) in [(&update, &[403][..]), (&invalid, &[][..])] {
            let error = look_up(update, statuses).0.unwrap_err();
            let shown = format!("{error} {error:?}");
            assert!(!shown.contains("s3cret"), "{shown}");
        }
    }

    /// Install `archive` with the given digest over an executable containing
    /// `old`. Returns the result, what the executable then contains and
    /// whether the archive was requested.
    fn install(archive: &[u8], digest: Option<&str>) -> (Result<(), Error>, Vec<u8>, bool) {
        let (_, fs) = memory(&[("/bin/trug", b"old")]);
        let mut pending = pending();
        pending.asset.digest = digest.map(ToOwned::to_owned);

        let mut requested = false;
        let result = pending.install_from(&fs, || {
            pending.fetch(|request| {
                requested = true;
                assert_eq!(request.url().as_str(), "https://example.com/trug.tar.gz");
                assert_eq!(authorization(&request), None);
                respond(200, archive)
            })
        });

        let files = if cfg!(windows) && result.is_ok() {
            2
        } else {
            1
        };
        assert_eq!(count(&fs, "/bin"), files, "leftover files");
        (result, fs.read("/bin/trug").unwrap(), requested)
    }

    #[test]
    fn installs_unless_the_digest_differs() {
        let archive = tar_gz(&[("trug", b"new")]);
        let hex = sha256(&archive);

        for digest in [
            Some(format!("sha256:{hex}")),
            Some(format!("sha256:{}", hex.to_uppercase())),
            None,
            Some("sha512:abc".to_owned()),
            Some("unknown".to_owned()),
        ] {
            let (result, installed, _) = install(&archive, digest.as_deref());
            result.unwrap();
            assert_eq!(installed, b"new", "{digest:?}");
        }
    }

    #[test]
    fn refuses_a_download_with_another_digest() {
        let archive = tar_gz(&[("trug", b"new")]);
        let other = sha256(b"other");
        let digest = format!("sha256:{other}");
        let (result, installed, _) = install(&archive, Some(&digest));

        match result.unwrap_err() {
            Error::DigestMismatch {
                name,
                expected,
                actual,
            } => {
                assert_eq!(name, "trug-0.2.0-x86_64-linux.tar.gz");
                assert_eq!(expected, other);
                assert_eq!(actual, sha256(&archive));
            }
            error => panic!("{error}"),
        }

        assert_eq!(installed, b"old");
    }

    #[test]
    fn refuses_a_malformed_digest() {
        let archive = tar_gz(&[("trug", b"new")]);
        let hex = sha256(&archive);
        let short = hex.get(1..).unwrap();

        for digest in [
            "sha256:".to_owned(),
            format!("sha256:{short}"),
            format!("sha256:{hex}0"),
            format!("sha256: {short}"),
            format!("sha256:{}", "g".repeat(64)),
        ] {
            let (result, installed, requested) = install(&archive, Some(&digest));
            let error = result.unwrap_err();
            assert!(matches!(error, Error::MalformedDigest { .. }), "{error}");
            assert_eq!(installed, b"old");
            assert!(!requested);
        }
    }

    #[test]
    fn detects_managed_installs() {
        if cfg!(windows) {
            return;
        }

        let (_, fs) = memory(&[]);
        let managed = |exe| is_managed(&fs, Path::new(exe));
        assert!(managed("/usr/bin/wolo"));
        assert!(managed("/usr/sbin/wolo"));
        assert!(!managed("/usr/local/bin/wolo"));
        assert!(!managed("/home/me/.local/bin/wolo"));
        assert!(!managed("/usrx/bin/wolo"));
    }

    #[test]
    fn finds_directories_by_their_canonical_path() {
        let (_, fs) = memory(&[("/real/wolo/wolo", b"")]);
        fs.symlink("/real", "/programs").unwrap();

        let exe = fs.canonicalize("/programs/wolo/wolo").unwrap();
        let below = |dirs: &[&str]| is_below(&fs, &exe, dirs.iter().map(PathBuf::from));
        assert!(below(&["/programs"]));
        assert!(below(&["/missing", "/programs"]));
        assert!(!below(&["/missing", ""]));
        assert!(!below(&[]));

        // One which is not there is compared as it is.
        let dirs = [PathBuf::from("/missing")];
        assert!(is_below(&fs, Path::new("/missing/wolo"), dirs));
    }

    #[cfg(windows)]
    #[test]
    fn detects_installs_under_program_files() {
        let dir = std::env::var_os("ProgramFiles").unwrap();
        let dir = Real.canonicalize(Path::new(&dir)).unwrap();
        assert!(is_managed(&Real, &dir.join("wolo").join("wolo.exe")));

        let exe = std::env::current_exe().unwrap();
        assert!(!is_managed(&Real, &Real.canonicalize(&exe).unwrap()));
    }

    /// Request a file of ten bytes from a server which sends `sent` of them,
    /// one each `pause`, and then goes quiet. Returns how many arrived before
    /// `timeout` ended it, if it did.
    fn stall(sent: usize, pause: Duration, timeout: Duration) -> Result<usize, usize> {
        use std::net::TcpListener;
        use std::sync::mpsc;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (done, finished) = mpsc::channel::<()>();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            _ = stream.read(&mut [0; 1024]).unwrap();

            if sent > 0 {
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n")
                    .unwrap();
            }

            for _ in 0..sent {
                std::thread::sleep(pause);
                stream.write_all(b"x").unwrap();
            }

            // Keeps the connection open until the client is through.
            _ = finished.recv();
        });

        let update = Update::new("trug", "udoprog/trug", "0.1.0");
        let client = update.client(timeout).unwrap();
        let mut body = Vec::new();

        let result = client
            .get(url)
            .send()
            .map_err(io::Error::other)
            .and_then(|mut response| response.read_to_end(&mut body));

        drop(done);
        server.join().unwrap();
        result.map_err(|_| body.len())
    }

    #[test]
    fn only_a_stalled_request_times_out() {
        let timeout = Duration::from_millis(500);
        assert_eq!(stall(0, Duration::ZERO, timeout), Err(0));
        assert_eq!(stall(3, Duration::ZERO, timeout), Err(3));

        // Takes twice the timeout in all.
        assert_eq!(stall(10, Duration::from_millis(100), timeout), Ok(10));
    }

    #[test]
    fn extracts_from_tar_gz() {
        let data = tar_gz(&[
            ("README.md", b"readme"),
            ("sub/trug", b"nested"),
            ("./trug", b"binary"),
        ]);
        let (_, fs) = memory(&[("/archive.tar.gz", &data)]);
        let archive = Path::new("/archive.tar.gz");

        extract_with(&fs, archive, "trug", Path::new("/out")).unwrap();
        assert_eq!(fs.read("/out").unwrap(), b"binary");

        let error = extract_with(&fs, archive, "trug.exe", Path::new("/missing")).unwrap_err();
        assert!(matches!(error, Error::MissingBinary { .. }), "{error}");
        assert!(!fs.exists("/missing"));
    }

    #[test]
    fn extracts_from_zip() {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("README.md", options).unwrap();
        zip.write_all(b"readme").unwrap();
        zip.start_file("trug.exe", options).unwrap();
        zip.write_all(b"exe").unwrap();
        let data = zip.finish().unwrap().into_inner();

        let (_, fs) = memory(&[("/archive.zip", &data)]);
        let archive = Path::new("/archive.zip");

        extract_with(&fs, archive, "trug.exe", Path::new("/out")).unwrap();
        assert_eq!(fs.read("/out").unwrap(), b"exe");

        let error = extract_with(&fs, archive, "trug", Path::new("/missing")).unwrap_err();
        assert!(matches!(error, Error::MissingBinary { .. }), "{error}");
        assert!(!fs.exists("/missing"));
    }

    #[test]
    fn download_reports_progress_in_order() {
        use std::sync::Mutex;

        #[derive(Debug, PartialEq)]
        enum Seen {
            Downloading(String, String, Option<u64>),
            Progress(u64, Option<u64>),
            Downloaded(String, String),
        }

        let seen = Arc::new(Mutex::new(Vec::new()));
        let reporter = Reporter::new({
            let seen = seen.clone();
            move |event| {
                let event = match *event {
                    Event::Downloading {
                        name,
                        version,
                        total,
                    } => Seen::Downloading(name.into(), version.into(), total),
                    Event::DownloadProgress { done, total, .. } => Seen::Progress(done, total),
                    Event::Downloaded { name, version } => {
                        Seen::Downloaded(name.into(), version.into())
                    }
                    _ => return,
                };
                seen.lock().unwrap().push(event);
            }
        });

        let data = alloc::vec![7u8; 200 * 1024];
        let mut out = Vec::new();
        let digest = download(
            &reporter,
            "trug",
            "0.2.0",
            Some(200 * 1024),
            &mut &data[..],
            &mut out,
        )
        .unwrap();

        assert_eq!(digest, sha256(&data));
        assert_eq!(out, data);

        let seen = seen.lock().unwrap();
        assert_eq!(
            seen.first(),
            Some(&Seen::Downloading(
                "trug".into(),
                "0.2.0".into(),
                Some(200 * 1024)
            ))
        );
        assert_eq!(
            seen.last(),
            Some(&Seen::Downloaded("trug".into(), "0.2.0".into()))
        );
        assert_eq!(
            seen.get(seen.len() - 2),
            Some(&Seen::Progress(200 * 1024, Some(200 * 1024)))
        );
        assert!(
            seen[1..seen.len() - 1]
                .iter()
                .all(|e| matches!(e, Seen::Progress(..)))
        );
    }

    #[test]
    fn silent_reporter_debug() {
        assert_eq!(format!("{:?}", Reporter::default()), "Reporter(silent)");
        assert_eq!(format!("{:?}", Reporter::new(|_| {})), "Reporter(..)");
    }

    #[test]
    fn replaces_the_executable() {
        let (_, fs) = memory(&[("/bin/trug", b"old"), ("/bin/new", b"new")]);

        replace_with(&fs, Path::new("/bin/new"), Path::new("/bin/trug")).unwrap();
        assert_eq!(fs.read("/bin/trug").unwrap(), b"new");
        assert!(!fs.exists("/bin/new"));

        #[cfg(unix)]
        {
            use terrarium09::unix::MetadataExt;
            assert_eq!(fs.metadata("/bin/trug").unwrap().mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn moves_a_running_executable_aside() {
        let (_, fs) = memory(&[
            ("/bin/trug.exe", b"old"),
            ("/bin/trug.old.exe", b"older"),
            ("/bin/new", b"new"),
        ]);

        replace_running(&fs, Path::new("/bin/new"), Path::new("/bin/trug.exe")).unwrap();
        assert_eq!(fs.read("/bin/trug.exe").unwrap(), b"new");
        assert_eq!(fs.read("/bin/trug.old.exe").unwrap(), b"old");
        assert!(!fs.exists("/bin/new"));
    }

    #[test]
    fn restores_a_running_executable() {
        let (_, fs) = memory(&[("/bin/trug.exe", b"old")]);

        let error =
            replace_running(&fs, Path::new("/bin/new"), Path::new("/bin/trug.exe")).unwrap_err();
        assert!(matches!(error, Error::Io { .. }), "{error}");
        assert_eq!(fs.read("/bin/trug.exe").unwrap(), b"old");
        assert!(!fs.exists("/bin/trug.old.exe"));
    }

    #[test]
    fn installs_an_archive() {
        let (_, fs) = memory(&[("/bin/trug", b"old")]);
        let data = tar_gz(&[("trug", b"new")]);

        pending()
            .install_from(&fs, || Ok((None, &data[..])))
            .unwrap();
        assert_eq!(fs.read("/bin/trug").unwrap(), b"new");
        assert_eq!(
            count(&fs, "/bin"),
            if cfg!(windows) { 2 } else { 1 },
            "leftover files"
        );
    }

    #[test]
    fn failed_installs_keep_the_executable() {
        let good = tar_gz(&[("trug", b"new")]);
        let other = tar_gz(&[("other", b"new")]);

        // The archive has no such binary, is damaged, or cannot be downloaded.
        for data in [Some(&other[..]), Some(&good[..good.len() / 2]), None] {
            let (_, fs) = memory(&[("/bin/trug", b"old")]);

            let result = pending().install_from(&fs, || {
                let data = data.ok_or(Error::UnsupportedPlatform)?;
                Ok((None, data))
            });

            assert!(result.is_err());
            assert_eq!(fs.read("/bin/trug").unwrap(), b"old");
            assert_eq!(count(&fs, "/bin"), 1, "leftover files");
        }
    }

    #[test]
    fn names_the_binaries() {
        let update = || Update::new("trug", "udoprog/trug", "0.1.0");
        let names = |update: Update| update.file_names();
        let exe = |name: &str| format!("{name}{EXE_SUFFIX}");

        assert_eq!(names(update()), [exe("trug")]);
        assert_eq!(names(update().binary("qc")), [exe("qc")]);
        assert_eq!(
            names(update().binaries(["qc", "qd"])),
            [exe("qc"), exe("qd")]
        );
        assert_eq!(names(update().binaries::<[&str; 0]>([])), [exe("trug")]);

        // The last of `binary` and `binaries` wins.
        assert_eq!(
            names(update().binaries(["qc", "qd"]).binary("a")),
            [exe("a")]
        );
        assert_eq!(names(update().binary("a").binaries(["qc"])), [exe("qc")]);
    }

    /// A `pending` which also updates `others`.
    fn pending_with(others: &[&str]) -> Pending {
        let mut pending = pending();
        pending
            .binaries
            .extend(others.iter().map(|&name| name.into()));
        pending
    }

    #[test]
    fn installs_the_other_binaries() {
        use std::sync::Mutex;

        let (_, fs) = memory(&[
            ("/bin/trug", b"old trug"),
            ("/bin/trugctl", b"old trugctl"),
            ("/bin/gone", b"old gone"),
            ("/bin/unnamed", b"old unnamed"),
        ]);
        let data = tar_gz(&[
            ("trug", b"new trug"),
            ("trugctl", b"new trugctl"),
            ("removed", b"new removed"),
            ("unnamed", b"new unnamed"),
        ]);

        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut pending = pending_with(&["trugctl", "gone", "removed", "trugctl", "trug"]);
        pending.reporter = Reporter::new({
            let seen = seen.clone();
            move |event| {
                if let Event::Replacing { exe } = event {
                    seen.lock().unwrap().push(exe.to_path_buf());
                }
            }
        });

        pending.install_from(&fs, || Ok((None, &data[..]))).unwrap();

        assert_eq!(fs.read("/bin/trug").unwrap(), b"new trug");
        assert_eq!(fs.read("/bin/trugctl").unwrap(), b"new trugctl");
        assert_eq!(fs.read("/bin/gone").unwrap(), b"old gone");
        assert_eq!(fs.read("/bin/unnamed").unwrap(), b"old unnamed");
        assert!(!fs.exists("/bin/removed"));
        assert_eq!(
            *seen.lock().unwrap(),
            [Path::new("/bin/trugctl"), Path::new("/bin/trug")]
        );
    }

    #[test]
    fn updates_a_renamed_executable() {
        let (_, fs) = memory(&[("/bin/trugctl", b"old"), ("/bin/trug", b"other")]);
        let data = tar_gz(&[("trug", b"new trug"), ("trugctl", b"new trugctl")]);

        // The running executable is `trug`, whatever its file is called.
        let mut pending = pending_with(&["trugctl"]);
        pending.exe = "/bin/trugctl".into();
        pending.install_from(&fs, || Ok((None, &data[..]))).unwrap();
        assert_eq!(fs.read("/bin/trugctl").unwrap(), b"new trug");
        assert_eq!(fs.read("/bin/trug").unwrap(), b"other");
    }

    #[test]
    fn broken_archives_keep_all_binaries() {
        let good = tar_gz(&[("trugctl", b"new"), ("trug", b"new")]);
        let lacking = tar_gz(&[("trugctl", b"new")]);

        for data in [&lacking[..], &good[..good.len() / 2]] {
            let (_, fs) = memory(&[("/bin/trug", b"old"), ("/bin/trugctl", b"old")]);
            let result = pending_with(&["trugctl"]).install_from(&fs, || Ok((None, data)));

            assert!(result.is_err());
            assert_eq!(fs.read("/bin/trug").unwrap(), b"old");
            assert_eq!(fs.read("/bin/trugctl").unwrap(), b"old");
            assert_eq!(count(&fs, "/bin"), 2, "leftover files");
        }
    }

    #[test]
    fn says_which_binaries_were_replaced() {
        let paths = ["/bin/a", "/bin/b", "/bin/trug"];
        let data = tar_gz(&[("trug", b"new"), ("a", b"new"), ("b", b"new")]);
        let mut partly = Vec::new();

        // Fail each operation in turn until an install gets by without one.
        for after in 0..1000 {
            let (memory, fs) = memory(&paths.map(|path| (path, &b"old"[..])));
            assert!(!memory.fail(after, 1));
            let result = pending_with(&["a", "b"]).install_from(&fs, || Ok((None, &data[..])));
            let failed = memory.fail(0, 0);

            let new = paths
                .iter()
                .map(PathBuf::from)
                .filter(|path| fs.read(path).unwrap() == b"new")
                .collect::<Vec<_>>();

            match result {
                Ok(()) => assert_eq!(new.len(), 3, "after {after}"),
                Err(Error::PartlyReplaced { replaced, source }) => {
                    assert_eq!(new, replaced, "after {after}");
                    assert!(matches!(*source, Error::Io { .. }), "{source}");
                    partly.push(replaced.len());
                }
                Err(_) => assert!(new.is_empty(), "after {after}"),
            }

            if !failed {
                partly.dedup();
                assert_eq!(partly, [1, 2]);
                return;
            }
        }

        panic!("every install failed");
    }

    #[test]
    fn filesystem_errors_keep_the_executable() {
        let data = tar_gz(&[("trug", b"new")]);
        let mut failures = 0;

        // Fail each operation in turn until an install gets by without one.
        for after in 0..1000 {
            let (memory, fs) = memory(&[("/bin/trug", b"old")]);
            assert!(!memory.fail(after, 1));
            let result = pending().install_from(&fs, || Ok((None, &data[..])));
            let failed = memory.fail(0, 0);

            let expected: &[u8] = if result.is_ok() { b"new" } else { b"old" };
            assert_eq!(fs.read("/bin/trug").unwrap(), expected, "after {after}");

            if !failed {
                assert!(result.is_ok());
                assert!(failures > 0);
                return;
            }

            if result.is_err() {
                failures += 1;
            }
        }

        panic!("every install failed");
    }
}
