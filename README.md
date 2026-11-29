# reinstallme

[<img alt="github" src="https://img.shields.io/badge/github-udoprog/reinstallme-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/reinstallme)
[<img alt="crates.io" src="https://img.shields.io/crates/v/reinstallme.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/reinstallme)
[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-reinstallme-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/reinstallme)
[<img alt="build status" src="https://img.shields.io/github/actions/workflow/status/udoprog/reinstallme/ci.yml?branch=main&style=for-the-badge" height="20">](https://github.com/udoprog/reinstallme/actions?query=branch%3Amain)

Give your command line tools a one-line installer.

Projects that publish prebuilt release archives on GitHub usually also
publish an `install.sh`, so users can install with:

```text
curl -fsSL https://udoprog.github.io/<project>/install.sh | sh
```

reinstallme renders that script from a small description of the project,
so every project ships the same well-tested installer instead of a
hand-edited copy.

* **Pure.** Rendering does no I/O and the default build has no
  dependencies, so it runs anywhere, including inside a wasm module.
* **Configurable where projects differ.** The supported platforms, the
  release tag format, the binaries installed and the Windows note.
* **Conventional.** The script installs into
  `${<PROJECT>_INSTALL_DIR:-$HOME/.local/bin}` and `<PROJECT>_VERSION` pins
  a release.

Releases are expected to carry archives named
`<name>-<version>-<arch>-<os>.tar.gz` with the binaries at the archive
root.
Their tags are the bare version (`0.1.4`, `v0.1.4`, `2026-05-04`) or the
version prefixed with the project's name (`trug-0.1.4`), as tagged for a
crate in a workspace; releases of other crates in the same repository are
skipped.

With the `reinstall` feature, the [`reinstall` module][crate::reinstall]
replaces a running binary with the latest of those releases, for an app's
own `update` subcommand.

<br>

## Examples

```rust
use reinstallme::{Arch, Os, Platform, Script, Version};

let script = Script::new("trug", "udoprog/trug")
    .platform(Platform::new(Arch::X86_64, Os::Linux))
    .platform(Platform::new(Arch::Aarch64, Os::Macos))
    .version(Version::Semver)
    .render()?;

assert!(script.starts_with("#!/bin/sh\n"));
```

[crate::reinstall]: https://docs.rs/reinstallme/latest/reinstallme/reinstall/index.html
