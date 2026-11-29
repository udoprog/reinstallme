#!/bin/sh
# Installs the latest prebuilt ptscan into ${PTSCAN_INSTALL_DIR:-$HOME/.local/bin}.
#
#   curl -fsSL https://udoprog.github.io/ptscan/install.sh | sh
#
# PTSCAN_VERSION pins a release (the tag, e.g. 0.1.0) instead of the latest.
# Windows is not supported by this script; download the zip from the releases.

set -eu

repo="udoprog/ptscan"
api="https://api.github.com/repos/$repo/releases"

say() {
    printf '%s\n' "ptscan-install: $*"
}

die() {
    printf '%s\n' "ptscan-install: error: $*" >&2
    exit 1
}

# Prints the <arch>-<os> pair for this machine, or fails.
detect_platform() {
    os=$(uname -s)
    machine=$(uname -m)

    case "$os" in
    Linux) os=linux ;;
    Darwin) os=macos ;;
    MINGW* | MSYS* | CYGWIN*) die "this script does not support Windows; download the zip from https://github.com/$repo/releases" ;;
    *) die "no prebuilt ptscan for $machine-$os" ;;
    esac

    case "$machine" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "no prebuilt ptscan for $machine-$os" ;;
    esac

    # The platforms releases are built for.
    case "$arch-$os" in
    x86_64-linux) ;;
    *) die "no prebuilt ptscan for $arch-$os" ;;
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

# Picks the download URL ending in -<platform>.tar.gz from release JSON on stdin.
pick_asset() {
    grep -o '"browser_download_url": *"[^"]*"' |
        sed 's/^[^:]*: *"//; s/"$//' |
        grep -e "ptscan-.*-$1\\.tar\\.gz\$" |
        head -n 1
}

# Picks the newest release's tag from release list JSON on stdin, skipping
# pre-releases: the first tagged ptscan-<version>, or when there is none,
# the first tagged with a bare version. Other packages' releases are skipped.
pick_tag() {
    grep -o -e '"tag_name": *"[^"]*"' -e '"prerelease": *[a-z]*' |
        awk -F '"' '
            $2 == "tag_name" { tag = $4 }
            $2 != "prerelease" || $3 !~ /false/ { next }
            tag ~ /^ptscan-v?[0-9]/ { print tag; found = 1; exit }
            bare == "" && tag ~ /^v?[0-9]/ { bare = tag }
            END { if (!found && bare != "") print bare }
        '
}

# main
command -v tar >/dev/null 2>&1 || die "need tar"
command -v curl >/dev/null 2>&1 || command -v wget >/dev/null 2>&1 || die "need curl or wget"

platform=$(detect_platform)
dir=${PTSCAN_INSTALL_DIR:-$HOME/.local/bin}
version=${PTSCAN_VERSION:-}

if [ -n "$version" ]; then
    say "looking up release $version"

    # A bare version may be tagged with the prefix or without it.
    case "$version" in
    ptscan-*) set -- "$version" ;;
    *) set -- "ptscan-$version" "$version" ;;
    esac
else
    say "looking up the latest release"
    releases=$(fetch "$api?per_page=100") || die "could not read $api"
    tag=$(printf '%s\n' "$releases" | pick_tag) || true
    [ -n "$tag" ] || die "no release of ptscan found in $repo"
    set -- "$tag"
fi

release=
for tag in "$@"; do
    release=$(fetch "$api/tags/$tag" 2>/dev/null) && break
    release=
done

[ -n "$release" ] || die "could not read release ${version:-$tag} from $api/tags"
url=$(printf '%s\n' "$release" | pick_asset "$platform") || true
[ -n "$url" ] || die "no prebuilt ptscan for $platform in release $tag"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading $url"
fetch "$url" "$tmp/ptscan.tar.gz" || die "download failed"
tar -xzf "$tmp/ptscan.tar.gz" -C "$tmp" ptscan || die "archive has no ptscan binary"

mkdir -p "$dir"
mv "$tmp/ptscan" "$dir/ptscan"
chmod +x "$dir/ptscan"
say "installed $dir/ptscan"

case ":$PATH:" in
*":$dir:"*) ;;
*) say "warning: $dir is not on your PATH; add it to your shell profile" ;;
esac
