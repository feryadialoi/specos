#!/bin/sh
# Install or remove SpecOS: the specos binary and its Claude Code plugin.
#
#   curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh
#
# Downloads the latest prebuilt binary for this machine and checks its SHA-256 sum. With
# --build, or on a machine with no prebuilt binary, it downloads the source archive of main
# (no git clone) and builds it with cargo. Then it adds the plugin specos@specos to Claude Code.

set -eu

REPO="https://github.com/feryadialoi/specos"
MARKETPLACE_SOURCE="feryadialoi/specos"
PLUGIN="specos@specos"
MARKETPLACE="specos"
DIR="${SPECOS_INSTALL_DIR:-$HOME/.local/bin}"
BUILD=0
PLUGIN_ON=1
UNINSTALL=0

usage() {
    cat <<'USAGE'
Install SpecOS: the specos binary and its Claude Code plugin (hooks and MCP server).

  curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh
  curl -fsSL .../install.sh | sh -s -- --build        build main from source with cargo
  curl -fsSL .../install.sh | sh -s -- --dir DIR      install into DIR (default ~/.local/bin)
  curl -fsSL .../install.sh | sh -s -- --no-plugin    leave Claude Code alone
  curl -fsSL .../install.sh | sh -s -- --uninstall    remove the plugin and the binary

SPECOS_INSTALL_DIR sets the folder too. specos runs tests through CodeOS
(https://github.com/feryadialoi/codeos), and Bend laws through Bend (bend-lang.com).
USAGE
}

while [ $# -gt 0 ]; do
    case "$1" in
        --build) BUILD=1 ;;
        --no-plugin) PLUGIN_ON=0 ;;
        --uninstall) UNINSTALL=1 ;;
        --dir) shift; DIR="${1:?--dir needs a folder}" ;;
        -h|--help) usage; exit 0 ;;
        *) echo "specos install: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done

say() { printf '%s\n' "$*"; }
die() { printf 'specos install: %s\n' "$*" >&2; exit 1; }

has_marketplace() { claude plugin marketplace list 2>/dev/null | grep -Eq "[[:space:]]${MARKETPLACE}[[:space:]]*$"; }
has_plugin() { claude plugin list 2>/dev/null | grep -Fq "$PLUGIN"; }

if [ "$UNINSTALL" = 1 ]; then
    if command -v claude >/dev/null 2>&1; then
        claude plugin uninstall "$PLUGIN" >/dev/null 2>&1 && say "removed the plugin $PLUGIN" || true
        if has_marketplace; then
            claude plugin marketplace remove "$MARKETPLACE" >/dev/null 2>&1 && say "removed the marketplace $MARKETPLACE" || true
        fi
    fi
    if [ -f "$DIR/specos" ]; then rm -f "$DIR/specos" && say "removed $DIR/specos"; fi
    say "done; the specs/ folders in your projects stay"
    exit 0
fi

command -v curl >/dev/null 2>&1 || die "curl is needed"
command -v tar >/dev/null 2>&1 || die "tar is needed"

# The release target of this machine, or nothing when no binary is built for it.
target() {
    case "$(uname -s)-$(uname -m)" in
        Darwin-arm64) echo aarch64-apple-darwin ;;
        Darwin-x86_64) echo x86_64-apple-darwin ;;
        Linux-x86_64) echo x86_64-unknown-linux-musl ;;
        Linux-aarch64|Linux-arm64) echo aarch64-unknown-linux-musl ;;
    esac
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

# Puts the file $1 at $DIR/specos through a rename, so a running copy keeps its old file.
place() {
    mkdir -p "$DIR"
    cp "$1" "$DIR/specos.new" && chmod 755 "$DIR/specos.new" && mv -f "$DIR/specos.new" "$DIR/specos"
}

# The newest release's binary for target $1. A release publishes every binary at once, but some
# older ones (v0.1.6) never got their Mac binaries: when the newest release has none for this
# machine, the newest one that has one is used. Without the API (rate limited, offline) it is the
# latest release's.
asset_url() {
    api="https://api.github.com/repos/${REPO#https://github.com/}/releases?per_page=10"
    found=$(curl -fsSL "$api" 2>/dev/null | grep -o "\"browser_download_url\": *\"[^\"]*/specos-$1\.tar\.gz\"" | head -n 1 | sed 's/.*"\(http[^"]*\)"$/\1/')
    if [ -n "$found" ]; then echo "$found"; else echo "$REPO/releases/latest/download/specos-$1.tar.gz"; fi
}

# The newest release binary for this machine, checked against its sum. Fails, changing
# nothing, when there is none or it does not match.
download() {
    t=$(target)
    url=$(asset_url "$t")
    say "downloading $url"
    if ! curl -fsSL "$url" -o "$TMP/release.tar.gz" 2>/dev/null || ! curl -fsSL "$url.sha256" -o "$TMP/sum" 2>/dev/null; then
        say "no release has a specos-$t binary yet (its build may still be running)"
        return 1
    fi
    [ "$(sha256 "$TMP/release.tar.gz")" = "$(cut -d' ' -f1 < "$TMP/sum")" ] || { say "checksum mismatch, not installing it"; return 1; }
    tar -xzf "$TMP/release.tar.gz" -C "$TMP"
    place "$TMP/specos"
}

# Builds main from its source archive (a tarball, not a git clone).
build() {
    command -v cargo >/dev/null 2>&1 || die "cargo is needed to build: install Rust from https://rustup.rs"
    url="$REPO/archive/refs/heads/main.tar.gz"
    say "downloading $url"
    curl -fsSL "$url" -o "$TMP/src.tar.gz" || die "download failed"
    mkdir -p "$TMP/src"
    tar -xzf "$TMP/src.tar.gz" -C "$TMP/src" --strip-components 1
    say "building"
    CARGO_INCREMENTAL=0 cargo build --locked --release --manifest-path "$TMP/src/Cargo.toml" --target-dir "$TMP/target"
    place "$TMP/target/release/specos"
}

# Builds only when asked, or on a machine no binary is made for.
if [ "$BUILD" = 1 ]; then
    build
elif [ -z "$(target)" ]; then
    say "no prebuilt binary for $(uname -s) $(uname -m), building from source"
    build
elif ! download; then
    die "nothing installed; try again in a few minutes (or --build to compile it here)"
fi

say "installed $DIR/specos ($("$DIR/specos" --version))"

# The plugin: the MCP server, which runs `specos` from PATH (its hooks are off for now).
if [ "$PLUGIN_ON" = 1 ]; then
    if command -v claude >/dev/null 2>&1; then
        if has_marketplace; then
            claude plugin marketplace update "$MARKETPLACE" >/dev/null 2>&1 || true
        else
            claude plugin marketplace add "$MARKETPLACE_SOURCE" >/dev/null 2>&1 || true
        fi
        # plugin.json has no version, so the plugin is versioned by its commit: update brings an
        # installed plugin to this release, and a hook a release no longer ships goes with it.
        if has_plugin; then
            plugin_step=update
        else
            plugin_step=install
        fi
        if claude plugin "$plugin_step" "$PLUGIN" >/dev/null 2>&1; then
            say "plugin: Claude Code plugin $PLUGIN (restart Claude Code or run /reload-plugins)"
        else
            say "plugin: could not install it; in Claude Code run /plugin marketplace add $MARKETPLACE_SOURCE, then /plugin install $PLUGIN"
        fi
    else
        say "plugin: Claude Code not found; run this again once it is installed"
    fi
fi

command -v codeos >/dev/null 2>&1 || say "note: specos runs tests through CodeOS; install it: curl -fsSL https://raw.githubusercontent.com/feryadialoi/codeos/main/install.sh | sh"
# An older install built with cargo would shadow or be shadowed by this one.
if [ -x "$HOME/.cargo/bin/specos" ] && [ "$HOME/.cargo/bin" != "$DIR" ]; then
    say "note: an older specos is in ~/.cargo/bin; remove it with: cargo uninstall specos"
fi
case ":$PATH:" in
    *":$DIR:"*) ;;
    *) say "note: $DIR is not on PATH; add it, for example: export PATH=\"$DIR:\$PATH\"" ;;
esac
