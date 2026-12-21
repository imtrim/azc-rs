#!/bin/sh
# Installs the latest azc release for Linux x86_64.
# AZC_INSTALL_DIR changes the target directory (default: ~/.local/bin).
set -eu

repo=imtrim/azc-rs
asset=azc-x86_64-unknown-linux-musl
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

main() {
    [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] ||
        fail "there is no binary for $(uname -s) $(uname -m), build from source: https://github.com/$repo#install"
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

    echo "azc $tag"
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
