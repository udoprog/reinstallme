#!/bin/sh
# Installs the latest prebuilt mediavert (`mediavert`, `bookvert`, `audiovert`) into ${MEDIAVERT_INSTALL_DIR:-$HOME/.local/bin}.
#
#   curl -fsSL https://udoprog.github.io/mediavert/install.sh | sh
#
# MEDIAVERT_VERSION pins a release (the tag, e.g. 0.1.0) instead of the latest.
# Windows is not supported by this script; download the zip from the releases.

set -eu

repo="udoprog/mediavert"
api="https://api.github.com/repos/$repo/releases"

say() {
    printf '%s\n' "mediavert-install: $*"
}

die() {
    printf '%s\n' "mediavert-install: error: $*" >&2
    exit 1
}

# Prints the <arch>-<os> pair for this machine, or fails.
detect_platform() {
    os=$(uname -s)
    machine=$(uname -m)

    case "$os" in
    Linux) os=linux ;;
    Darwin) os=macos ;;
    MINGW* | MSYS* | CYGWIN*) die "this script does not support Windows; use the zip from https://github.com/$repo/releases" ;;
    *) die "no prebuilt mediavert for $machine-$os" ;;
    esac

    case "$machine" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "no prebuilt mediavert for $machine-$os" ;;
    esac

    # The platforms releases are built for.
    case "$arch-$os" in
    x86_64-linux | aarch64-macos) ;;
    *) die "no prebuilt mediavert for $arch-$os" ;;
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
# JSON on stdin: the first named mediavert-...-<platform>.tar.gz, or when there is
# none, the first for the platform.
pick_asset() {
    grep -o '"browser_download_url": *"[^"]*"' |
        sed 's/^[^:]*: *"//; s/"$//' |
        awk -F / -v suffix="-$1.tar.gz" '
            function is_archive(name,    start) {
                start = length(name) - length(suffix) + 1
                return start > 0 && substr(name, start) == suffix
            }
            !is_archive($NF) { next }
            index($NF, "mediavert-") == 1 && is_archive(substr($NF, length("mediavert-"))) {
                print
                found = 1
                exit
            }
            other == "" { other = $0 }
            END { if (!found && other != "") print other }
        '
}

# Picks the newest release's tag from release list JSON on stdin, skipping
# pre-releases: the highest version tagged mediavert-<version>, or when there is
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
            tag ~ /^mediavert-v?[0-9]+([.+-]|$)/ {
                version = tag
                sub(/^mediavert-/, "", version)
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
    dir=${MEDIAVERT_INSTALL_DIR:-$HOME/.local/bin}
    version=${MEDIAVERT_VERSION:-}

    while [ "$dir" != / ] && [ "$dir" != "${dir%/}" ]; do
        dir=${dir%/}
    done

    if [ -n "$version" ]; then
        say "looking up release $version"

        # A version may be tagged with the prefix or without it, and with a v.
        case "$version" in
        mediavert-*) set -- "$version" ;;
        v*) set -- "mediavert-$version" "$version" ;;
        *) set -- "mediavert-$version" "mediavert-v$version" "$version" "v$version" ;;
        esac
    else
        say "looking up the latest release"
        releases=$(fetch "$api?per_page=100") || die "could not read $api"
        tag=$(printf '%s\n' "$releases" | pick_tag) || true
        [ -n "$tag" ] || die "no release of mediavert found in $repo"
        set -- "$tag"
    fi

    release=
    for tag in "$@"; do
        release=$(fetch "$api/tags/$tag" 2>/dev/null) && break
        release=
    done

    [ -n "$release" ] || die "could not read release ${version:-$tag} from $api/tags"
    url=$(printf '%s\n' "$release" | pick_asset "$platform") || true
    [ -n "$url" ] || die "no prebuilt mediavert for $platform in release $tag"

    tmp=
    stage=
    trap cleanup EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    tmp=$(mktemp -d)

    say "downloading $url"
    fetch "$url" "$tmp/mediavert.tar.gz" || die "download failed"
    mkdir "$tmp/extract"
    tar -xzf "$tmp/mediavert.tar.gz" -C "$tmp/extract" || die "could not unpack the archive"
    [ -f "$tmp/extract/mediavert" ] || die "archive has no mediavert binary"

    # Staged inside $dir, so that renaming replaces each binary in one step.
    mkdir -p "$dir" || die "could not create $dir"
    stage=$(mktemp -d "$dir/.mediavert-install.XXXXXX") || die "could not write to $dir"

    for bin in mediavert bookvert audiovert; do
        [ -f "$tmp/extract/$bin" ] || continue
        [ ! -d "$dir/$bin" ] || die "$dir/$bin is a directory"
        cp "$tmp/extract/$bin" "$stage/$bin" || die "could not write to $dir"
        chmod +x "$stage/$bin"
    done

    for bin in mediavert bookvert audiovert; do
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
