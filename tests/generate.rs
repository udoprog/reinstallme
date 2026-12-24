#![allow(clippy::arithmetic_side_effects)]

use reinstallme::{Arch, Error, Os, Platform, Script, Version, Windows};

const X86_64_LINUX: Platform = Platform::new(Arch::X86_64, Os::Linux);
const AARCH64_MACOS: Platform = Platform::new(Arch::Aarch64, Os::Macos);

fn assert_script(script: Script, expected: &str) {
    let actual = script.render().unwrap();
    let expected = expected.replace("\r\n", "\n");

    for (n, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "line {}", n + 1);
    }

    assert_eq!(actual, expected);
}

#[test]
fn trug_semver() {
    let script = Script::new("trug", "udoprog/trug")
        .platform(X86_64_LINUX)
        .platform(AARCH64_MACOS)
        .platform(Platform::new(Arch::X86_64, Os::Windows));

    assert_script(script, include_str!("fixtures/trug.sh"));
}

#[test]
fn kick_dated() {
    let script = Script::new("kick", "udoprog/kick")
        .platform(X86_64_LINUX)
        .platform(AARCH64_MACOS)
        .version(Version::Dated);

    assert_script(script, include_str!("fixtures/kick.sh"));
}

#[test]
fn track_dated() {
    let script = Script::new("track", "udoprog/track")
        .platform(X86_64_LINUX)
        .platform(AARCH64_MACOS)
        .version(Version::Dated);

    assert_script(script, include_str!("fixtures/track.sh"));
}

#[test]
fn wolo_linux_only() {
    let script = Script::new("wolo", "udoprog/wolo")
        .platform(X86_64_LINUX)
        .version(Version::Any)
        .windows(None)
        .os_note("wolo requires Linux");

    assert_script(script, include_str!("fixtures/wolo.sh"));
}

#[test]
fn ptscan_asset_prefix() {
    let script = Script::new("ptscan", "udoprog/ptscan")
        .platform(X86_64_LINUX)
        .detect(Os::Macos)
        .windows(Some(Windows {
            hint: "download the zip from https://github.com/$repo/releases".into(),
            ..Windows::default()
        }))
        .asset_prefix(true);

    assert_script(script, include_str!("fixtures/ptscan.sh"));
}

/// quickcfg's version line is worded by hand ("its tag, e.g. 0.6.3"); the
/// rest is generated.
#[test]
fn quickcfg_binary() {
    let script = Script::new("quickcfg", "udoprog/quickcfg")
        .binary("qc")
        .platform(X86_64_LINUX)
        .platform(AARCH64_MACOS)
        .windows(Some(Windows {
            note: vec![
                "Windows is not supported by this script; download the zip from the releases"
                    .into(),
                "or run `cargo install quickcfg`.".into(),
            ],
            hint: "use the zip from https://github.com/$repo/releases or cargo install quickcfg"
                .into(),
        }));

    let expected = include_str!("fixtures/quickcfg.sh")
        .replace("(its tag, e.g. 0.6.3)", "(the tag, e.g. 0.1.0)");

    assert_script(script, &expected);
}

#[test]
fn errors() {
    let base = || Script::new("trug", "udoprog/trug").platform(X86_64_LINUX);

    assert_eq!(base().render().map(|_| ()), Ok(()));
    assert!(matches!(
        Script::new("trug", "trug").platform(X86_64_LINUX).render(),
        Err(Error::Repo(_))
    ));
    assert!(matches!(
        Script::new("tr\"ug", "udoprog/trug")
            .platform(X86_64_LINUX)
            .render(),
        Err(Error::Name(_))
    ));
    assert!(matches!(base().binary("a b").render(), Err(Error::Name(_))));
    assert!(matches!(base().binary("-qc").render(), Err(Error::Name(_))));
    assert!(matches!(
        Script::new("-trug", "udoprog/trug")
            .platform(X86_64_LINUX)
            .render(),
        Err(Error::Name(_))
    ));
    assert!(matches!(
        base().os_note("one\ntwo").render(),
        Err(Error::LineBreak(_))
    ));
    assert!(matches!(
        base()
            .windows(Some(Windows {
                hint: "one\r\ntwo".into(),
                ..Windows::default()
            }))
            .render(),
        Err(Error::LineBreak(_))
    ));
    assert_eq!(
        Script::new("trug", "udoprog/trug")
            .platform(Platform::new(Arch::X86_64, Os::Windows))
            .render(),
        Err(Error::NoPlatforms)
    );
}

#[test]
fn dashed_name_env() {
    let script = Script::new("my-tool", "someone/my-tool")
        .platform(X86_64_LINUX)
        .render()
        .unwrap();

    assert!(script.contains("${MY_TOOL_INSTALL_DIR:-$HOME/.local/bin}"));
    assert!(script.contains("https://someone.github.io/my-tool/install.sh"));
}

#[test]
fn note_lines_are_comments() {
    let script = Script::new("trug", "udoprog/trug")
        .platform(X86_64_LINUX)
        .windows(Some(Windows {
            note: vec!["one\r\ntwo\n".into(), String::new(), "three".into()],
            ..Windows::default()
        }))
        .render()
        .unwrap();

    assert!(script.contains("latest.\n# one\n# two\n# \n# three\n\nset -eu\n"));
}

#[test]
fn tag_prefix() {
    let script = Script::new("trug", "udoprog/trug")
        .platform(X86_64_LINUX)
        .render()
        .unwrap();

    assert!(script.contains("tag ~ /^trug-v?[0-9]+"));
    assert!(script.contains("        trug-*) set -- \"$version\" ;;\n"));
    assert!(script.contains("        v*) set -- \"trug-$version\" \"$version\" ;;\n"));

    let script = Script::new("trug", "udoprog/trug")
        .platform(X86_64_LINUX)
        .tag_prefix("trug-cli")
        .render()
        .unwrap();

    assert!(script.contains("tag ~ /^trug-cli-v?[0-9]+"));

    assert!(matches!(
        Script::new("trug", "udoprog/trug")
            .platform(X86_64_LINUX)
            .tag_prefix("a b")
            .render(),
        Err(Error::Name(_))
    ));
}

/// mediavert's archive holds three binaries; only `mediavert` is required.
#[test]
fn mediavert_binaries() {
    let script = Script::new("mediavert", "udoprog/mediavert")
        .binaries(["mediavert", "bookvert", "audiovert"])
        .platform(X86_64_LINUX)
        .platform(AARCH64_MACOS);

    assert_script(script, include_str!("fixtures/mediavert.sh"));
}

#[test]
fn binaries() {
    let base = || Script::new("trug", "udoprog/trug").platform(X86_64_LINUX);
    let single = base().render().unwrap();

    // One binary renders as `binary` does, and an empty list as the default.
    assert_eq!(base().binaries(["trug"]).render().unwrap(), single);
    assert_eq!(base().binaries::<[&str; 0]>([]).render().unwrap(), single);
    assert_eq!(
        base().binaries(["qc"]).render(),
        base().binary("qc").render()
    );

    // The last of `binary` and `binaries` wins.
    assert_eq!(
        base().binaries(["a", "b"]).binary("qc").render(),
        base().binary("qc").render()
    );

    let script = base().binaries(["trug", "trug-x"]).render().unwrap();
    assert!(script.contains("prebuilt trug (`trug`, `trug-x`) into"));
    assert!(script.contains("for bin in trug trug-x; do\n"));
    assert!(script.contains("die \"archive has no trug binary\""));

    assert!(matches!(
        base().binaries(["trug", "a b"]).render(),
        Err(Error::Name(_))
    ));
}
