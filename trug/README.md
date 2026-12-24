# reinstallme-trug

[<img alt="github" src="https://img.shields.io/badge/github-udoprog/reinstallme-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/reinstallme)
[<img alt="crates.io" src="https://img.shields.io/crates/v/reinstallme-trug.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/reinstallme-trug)
[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-reinstallme--trug-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/reinstallme-trug)
[<img alt="build status" src="https://img.shields.io/github/actions/workflow/status/udoprog/reinstallme/ci.yml?branch=main&style=for-the-badge" height="20">](https://github.com/udoprog/reinstallme/actions?query=branch%3Amain)

A [trug] build module that renders a project's `install.sh` with
[reinstallme].

```toml
[[module]]
package = "reinstallme-trug"
version = "0.1"
config = { platforms = ["x86_64-linux", "aarch64-macos"], version = "semver" }
```

The module needs no grants. It writes one file, `install.sh`, into the
module's `dir` in `dist`.

<br>

## Config

* `platforms` (required): the `<arch>-<os>` pairs releases are built for,
  like `x86_64-linux` or `aarch64-macos`. Windows platforms are accepted
  and ignored by the script.
* `name`: the project name. Defaults to the app's package name.
* `repo`: the GitHub repository, `owner/name`. Defaults to the one in the
  app's `package.repository` when that is a GitHub URL.
* `version`: the release tag format, `semver` (default), `dated` or `any`.
  It picks the example in the script's header; tags of either format are
  always found.
* `windows`: `zip` (default) tells Windows users to download the zip from
  the releases, `none` leaves Windows out, and a table
  `{ note = [...], hint = "..." }` gives the header lines and the error
  hint, a single line in which `$repo` stands for the repository.
* `binary`: the installed binary, when it is not named after the project.
* `binaries`: the binaries installed, when the release archive holds
  several, like `["mediavert", "bookvert", "audiovert"]`. The first must be
  in the archive; the others are installed when present. Not together with
  `binary`.
* `detect`: operating systems to recognise without a release for them.
* `os_note`: a note added to the error for unsupported operating systems, in
  a single line.
* `asset_prefix`: only pick release archives named
  `<name>-...-<platform>.tar.gz`. They are always preferred, but without
  this a release which has none falls back to its first archive for the
  platform.
* `tag_prefix`: the name release tags may be prefixed with, as in
  `<tag_prefix>-0.1.4`. Defaults to `name`.

`name` and `repo` are required when the build has no Rust app.

<br>

## Prebuilt module

The crates.io package ships a prebuilt `module.wasm`, so sites need no
`wasm32-unknown-unknown` target. It is not in the repository: a `path`
dependency builds from source, and a `git` dependency needs
`build = "source"`.

[trug]: https://crates.io/crates/trug
[reinstallme]: https://crates.io/crates/reinstallme
