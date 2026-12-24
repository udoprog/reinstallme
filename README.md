# reinstallme

[<img alt="github" src="https://img.shields.io/badge/github-udoprog/reinstallme-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/reinstallme)
[<img alt="crates.io" src="https://img.shields.io/crates/v/reinstallme.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/reinstallme)
[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-reinstallme-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/reinstallme)
[<img alt="build status" src="https://img.shields.io/github/actions/workflow/status/udoprog/reinstallme/ci.yml?branch=main&style=for-the-badge" height="20">](https://github.com/udoprog/reinstallme/actions?query=branch%3Amain)

Give your command line tools a one-line installer, and let them update
themselves.

You publish prebuilt release archives on GitHub. Your users want to type
one line:

```text
curl -fsSL https://udoprog.github.io/<project>/install.sh | sh
```

and later run `<project> update` to get the next release. reinstallme
does both from a small description of your project, so every project
ships the same well-tested installer instead of a hand-edited copy.

* **One installer, many projects.** The script is rendered, not copied:
  fixes land everywhere on the next build.
* **Automated.** The [reinstallme-trug] module renders `install.sh` as
  part of your site's [trug] build, so it is published with every
  GitHub Pages deploy.
* **Pure.** Rendering does no I/O and the default build has no
  dependencies, so it runs anywhere, including inside a wasm module.
* **Configurable where projects differ.** The supported platforms, the
  release tag format, the binaries installed and the Windows note.
* **Conventional.** The script installs into
  `${<PROJECT>_INSTALL_DIR:-$HOME/.local/bin}` and `<PROJECT>_VERSION`
  pins a release.

<br>

## How it works

Your releases carry archives named `<name>-<version>-<arch>-<os>.tar.gz`
with the binaries at the archive root. Their tags are the bare version
(`0.1.4`, `v0.1.4`, `2026-05-04`) or the version prefixed with the
project's name (`trug-0.1.4`), as tagged for a crate in a workspace;
releases of other crates in the same repository are skipped. The newest
release is the one with the highest version, not the last one published.

The rendered script is plain POSIX `sh` that needs only `tar`, `awk` and
`curl` or `wget`. It works out the machine's `<arch>-<os>`, refuses
platforms you do not build for with a clear error, asks the GitHub API for
the newest release (or the one `<PROJECT>_VERSION` names), downloads the
matching archive, installs the binaries and warns when the install directory
is not on `PATH`. A script which is interrupted or only partly downloaded
leaves the installed binaries as they were, or replaced whole.

<br>

## Publishing install.sh with trug

The easiest way to ship the script is to let your site build render it.
Add the [reinstallme-trug] module to the site's `Trug.toml`:

```toml
[[module]]
package = "reinstallme-trug"
version = "0.1"
config = { platforms = ["x86_64-linux", "aarch64-macos"], version = "semver" }
```

`trug build` then writes `install.sh` into `dist` next to the rest of the
site, and the workflow that deploys your site to GitHub Pages publishes
it:

```yaml
- uses: udoprog/actions@trug
- run: trug build -c site/Trug.toml --release --locked --public-url /<project>/
```

The project name and repository default to the site's Rust app; every
option is listed in [reinstallme-trug]'s documentation.

<br>

## Rendering the script yourself

Without trug, describe the project with a [`Script`] and write what
[`Script::render`] returns wherever your site is built:

```rust
use reinstallme::{Arch, Os, Platform, Script, Version};

let script = Script::new("trug", "udoprog/trug")
    .platform(Platform::new(Arch::X86_64, Os::Linux))
    .platform(Platform::new(Arch::Aarch64, Os::Macos))
    .version(Version::Semver)
    .render()?;

assert!(script.starts_with("#!/bin/sh\n"));
```

<br>

## Updating in place

With the `reinstall` feature, the [`reinstall` module][crate::reinstall]
gives an app its own `update` subcommand: it finds the latest of the same
releases, downloads the archive for the running platform and replaces the
running binary, and the others you name, with those in it.

It works in the real filesystem, or in any other which implements
[`Filesystem`][crate::fs::Filesystem]. To test an update in memory, it is
implemented for [terrarium]:

* `terrarium-core1` is the feature for terrarium `0.10` and later, through
  [terrarium-core] `1.0`.
* `terrarium09` is the feature for terrarium `0.9`, and needs Rust 1.95.

[`Script::render`]: https://docs.rs/reinstallme/latest/reinstallme/struct.Script.html#method.render
[`Script`]: https://docs.rs/reinstallme/latest/reinstallme/struct.Script.html
[crate::fs::Filesystem]: https://docs.rs/reinstallme/latest/reinstallme/fs/trait.Filesystem.html
[crate::reinstall]: https://docs.rs/reinstallme/latest/reinstallme/reinstall/index.html
[reinstallme-trug]: https://docs.rs/reinstallme-trug
[terrarium]: https://docs.rs/terrarium
[terrarium-core]: https://docs.rs/terrarium-core/1
[trug]: https://crates.io/crates/trug
