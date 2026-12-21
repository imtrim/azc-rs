#!/bin/sh
# Installs the latest azc release on Linux and macOS (x86_64 and arm64).
# AZC_INSTALL_DIR changes the target directory (default: ~/.local/bin).
set -eu

repo=imtrim/azc-rs
tmp=

fail() {
    echo "azc: $*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || fail "$1 is required"
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

target() {
    os=$(uname -s)
    arch=$(uname -m)
    if [ "$os" = Darwin ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
        arch=arm64
    fi
    case $arch in
        x86_64 | amd64) cpu=x86_64 ;;
        aarch64 | arm64) cpu=aarch64 ;;
        *) cpu= ;;
    esac
    case $cpu:$os in
        ?*:Linux) echo "$cpu-unknown-linux-musl" ;;
        ?*:Darwin) echo "$cpu-apple-darwin" ;;
        *:MINGW* | *:MSYS* | *:CYGWIN*) fail "on Windows download azc.exe: https://github.com/$repo#install" ;;
        *) fail "there is no binary for $os $arch, build from source: https://github.com/$repo#install" ;;
    esac
}

main() {
    asset=azc-$(target)
    need curl
    need awk
    command -v sha256sum >/dev/null 2>&1 || need shasum

    release=$(curl -fsSL --proto '=https' "https://api.github.com/repos/$repo/releases/latest") ||
        fail "cannot get the latest release from GitHub"
    tag=$(printf '%s\n' "$release" | tr ',' '\n' | awk -F '"' '/"tag_name":/ { print $4; exit }')
    expected=$(printf '%s\n' "$release" | tr ',' '\n' | awk -F '"' -v asset="$asset" '
        /"name":/ { found = ($(NF - 1) == asset) }
        found && /"digest":/ { sub(/^sha256:/, "", $4); print $4; exit }')
    case $tag in v[0-9]*) ;; *) fail "unexpected answer from GitHub" ;; esac
    printf '%s\n' "$expected" | grep -Eqx '[0-9a-f]{64}' || fail "GitHub has no SHA-256 for $asset $tag"

    echo "azc $tag ($asset)"
    echo "release  https://github.com/$repo/releases/tag/$tag"
    echo "sha256   $expected"

    dir=${AZC_INSTALL_DIR:-$HOME/.local/bin}
    mkdir -p "$dir"
    tmp=$(mktemp "$dir/.azc.XXXXXX")
    trap 'rm -f "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    curl -fL --progress-bar --proto '=https' -o "$tmp" "https://github.com/$repo/releases/download/$tag/$asset" ||
        fail "download failed"

    actual=$(sha256 "$tmp")
    [ "$actual" = "$expected" ] || fail "checksum mismatch, nothing was installed (got $actual)"
    chmod 755 "$tmp"
    mv -f "$tmp" "$dir/azc"
    echo "checksum ok, installed to $dir/azc"

    case ":$PATH:" in
        *":$dir:"*) echo "run: azc" ;;
        *) echo "$dir is not in PATH, add it or run: $dir/azc" ;;
    esac
}

main "$@"
