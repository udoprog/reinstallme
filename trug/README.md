# reinstallme-trug

A [trug] build module that renders a project's `install.sh` with the pure
generator of [reinstallme].

```toml
[[module]]
package = "reinstallme-trug"
version = "0.1"
config = { name = "trug", repo = "udoprog/trug", platforms = ["x86_64-linux", "aarch64-macos"], version = "semver", windows = "zip" }
```

It needs no grants and writes one file, `install.sh`, into the module's `dir`
in `dist`.

## Config

* `platforms` (required): the `<arch>-<os>` pairs releases are built for,
  like `x86_64-linux` or `aarch64-macos`. Windows platforms are accepted and
  ignored by the script.
* `name`: the project name. Defaults to the app's package name.
* `repo`: the GitHub repository, `owner/name`. Defaults to the one in the
  app's `package.repository` when that is a GitHub URL.
* `version`: the release tag format, `semver` (default), `dated` or `any`.
* `windows`: `zip` (default) tells Windows users to download the zip from
  the releases, `none` leaves Windows out, and a table
  `{ note = [...], hint = "..." }` gives the header lines and the error hint.
* `binary`: the installed binary, when it is not named after the project.
* `detect`: operating systems to recognise without a release for them.
* `os_note`: a note added to the error for unsupported operating systems.
* `asset_prefix`: only pick release assets prefixed with `<name>-`.
* `tag_prefix`: the name release tags may be prefixed with, as in
  `<tag_prefix>-0.1.4`. Defaults to `name`.

`name` and `repo` are required when the build has no Rust app; the error
names the missing key.

## The prebuilt module

The package ships `module.wasm`, which trug uses for registry and git
dependencies so sites need no `wasm32-unknown-unknown` target. A `path`
dependency always builds from source. Rebuild the file before every
`cargo publish`, from the repository root:

```sh
cargo build -p reinstallme-trug --lib --target wasm32-unknown-unknown --profile trug-module
cp target/wasm32-unknown-unknown/trug-module/reinstallme_trug.wasm trug/module.wasm
```

The `trug-module` profile in the workspace manifest matches the release
profile trug builds modules with (`opt-level = "s"`, `lto`, one codegen
unit).

[trug]: https://crates.io/crates/trug
[reinstallme]: https://crates.io/crates/reinstallme
