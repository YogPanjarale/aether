#!/bin/sh
# Installs the Aether compiler from a GitHub release (DISTRIBUTION.md, D4):
#
#   curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
#
# `usage` below says what it does and which variables it reads. Everything
# is in functions, and `main` is called on the last line, so a download of
# this script that is cut off runs nothing.
#
# dist/install-test.sh tests it, offline.
set -eu

repo=YogPanjarale/aether
min_glibc=2.39

usage() {
    cat <<'EOF'
Installs the Aether compiler (Linux x86-64, glibc 2.39 or later).

  curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh

It downloads the newest release, pre-releases included, checks its SHA-256
and unpacks it. It never runs sudo and never edits your shell's profile: it
prints the line to add to PATH.

Variables:
  AETHER_VERSION   the version to install, such as 0.0.1 (default: the newest)
  AETHER_HOME      where to install (default: ~/.aether)

What it makes in AETHER_HOME:
  versions/aether-<version>-linux-x86_64/   one folder per version
  current                                   a link to the version in use

Running it again installs a newer release next to the old one, or switches
to the version in AETHER_VERSION. It doesn't download a version it has.

To uninstall, delete those two, and the PATH line you added:
  rm -rf ~/.aether/versions ~/.aether/current

Options:
  -h, --help       print this (through a pipe: `| sh -s -- --help`)
EOF
}

say() { printf '%s\n' "$*"; }

die() {
    printf 'error: %s\n' "$1" >&2
    shift
    for line in "$@"; do printf '  %s\n' "$line" >&2; done
    exit 1
}

have() { command -v "$1" >/dev/null 2>&1; }

check_platform() {
    os=$(uname -s)
    cpu=$(uname -m)
    case "$os" in
        Linux) ;;
        Darwin)
            die "Aether isn't available for macOS yet." \
                "Releases are for Linux x86-64 only."
            ;;
        MINGW* | MSYS* | CYGWIN* | Windows*)
            die "the Aether compiler doesn't run on Windows itself yet; use WSL." \
                "In PowerShell: wsl --install -d Ubuntu-24.04" \
                "Then run this installer again inside Ubuntu. From there," \
                "\`aether build --target windows\` makes programs for Windows."
            ;;
        *) die "there is no Aether release for $os, only for Linux x86-64." ;;
    esac
    case "$cpu" in
        x86_64 | amd64) ;;
        *) die "there is no Aether release for Linux on $cpu, only on x86-64." ;;
    esac
}

# Prints the glibc version, such as 2.39, or nothing if there's no glibc.
glibc_version() {
    v=$(getconf GNU_LIBC_VERSION 2>/dev/null | sed -n 's/^glibc \([0-9][0-9]*\.[0-9][0-9]*\).*/\1/p') || v=
    if [ -z "$v" ]; then
        # musl's ldd names itself and has no "GNU" or "GLIBC" in its output.
        v=$(ldd --version 2>/dev/null | sed -n '1{/GNU\|GLIBC/s/.* \([0-9][0-9]*\.[0-9][0-9]*\).*/\1/p;}') || v=
    fi
    printf '%s' "$v"
}

check_glibc() {
    glibc=$(glibc_version)
    [ -n "$glibc" ] || die "can't find glibc, the GNU C library, on this system." \
        "The compiler needs glibc $min_glibc or later. Distributions built on musl," \
        "such as Alpine, can't run it. Nothing was downloaded."
    major=${glibc%%.*}
    minor=${glibc#*.}
    if [ "$major" -lt "${min_glibc%%.*}" ] ||
        { [ "$major" -eq "${min_glibc%%.*}" ] && [ "$minor" -lt "${min_glibc#*.}" ]; }; then
        die "this system has glibc $glibc, and the compiler needs $min_glibc or later." \
            "glibc comes with the distribution, so it can't be upgraded by itself." \
            "Use Ubuntu 24.04, on its own, in a container, or in WSL" \
            "(wsl --install -d Ubuntu-24.04), or build the compiler from source" \
            "(DEVELOPING.md). Nothing was downloaded."
    fi
}

check_tools() {
    if have curl; then
        fetcher=curl
    elif have wget; then
        fetcher=wget
    else
        die "this needs curl or wget." "On Ubuntu: sudo apt install curl"
    fi
    have tar || die "this needs tar." "On Ubuntu: sudo apt install tar"
    have xz || die "this needs xz, to unpack the archive." "On Ubuntu: sudo apt install xz-utils"
    have sha256sum || die "this needs sha256sum, to check the download." \
        "On Ubuntu: sudo apt install coreutils"
}

# fetch <url>: writes it to standard output.
fetch() {
    if [ "$fetcher" = curl ]; then
        curl -fsSL --proto-redir '=https' "$1"
    else
        wget -qO- "$1"
    fi
}

# fetch_file <url> <file>: with a progress bar on a terminal.
fetch_file() {
    if [ "$fetcher" = wget ]; then
        wget -qO "$2" "$1"
    elif [ -t 2 ]; then
        curl -fL --progress-bar --proto-redir '=https' -o "$2" "$1"
    else
        curl -fsSL --proto-redir '=https' -o "$2" "$1"
    fi
}

# Prints the newest release's version. GitHub's `releases/latest` leaves out
# pre-releases, and every version below 1.0 is one, so this reads the list of
# releases, newest first, and takes the first with an archive for this
# platform. Without a token GitHub answers 60 API requests an hour per
# address, so if that fails it reads the releases' Atom feed, which has no
# file names but no such limit.
newest_version() {
    list=$(fetch "$api_url" 2>/dev/null) || list=
    v=$(printf '%s\n' "$list" |
        grep -o "\"browser_download_url\": *\"[^\"]*/aether-[^/\"]*-$platform\.tar\.xz\"" |
        sed -n "1s|.*/aether-\(.*\)-$platform\.tar\.xz\"|\1|p") || v=
    if [ -z "$v" ]; then
        list=$(fetch "$feed_url" 2>/dev/null) || list=
        v=$(printf '%s\n' "$list" | grep -o 'releases/tag/v[0-9][^"]*"' |
            sed -n '1s|releases/tag/v\(.*\)"|\1|p') || v=
    fi
    printf '%s' "$v"
}

cleanup() {
    # Only ever the folder mktemp made for this run.
    if [ -n "$tmp" ]; then rm -rf "$tmp"; fi
}

# download <name> <destination folder>: fetches, checks and unpacks an
# archive in a temporary folder, then moves it into place. The move is a
# rename on one file system, so the destination is complete or absent.
download() {
    tmp=$(mktemp -d "$home/.install.XXXXXX") || die "can't write to $home"
    url="$base_url/v$version/$1.tar.xz"
    say "Downloading $url"
    fetch_file "$url.sha256" "$tmp/sha256" ||
        die "can't download $url.sha256" \
            "Check the network, and that the version exists:" \
            "https://github.com/$repo/releases"
    fetch_file "$url" "$tmp/archive.tar.xz" || die "can't download $url"

    want=$(sed -n '1s/^\([0-9a-f]*\).*/\1/p' "$tmp/sha256")
    [ "${#want}" -eq 64 ] || die "$url.sha256 doesn't hold a SHA-256 checksum." "Nothing was installed."
    got=$(sha256sum <"$tmp/archive.tar.xz")
    got=${got%% *}
    [ "$got" = "$want" ] || die "the archive's checksum is wrong, so it wasn't installed." \
        "expected $want" \
        "got      $got" \
        "The download may be damaged: run this again. If it keeps happening, report it:" \
        "https://github.com/$repo/issues"
    say "Checksum is right."

    mkdir "$tmp/unpacked"
    # As root, tar would otherwise give the files to the build machine's user.
    tar --no-same-owner -xJf "$tmp/archive.tar.xz" -C "$tmp/unpacked" || die "can't unpack the archive."
    [ -x "$tmp/unpacked/$1/bin/aether" ] || die "the archive has no $1/bin/aether." "Nothing was installed."
    mkdir -p "$home/versions"
    mv "$tmp/unpacked/$1" "$2" || die "can't move the compiler to $2"
}

# Runs the installed compiler, and explains what to do if it can't start.
check_runs() {
    if output=$("$1/bin/aether" --version 2>&1); then
        say "$output"
        return
    fi
    printf '%s\n' "$output" >&2
    missing=$(ldd "$1/bin/aether" 2>/dev/null | sed -n 's/^[[:space:]]*\([^ ]*\) => not found.*/\1/p') || missing=
    if [ -n "$missing" ]; then
        die "the compiler is unpacked, but these system libraries are missing:" \
            "$(printf '%s' "$missing" | tr '\n' ' ')" \
            "On Ubuntu 24.04, install them with" \
            "  sudo apt install libffi8 libzstd1 libxml2" \
            "then run this installer again. It won't download the compiler again." \
            "Other distributions may not have these versions; Ubuntu 24.04 does."
    fi
    die "the compiler is unpacked in $1, but it doesn't run." \
        "To download it again, delete that folder and run this installer again."
}

print_path() {
    bin="$home/current/bin"
    say ""
    say "Installed in $dest"
    case ":$PATH:" in
        *":$bin:"*) say "$bin is already on PATH." ;;
        *)
            say "Add it to PATH with this line, in ~/.bashrc or ~/.zshrc to keep it:"
            say ""
            say "  export PATH=\"$bin:\$PATH\""
            ;;
    esac
    say ""
    say "Then: aether new hello_sat && cd hello_sat && aether sim --for 3s"
    say "To uninstall: rm -rf \"$home/versions\" \"$link\", and remove the PATH line."
}

main() {
    case "${1:-}" in
        "") ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option: $1" "--help lists what this takes." ;;
    esac

    platform=linux-x86_64
    # For dist/install-test.sh: where the releases are, and the lists of them.
    base_url=${AETHER_BASE_URL:-https://github.com/$repo/releases/download}
    api_url=${AETHER_API_URL:-https://api.github.com/repos/$repo/releases}
    feed_url=${AETHER_FEED_URL:-https://github.com/$repo/releases.atom}

    check_platform
    check_glibc
    check_tools

    home=${AETHER_HOME:-${HOME:+$HOME/.aether}}
    [ -n "$home" ] || die "HOME isn't set; set AETHER_HOME to the folder to install in."
    # PATH needs a full path.
    case "$home" in
        /*) ;;
        *) home=$(pwd)/$home ;;
    esac
    link="$home/current"
    # Only replace a link this script made.
    if [ -L "$link" ]; then
        case "$(readlink "$link")" in
            versions/aether-*) ;;
            *) die "$link is a link this installer didn't make." "Move it, or set AETHER_HOME to another folder." ;;
        esac
    elif [ -e "$link" ]; then
        die "$link exists, and this installer didn't make it." "Move it, or set AETHER_HOME to another folder."
    fi

    version=${AETHER_VERSION:-}
    if [ -z "$version" ]; then
        version=$(newest_version)
        [ -n "$version" ] || die "can't find the newest release on GitHub." \
            "Check the network, or name a version: AETHER_VERSION=0.0.1" \
            "The releases are at https://github.com/$repo/releases"
    fi
    version=${version#v}
    # It becomes part of a path and a URL.
    case "$version" in
        [0-9]*) ;;
        *) die "\`$version\` isn't a version, such as 0.0.1." ;;
    esac
    case "$version" in
        *[!0-9A-Za-z.+-]*) die "\`$version\` isn't a version, such as 0.0.1." ;;
    esac

    name="aether-$version-$platform"
    dest="$home/versions/$name"
    tmp=
    trap cleanup EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM

    if [ -d "$dest" ]; then
        say "Aether $version is already in $dest"
    else
        mkdir -p "$home" || die "can't make $home"
        download "$name" "$dest"
    fi
    # Before the link changes, so `current` keeps pointing at a compiler
    # that works.
    check_runs "$dest"
    ln -sfn "versions/$name" "$link" || die "can't make the link $link"
    print_path
}

main "$@"
