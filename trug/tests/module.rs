#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use reinstallme_trug::render;
use trug_module::Input;

fn parse(json: &str) -> Input {
    trug_module::musli::json::from_str(json).unwrap()
}

fn assert_script(actual: &str, expected: &str) {
    let expected = expected.replace("\r\n", "\n");

    for (n, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "line {}", n + 1);
    }

    assert_eq!(actual, expected);
}

#[test]
fn trug_site() {
    let input = parse(
        r#"{
            "config": {
                "name": "trug",
                "repo": "udoprog/trug",
                "platforms": ["x86_64-linux", "aarch64-macos"],
                "version": "semver",
                "windows": "zip"
            },
            "package": null,
            "release": true
        }"#,
    );

    assert_script(&render(&input).unwrap(), include_str!("fixtures/trug.sh"));
}

#[test]
fn defaults_from_package() {
    let input = parse(
        r#"{
            "config": { "platforms": ["x86_64-linux", "aarch64-macos"] },
            "package": { "name": "trug", "version": "0.1.3", "repository": "https://github.com/udoprog/trug" },
            "release": false
        }"#,
    );

    assert_script(&render(&input).unwrap(), include_str!("fixtures/trug.sh"));
}

#[test]
fn missing_name() {
    let input = parse(
        r#"{ "config": { "repo": "udoprog/trug", "platforms": ["x86_64-linux"] }, "package": null }"#,
    );

    let error = render(&input).unwrap_err();
    assert!(error.contains("`name`"), "{error}");
}

#[test]
fn missing_repo() {
    let input = parse(
        r#"{ "config": { "name": "trug", "platforms": ["x86_64-linux"] }, "package": null }"#,
    );
    let error = render(&input).unwrap_err();
    assert!(error.contains("`repo`"), "{error}");

    let input = parse(
        r#"{
            "config": { "platforms": ["x86_64-linux"] },
            "package": { "name": "trug", "version": "0.1.3", "repository": "https://gitlab.com/udoprog/trug" }
        }"#,
    );
    let error = render(&input).unwrap_err();
    assert!(error.contains("`repo`"), "{error}");
}

#[test]
fn repo_from_package() {
    for (url, repo) in [
        ("https://github.com/udoprog/trug.git", Some("udoprog/trug")),
        ("https://github.com/udoprog/trug/", Some("udoprog/trug")),
        ("git@github.com:udoprog/trug.git", Some("udoprog/trug")),
        (
            "https://github.com/udoprog/trug/tree/main/crates/x",
            Some("udoprog/trug"),
        ),
        ("https://github.com/udoprog", None),
        ("https://github.com//trug", None),
    ] {
        let input = parse(&format!(
            r#"{{
                "config": {{ "platforms": ["x86_64-linux"] }},
                "package": {{ "name": "trug", "version": "0.1.3", "repository": "{url}" }}
            }}"#
        ));

        match (render(&input), repo) {
            (Ok(script), Some(repo)) => {
                assert!(script.contains(&format!("repo=\"{repo}\"\n")), "{url}");
            }
            (result, repo) => assert_eq!(result.is_ok(), repo.is_some(), "{url}"),
        }
    }
}

#[test]
fn missing_platforms() {
    let input = parse(r#"{ "config": { "name": "trug", "repo": "udoprog/trug" } }"#);
    let error = render(&input).unwrap_err();
    assert!(error.contains("`platforms`"), "{error}");
}

#[test]
fn invalid_values() {
    for (config, key) in [
        (r#""platforms": ["x86_64-plan9"]"#, "x86_64-plan9"),
        (
            r#""platforms": ["x86_64-linux"], "version": "calver""#,
            "calver",
        ),
        (r#""platforms": ["x86_64-linux"], "windows": "msi""#, "msi"),
        (
            r#""platforms": ["x86_64-linux"], "windows": { "note": [] }"#,
            "`windows`",
        ),
        (
            r#""platforms": ["x86_64-linux"], "colour": "red""#,
            "colour",
        ),
    ] {
        let input = parse(&format!(
            r#"{{ "config": {{ "name": "trug", "repo": "udoprog/trug", {config} }} }}"#
        ));
        let error = render(&input).unwrap_err();
        assert!(error.contains(key), "{error}");
    }
}

#[test]
fn custom_windows_and_options() {
    let input = parse(
        r#"{
            "config": {
                "name": "wolo",
                "repo": "udoprog/wolo",
                "platforms": ["x86_64-linux"],
                "detect": ["macos"],
                "os_note": "wolo requires Linux",
                "windows": "none",
                "version": "dated",
                "asset_prefix": true,
                "tag_prefix": "wolo-cli"
            }
        }"#,
    );

    let script = render(&input).unwrap();
    assert!(script.contains("tag ~ /^wolo-cli-v?[0-9]+"));
    assert!(script.contains("Darwin) os=macos"));
    assert!(script.contains("(wolo requires Linux)"));
    assert!(!script.contains("Windows"));
    assert!(!script.contains("the first for the platform"));

    let input = parse(
        r#"{
            "config": {
                "name": "trug",
                "repo": "udoprog/trug",
                "platforms": ["x86_64-linux"],
                "windows": { "note": ["No Windows."], "hint": "use WSL" }
            }
        }"#,
    );

    let script = render(&input).unwrap();
    assert!(script.contains("# No Windows.\n"));
    assert!(script.contains("does not support Windows; use WSL"));
}

#[test]
fn binaries() {
    let input = parse(
        r#"{
            "config": {
                "name": "mediavert",
                "repo": "udoprog/mediavert",
                "platforms": ["x86_64-linux", "aarch64-macos"],
                "binaries": ["mediavert", "bookvert", "audiovert"]
            }
        }"#,
    );

    let script = render(&input).unwrap();
    assert!(script.contains("for bin in mediavert bookvert audiovert; do\n"));
    assert!(script.contains("die \"archive has no mediavert binary\""));

    let input = parse(
        r#"{
            "config": {
                "name": "mediavert",
                "repo": "udoprog/mediavert",
                "platforms": ["x86_64-linux"],
                "binary": "mediavert",
                "binaries": ["mediavert", "bookvert"]
            }
        }"#,
    );

    let error = render(&input).unwrap_err();
    assert!(error.contains("`binaries`"), "{error}");
}
