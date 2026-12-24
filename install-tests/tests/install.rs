//! Runs the rendered `install.sh` with `sh`, offline and in a directory of its
//! own.

#![cfg(unix)]

use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use reinstallme::{Arch, Os, Platform, Script, Windows};

/// The programs the script finds, beside `curl` or `wget`.
const TOOLS: &[&str] = &[
    "awk", "chmod", "cp", "grep", "gzip", "head", "kill", "mkdir", "mktemp", "mv", "rm", "sed",
    "tar", "uname",
];

fn platform() -> Platform {
    let arch = if cfg!(target_arch = "aarch64") {
        Arch::Aarch64
    } else {
        Arch::X86_64
    };

    let os = if cfg!(target_os = "macos") {
        Os::Macos
    } else {
        Os::Linux
    };

    Platform::new(arch, os)
}

fn other_platform() -> Platform {
    let arch = match platform().arch {
        Arch::Aarch64 => Arch::X86_64,
        _ => Arch::Aarch64,
    };

    Platform::new(arch, platform().os)
}

fn find(program: &str) -> PathBuf {
    let path = env::var_os("PATH").unwrap();

    env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("{program} is not on PATH"))
}

fn trug() -> Script {
    Script::new("trug", "udoprog/trug").platform(platform())
}

fn mediavert() -> Script {
    Script::new("mediavert", "udoprog/mediavert")
        .binaries(["mediavert", "bookvert", "audiovert"])
        .platform(platform())
}

/// The name of an archive for this platform.
fn archive(stem: &str) -> String {
    format!("{stem}-{}.tar.gz", platform())
}

fn tar_gz(files: &[(&str, &str)]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(gz);

    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        // Written as it is, since `set_path` drops a leading `./`.
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        builder.append(&header, data.as_bytes()).unwrap();
    }

    builder.into_inner().unwrap().finish().unwrap()
}

struct Release {
    tag: String,
    prerelease: bool,
    assets: Vec<(String, Vec<u8>)>,
}

impl Release {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.into(),
            prerelease: false,
            assets: Vec::new(),
        }
    }

    /// Release `trug` for this platform, holding the tag.
    fn trug(tag: &str) -> Self {
        Self::new(tag).asset(&archive("trug-0"), &[("trug", tag)])
    }

    fn prerelease(mut self) -> Self {
        self.prerelease = true;
        self
    }

    fn asset(mut self, name: &str, files: &[(&str, &str)]) -> Self {
        self.assets.push((name.into(), tar_gz(files)));
        self
    }

    /// Laid out as the API does for `curl`.
    fn json(&self, repo: &str) -> String {
        let Self {
            tag, prerelease, ..
        } = self;

        let assets = self
            .assets
            .iter()
            .map(|(name, _)| {
                format!(
                    r#"{{
        "name": "{name}",
        "browser_download_url": "https://github.com/{repo}/releases/download/{tag}/{name}"
      }}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",\n      ");

        format!(
            r#"{{
    "url": "https://api.github.com/repos/{repo}/releases/1",
    "tag_name": "{tag}",
    "target_commitish": "main",
    "name": "{tag}",
    "draft": false,
    "prerelease": {prerelease},
    "assets": [
      {assets}
    ],
    "body": "Not \"tag_name\": \"{tag}9\", \"prerelease\": false"
  }}"#
        )
    }
}

struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Outcome {
    #[track_caller]
    fn succeeded(&self) {
        assert_eq!(self.code, Some(0), "{}{}", self.stdout, self.stderr);
        assert_eq!(self.stderr, "");
    }

    #[track_caller]
    fn failed(&self, message: &str) {
        assert_eq!(self.code, Some(1), "{}{}", self.stdout, self.stderr);
        assert!(self.stderr.contains(message), "{}", self.stderr);
        assert!(!self.stdout.contains("installed"), "{}", self.stdout);
    }
}

/// A machine to install on, and the releases it can reach.
struct Machine {
    root: PathBuf,
    env: Vec<(&'static str, String)>,
}

impl Machine {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("install-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&root);

        for dir in ["path", "web", "home", "tmp"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }

        for tool in TOOLS {
            symlink(find(tool), root.join("path").join(tool)).unwrap();
        }

        let machine = Self {
            root,
            env: Vec::new(),
        };
        machine.stand_in("curl");
        machine
    }

    /// Have the script run the stand-in for `program`.
    fn stand_in(&self, program: &str) {
        let path = self.root.join("path").join(program);
        _ = fs::remove_file(&path);
        symlink(env!("CARGO_BIN_EXE_stand-in"), path).unwrap();
    }

    fn remove_tool(&self, program: &str) {
        fs::remove_file(self.root.join("path").join(program)).unwrap();
    }

    fn env(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.env.push((name, value.into()));
        self
    }

    fn release(self, repo: &str, releases: &[Release]) -> Self {
        let api = self.root.join("web/api.github.com/repos").join(repo);
        fs::create_dir_all(api.join("releases/tags")).unwrap();

        let list = releases
            .iter()
            .map(|release| release.json(repo))
            .collect::<Vec<_>>();
        let list = format!("[\n  {}\n]\n", list.join(",\n  "));
        fs::write(api.join("releases?per_page=100"), list).unwrap();

        for release in releases {
            let tag = api.join("releases/tags").join(&release.tag);
            fs::write(tag, release.json(repo)).unwrap();

            for (name, data) in &release.assets {
                let path = self.download(repo, &release.tag, name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, data).unwrap();
            }
        }

        self
    }

    /// The file answering for a release's archive.
    fn download(&self, repo: &str, tag: &str, name: &str) -> PathBuf {
        let path = format!("web/github.com/{repo}/releases/download/{tag}/{name}");
        self.root.join(path)
    }

    /// The file answering with the list of releases.
    #[cfg(feature = "reinstall")]
    fn list(&self, repo: &str) -> PathBuf {
        let path = format!("web/api.github.com/repos/{repo}/releases?per_page=100");
        self.root.join(path)
    }

    fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("web/requests"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// The directory installed into by default.
    fn dir(&self) -> PathBuf {
        self.root.join("home/.local/bin")
    }

    /// Put a binary there, as an earlier install would.
    fn installed(self, binary: &str, data: &str) -> Self {
        fs::create_dir_all(self.dir()).unwrap();
        fs::write(self.dir().join(binary), data).unwrap();
        self
    }

    /// The names and contents of what is in the directory installed into.
    fn binaries(&self) -> Vec<(String, String)> {
        binaries(&self.dir())
    }

    /// Run a script the way `curl ... | sh` does.
    fn run(&self, script: &str) -> Outcome {
        let mut child = Command::new(find("sh"))
            .env_clear()
            .env("PATH", self.root.join("path"))
            .env("HOME", self.root.join("home"))
            .env("TMPDIR", self.root.join("tmp"))
            .env("STAND_IN_ROOT", self.root.join("web"))
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        // Fails if the shell exits before it has read everything.
        _ = child.stdin.take().unwrap().write_all(script.as_bytes());
        let output = child.wait_with_output().unwrap();

        Outcome {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    fn install(&self, script: Script) -> Outcome {
        self.run(&script.render().unwrap())
    }

    #[track_caller]
    fn assert_no_temporary_files(&self) {
        assert_eq!(fs::read_dir(self.root.join("tmp")).unwrap().count(), 0);
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn binaries(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut binaries = entries
        .map(|entry| {
            let entry = entry.unwrap();
            let data = fs::read_to_string(entry.path()).unwrap();
            (entry.file_name().into_string().unwrap(), data)
        })
        .collect::<Vec<_>>();

    binaries.sort();
    binaries
}

/// The file telling the stand-in how to answer with `path`.
fn beside(path: &Path, extension: &str) -> PathBuf {
    let name = path.file_name().unwrap().to_str().unwrap();
    path.with_file_name(format!("{name}.{extension}"))
}

fn pairs(binaries: &[(&str, &str)]) -> Vec<(String, String)> {
    binaries
        .iter()
        .map(|&(name, data)| (name.into(), data.into()))
        .collect()
}

#[test]
fn installs_the_latest_release() {
    let machine = Machine::new("latest").release(
        "udoprog/trug",
        &[
            Release::trug("trug-0.3.0-pre1").prerelease(),
            Release::trug("trug-module-0.4.0"),
            Release::trug("trug-0.2.0"),
            Release::trug("trug-0.1.0"),
        ],
    );

    let outcome = machine.install(trug());
    outcome.succeeded();

    let binary = machine.dir().join("trug");
    assert_eq!(machine.binaries(), pairs(&[("trug", "trug-0.2.0")]));
    assert_eq!(
        fs::metadata(&binary).unwrap().permissions().mode() & 0o111,
        0o111
    );
    assert!(
        outcome
            .stdout
            .contains(&format!("trug-install: installed {}\n", binary.display()))
    );
    assert!(outcome.stdout.contains("is not on your PATH"));
    machine.assert_no_temporary_files();

    // Once more, over the one just installed.
    machine.install(trug()).succeeded();
    assert_eq!(machine.binaries(), pairs(&[("trug", "trug-0.2.0")]));
}

#[test]
fn installs_with_wget() {
    let machine = Machine::new("wget").release(
        "udoprog/trug",
        &[Release::trug("0.2.0"), Release::trug("0.1.0")],
    );
    machine.remove_tool("curl");
    machine.install(trug()).failed("need curl or wget");

    machine.stand_in("wget");
    machine.install(trug()).succeeded();
    assert_eq!(machine.binaries(), pairs(&[("trug", "0.2.0")]));
}

#[test]
fn installs_into_the_given_directory() {
    let machine = Machine::new("dir").release("udoprog/trug", &[Release::trug("0.2.0")]);
    let dir = machine.root.join("some where");
    let path = format!("{}:{}", machine.root.join("path").display(), dir.display());

    let machine = machine
        .env("TRUG_INSTALL_DIR", dir.to_str().unwrap())
        .env("PATH", path);

    let outcome = machine.install(trug());
    outcome.succeeded();
    assert!(!outcome.stdout.contains("PATH"), "{}", outcome.stdout);
    assert_eq!(binaries(&dir), pairs(&[("trug", "0.2.0")]));
    assert_eq!(machine.binaries(), []);
}

#[test]
fn installs_several_binaries() {
    let release = Release::new("0.2.0").asset(
        &archive("mediavert-0.2.0"),
        &[
            ("README.md", "readme"),
            ("audiovert", "new audiovert"),
            ("mediavert", "new mediavert"),
        ],
    );

    let machine = Machine::new("several")
        .release("udoprog/mediavert", &[release])
        .installed("audiovert", "old audiovert");

    let outcome = machine.install(mediavert());
    outcome.succeeded();
    assert_eq!(
        machine.binaries(),
        pairs(&[
            ("audiovert", "new audiovert"),
            ("mediavert", "new mediavert")
        ])
    );
    assert_eq!(outcome.stdout.matches(": installed ").count(), 2);
    machine.assert_no_temporary_files();
}

#[test]
fn needs_the_primary_binary() {
    let release = Release::new("0.2.0").asset(&archive("mediavert-0.2.0"), &[("bookvert", "new")]);
    let machine = Machine::new("primary").release("udoprog/mediavert", &[release]);

    machine
        .install(mediavert())
        .failed("archive has no mediavert binary");
    assert_eq!(machine.binaries(), []);
    machine.assert_no_temporary_files();
}

#[test]
fn installs_a_pinned_version() {
    for (n, (version, tag)) in [
        ("0.1.0", "trug-0.1.0"),
        ("trug-0.1.0", "trug-0.1.0"),
        ("0.1.0", "0.1.0"),
        ("0.1.0", "trug-v0.1.0"),
        ("0.1.0", "v0.1.0"),
        ("v0.1.0", "trug-v0.1.0"),
        ("v0.1.0", "v0.1.0"),
        ("2026-05-04", "2026-05-04"),
    ]
    .into_iter()
    .enumerate()
    {
        let machine = Machine::new(&format!("pinned-{n}"))
            .release(
                "udoprog/trug",
                &[Release::trug("trug-0.2.0"), Release::trug(tag)],
            )
            .env("TRUG_VERSION", version);

        machine.install(trug()).succeeded();
        assert_eq!(machine.binaries(), pairs(&[("trug", tag)]), "{version}");
    }

    let machine = Machine::new("pinned-missing")
        .release("udoprog/trug", &[Release::trug("trug-0.2.0")])
        .env("TRUG_VERSION", "0.1.0");

    machine
        .install(trug())
        .failed("could not read release 0.1.0");
    assert_eq!(machine.binaries(), []);
}

#[test]
fn needs_an_archive_for_the_platform() {
    let name = format!("trug-0.2.0-{}.tar.gz", other_platform());
    let release = Release::new("0.2.0").asset(&name, &[("trug", "other")]);
    let machine = Machine::new("archive").release("udoprog/trug", &[release]);

    machine.install(trug()).failed(&format!(
        "no prebuilt trug for {} in release 0.2.0",
        platform()
    ));
    assert_eq!(machine.binaries(), []);
}

#[test]
fn refuses_other_platforms() {
    let machine = Machine::new("platform").release("udoprog/trug", &[Release::trug("0.2.0")]);
    let script = Script::new("trug", "udoprog/trug").platform(other_platform());

    machine
        .install(script)
        .failed(&format!("no prebuilt trug for {}", platform()));
    assert_eq!(machine.requests(), [""; 0]);
    assert_eq!(machine.binaries(), []);
}

#[test]
fn needs_a_release() {
    let machine = Machine::new("release").release(
        "udoprog/trug",
        &[
            Release::trug("trug-module-0.1.1"),
            Release::trug("nightly"),
            Release::trug("trug-0.1.0").prerelease(),
        ],
    );

    machine
        .install(trug())
        .failed("no release of trug found in udoprog/trug");
    assert_eq!(machine.binaries(), []);

    Machine::new("offline")
        .install(trug())
        .failed("could not read https://api.github.com/repos/udoprog/trug/releases");
}

#[test]
fn failed_downloads_keep_the_installed_binary() {
    for (name, cut, message) in [
        ("cut", true, "download failed"),
        ("damaged", false, "archive"),
        ("missing", false, "download failed"),
    ] {
        let machine = Machine::new(name)
            .release("udoprog/trug", &[Release::trug("0.2.0")])
            .installed("trug", "old");

        let download = machine.download("udoprog/trug", "0.2.0", &archive("trug-0"));

        if name == "missing" {
            fs::remove_file(&download).unwrap();
        } else {
            let data = fs::read(&download).unwrap();
            fs::write(&download, &data[..data.len() / 2]).unwrap();
        }

        if cut {
            fs::write(beside(&download, "cut"), "").unwrap();
        }

        machine.install(trug()).failed(message);
        assert_eq!(machine.binaries(), pairs(&[("trug", "old")]));
        machine.assert_no_temporary_files();
    }
}

/// Where a script may be cut short: at the end of each line and in the middle
/// of it, and anywhere in the last one.
fn cuts(script: &str) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut start = 0;

    for line in script.split_inclusive('\n') {
        let end = start + line.len();
        cuts.extend([start + line.len() / 2, end - 1, end]);
        start = end;
    }

    let last = script.trim_end().rfind('\n').unwrap() + 1;
    cuts.extend(last..script.len());
    cuts.sort();
    cuts.dedup();
    cuts.pop();
    cuts
}

#[test]
fn a_script_cut_short_does_nothing() {
    let machine = Machine::new("short")
        .release("udoprog/trug", &[Release::trug("0.2.0")])
        .installed("trug", "old");
    let script = trug().render().unwrap();
    let call = script.rfind("main \"$@\"").unwrap();

    for cut in cuts(&script) {
        let outcome = machine.run(&script[..cut]);

        // All of the script but for its arguments, or for its last line break.
        if matches!(
            &script[call.min(cut)..cut],
            "main" | "main " | "main \"$@\""
        ) {
            outcome.succeeded();
            assert_eq!(machine.binaries(), pairs(&[("trug", "0.2.0")]));
            fs::write(machine.dir().join("trug"), "old").unwrap();
            fs::remove_file(machine.root.join("web/requests")).unwrap();
        } else {
            // Not empty, since a `set -eu` cut to `set` lists the variables.
            assert!(!outcome.stdout.contains("trug-install:"), "cut at {cut}");
            assert_eq!(machine.requests(), [""; 0], "cut at {cut}");
            assert_eq!(machine.binaries(), pairs(&[("trug", "old")]));
        }

        machine.assert_no_temporary_files();
    }
}

#[test]
fn signals_stop_the_script() {
    for (signal, code) in [("HUP", 129), ("INT", 130), ("TERM", 143)] {
        let machine = Machine::new(signal)
            .release("udoprog/trug", &[Release::trug("0.2.0")])
            .installed("trug", "old");

        let download = machine.download("udoprog/trug", "0.2.0", &archive("trug-0"));
        fs::write(beside(&download, "signal"), signal).unwrap();

        let outcome = machine.install(trug());
        assert_eq!(outcome.code, Some(code), "{}", outcome.stderr);
        assert_eq!(machine.binaries(), pairs(&[("trug", "old")]));
        machine.assert_no_temporary_files();
    }
}

fn three_binaries() -> Release {
    Release::new("0.2.0").asset(
        &archive("mediavert-0.2.0"),
        &[
            ("mediavert", "new mediavert"),
            ("bookvert", "new bookvert"),
            ("audiovert", "new audiovert"),
        ],
    )
}

#[test]
fn a_signal_between_binaries_leaves_each_whole() {
    let machine = Machine::new("between")
        .release("udoprog/mediavert", &[three_binaries()])
        .installed("mediavert", "old mediavert")
        .installed("bookvert", "old bookvert")
        .env("STAND_IN_SIGNAL", "TERM");
    machine.stand_in("mv");

    let outcome = machine.install(mediavert());
    assert_eq!(outcome.code, Some(143), "{}", outcome.stderr);
    assert_eq!(
        machine.binaries(),
        pairs(&[("bookvert", "old bookvert"), ("mediavert", "new mediavert")])
    );
    machine.assert_no_temporary_files();
}

#[test]
fn a_full_disk_keeps_the_installed_binary() {
    let machine = Machine::new("full")
        .release("udoprog/trug", &[Release::trug("0.2.0")])
        .installed("trug", "old");
    machine.stand_in("cp");

    machine.install(trug()).failed("could not write to");
    assert_eq!(machine.binaries(), pairs(&[("trug", "old")]));
    machine.assert_no_temporary_files();
}

#[test]
fn refuses_to_replace_a_directory() {
    let machine = Machine::new("directory")
        .release("udoprog/mediavert", &[three_binaries()])
        .installed("mediavert", "old mediavert");
    let directory = machine.dir().join("audiovert");
    fs::create_dir(&directory).unwrap();

    // Nothing is replaced, though the others could be.
    machine
        .install(mediavert())
        .failed("audiovert is a directory");
    fs::remove_dir(&directory).unwrap();
    assert_eq!(machine.binaries(), pairs(&[("mediavert", "old mediavert")]));
    machine.assert_no_temporary_files();
}

#[test]
fn names_a_missing_program() {
    for tool in ["awk", "tar"] {
        let machine =
            Machine::new(&format!("no-{tool}")).release("udoprog/trug", &[Release::trug("0.2.0")]);
        machine.remove_tool(tool);
        machine.install(trug()).failed(&format!("need {tool}"));
    }
}

#[test]
fn ignores_trailing_slashes() {
    for (n, (dir, path)) in [("bin//", "bin"), ("bin", "bin/"), ("bin/", "bin/")]
        .into_iter()
        .enumerate()
    {
        let machine = Machine::new(&format!("slashes-{n}"))
            .release("udoprog/trug", &[Release::trug("0.2.0")]);
        let root = machine.root.display().to_string();
        let machine = machine
            .env("TRUG_INSTALL_DIR", format!("{root}/{dir}"))
            .env("PATH", format!("{root}/path:{root}/{path}"));

        let outcome = machine.install(trug());
        outcome.succeeded();
        assert!(
            outcome
                .stdout
                .ends_with(&format!("installed {root}/bin/trug\n")),
            "{}",
            outcome.stdout
        );
    }
}

#[test]
fn notes_are_shown_as_written() {
    const TEXT: &str = r#"run `touch PWNED` or $(touch PWNED), "$HOME" \ \n $repository $"#;

    let script = || {
        Script::new("trug", "udoprog/trug")
            .platform(Platform::new(Arch::X86_64, Os::Linux))
            .os_note(TEXT)
            .windows(Some(Windows {
                note: vec!["one\ntouch PWNED".into()],
                hint: format!("{TEXT} $repo/$repo"),
            }))
    };

    for (os, message) in [
        (
            "Plan9",
            format!("no prebuilt trug for x86_64-Plan9 ({TEXT})\n"),
        ),
        (
            "MINGW64_NT",
            format!("not support Windows; {TEXT} udoprog/trug/udoprog/trug\n"),
        ),
    ] {
        let machine = Machine::new(os).env("STAND_IN_OS", os);
        machine.stand_in("uname");
        // Any program the text could run.
        symlink(find("touch"), machine.root.join("path/touch")).unwrap();

        machine.install(script()).failed(&message);
        assert!(!machine.root.join("PWNED").exists());
    }
}

#[test]
fn installs_a_project_named_with_a_digit() {
    let release = Release::new("0.2.0").asset(&archive("7zip-0.2.0"), &[("7zip", "new")]);
    let machine = Machine::new("digit").release("udoprog/7zip", &[release]);
    let dir = machine.root.join("bin");
    let machine = machine.env("_7ZIP_INSTALL_DIR", dir.to_str().unwrap());

    machine
        .install(Script::new("7zip", "udoprog/7zip").platform(platform()))
        .succeeded();
    assert_eq!(binaries(&dir), pairs(&[("7zip", "new")]));
}

/// What `update` picks from the releases of `trug` which the script is given.
#[cfg(feature = "reinstall")]
fn update_picks(machine: &Machine) -> Option<reinstallme::reinstall::Release> {
    let list = fs::read(machine.list("udoprog/trug")).unwrap();
    let releases: Vec<reinstallme::reinstall::Release> = serde_json::from_slice(&list).unwrap();
    reinstallme::reinstall::latest(&releases, "trug").cloned()
}

#[test]
fn picks_the_release_update_does() {
    for (n, (tags, expected)) in [
        (&["trug-0.1.9", "trug-0.2.0"][..], Some("trug-0.2.0")),
        (&["0.9.0", "0.10.0", "0.2.0"], Some("0.10.0")),
        (&["0.1.3", "v0.1.4", "0.1.2"], Some("v0.1.4")),
        (&["1.0.0", "trug-0.1.0"], Some("trug-0.1.0")),
        (&["trug-v1.0", "trug-0.9.9"], Some("trug-v1.0")),
        (&["trug-0.2.0", "trug-v0.2", "trug-0.2"], Some("trug-0.2.0")),
        (&["0.2.0-rc1", "0.2.0", "0.2.0-1"], Some("0.2.0-1")),
        (&["0.2.0-rc.1", "0.2.0"], Some("0.2.0")),
        (&["0.2.0", "0.2.0-rc.1"], Some("0.2.0")),
        (&["0.1.0", "0.2.0-rc.1"], Some("0.2.0-rc.1")),
        (&["0.2.0-rc.1", "0.2.0-rc.2"], Some("0.2.0-rc.1")),
        (&["trug-0.2.0-rc.1", "trug-v0.2"], Some("trug-v0.2")),
        (&["0.1.3+abc", "0.1.3", "0.1.2"], Some("0.1.3+abc")),
        (&["0.1.3-rc.1+abc", "0.1.3"], Some("0.1.3")),
        (&["1", "2+abc"], Some("2+abc")),
        (&["trug-1", "trug-2+abc"], Some("trug-2+abc")),
        (&["2026-05-04-nightly", "2026-05-04"], Some("2026-05-04")),
        (&["2026-05-04", "2026-05-04-1"], Some("2026-05-04-1")),
        (&["2026-05-31", "2026-10-01"], Some("2026-10-01")),
        (&["trug-module-0.4.0", "trugx-0.3.0", "0.1"], Some("0.1")),
        (&["trug-0x2", "trug-0.1.0"], Some("trug-0.1.0")),
        (&["trug-0x2", "0rc1", "nightly", "v"], None),
    ]
    .into_iter()
    .enumerate()
    {
        let releases = tags.iter().map(|tag| Release::trug(tag));
        let machine = Machine::new(&format!("same-release-{n}"))
            .release("udoprog/trug", &releases.collect::<Vec<_>>());

        let outcome = machine.install(trug());

        match expected {
            Some(tag) => {
                outcome.succeeded();
                assert_eq!(machine.binaries(), pairs(&[("trug", tag)]), "{tags:?}");
            }
            None => outcome.failed("no release of trug found"),
        }

        #[cfg(feature = "reinstall")]
        assert_eq!(
            update_picks(&machine).as_ref().map(|r| r.tag_name.as_str()),
            expected,
            "{tags:?}"
        );
    }
}

#[test]
fn picks_the_archive_update_does() {
    let trug_archive = archive("trug-0.2.0");
    let other = archive("other-0.2.0");
    let bare = archive("trug");
    let similar = archive("trugx-0.2.0");
    let foreign = format!("trug-0.2.0-{}.tar.gz", other_platform());
    let checksum = format!("{trug_archive}.sha256");

    // The last is picked only without `asset_prefix`, and never by `update`.
    for (n, (names, expected, fallback)) in [
        (&[&other, &trug_archive][..], Some(&trug_archive), None),
        (&[&similar, &bare], Some(&bare), None),
        (
            &[&checksum, &foreign, &trug_archive],
            Some(&trug_archive),
            None,
        ),
        (&[&foreign, &similar, &other], None, Some(&similar)),
        (&[&foreign, &checksum], None, None),
    ]
    .into_iter()
    .enumerate()
    {
        // A tag which looks like the name of an archive does not count.
        let mut release = Release::new("trug-0.2.0");

        for name in names {
            release = release.asset(name, &[("trug", name)]);
        }

        let machine =
            Machine::new(&format!("same-archive-{n}")).release("udoprog/trug", &[release]);

        for (asset_prefix, expected) in [(true, expected), (false, expected.or(fallback))] {
            let outcome = machine.install(trug().asset_prefix(asset_prefix));

            match expected {
                Some(name) => {
                    outcome.succeeded();
                    assert_eq!(machine.binaries(), pairs(&[("trug", name)]), "{names:?}");
                }
                None => {
                    outcome.failed("no prebuilt trug for");
                }
            }
        }

        #[cfg(feature = "reinstall")]
        assert_eq!(
            update_picks(&machine)
                .unwrap()
                .asset("trug", platform())
                .map(|asset| &asset.name),
            expected,
            "{names:?}"
        );
    }
}

#[test]
fn picks_the_binary_update_does() {
    for (n, (files, expected)) in [
        (&[("trug", "root")][..], Some("root")),
        (&[("README.md", "readme"), ("./trug", "dot")], Some("dot")),
        (&[("bin/trug", "nested"), ("trug", "root")], Some("root")),
        (&[("bin/trug", "nested"), ("trugx", "similar")], None),
    ]
    .into_iter()
    .enumerate()
    {
        let name = archive("trug-0.2.0");
        let machine = Machine::new(&format!("same-binary-{n}"))
            .release("udoprog/trug", &[Release::new("0.2.0").asset(&name, files)]);

        let outcome = machine.install(trug());

        match expected {
            Some(data) => {
                outcome.succeeded();
                assert_eq!(machine.binaries(), pairs(&[("trug", data)]), "{files:?}");
            }
            None => outcome.failed("archive has no trug binary"),
        }

        #[cfg(feature = "reinstall")]
        {
            let archive = machine.download("udoprog/trug", "0.2.0", &name);
            let to = machine.root.join("extracted");
            let result = reinstallme::reinstall::extract(&archive, "trug", &to);
            assert_eq!(result.is_ok(), expected.is_some(), "{files:?}");
            assert_eq!(fs::read_to_string(&to).ok().as_deref(), expected);
        }
    }
}

#[test]
fn fixtures_are_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();

    for dir in ["tests/fixtures", "trug/tests/fixtures"] {
        for entry in fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let output = Command::new(find("sh")).arg("-n").arg(&path).output();
            let output = output.unwrap();
            assert!(output.status.success(), "{}: {output:?}", path.display());
        }
    }
}
