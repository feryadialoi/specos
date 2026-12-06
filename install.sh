#!/usr/bin/env bash
# Install or remove SpecOS: the `specos` binary and the Claude Code plugin.
#
#   ./install.sh               from a clone: build this checkout
#   curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | bash
#                              without a clone: build from GitHub
#   ./install.sh --uninstall   remove the plugin, the marketplace and the binary
set -euo pipefail

REPO="feryadialoi/specos"
PLUGIN="specos@specos"
MARKETPLACE="specos"

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 not found. $2"; }

# The checkout this script lives in, or empty when piped from curl.
here=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
  dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  [ -f "$dir/Cargo.toml" ] && [ -d "$dir/.claude-plugin" ] && here="$dir"
fi

has_marketplace() { claude plugin marketplace list 2>/dev/null | grep -Eq "[[:space:]]${MARKETPLACE}[[:space:]]*$"; }

uninstall() {
  need claude "Install Claude Code first: https://claude.com/claude-code"
  say "Removing the plugin"
  claude plugin uninstall "$PLUGIN" || true
  if has_marketplace; then
    say "Removing the marketplace"
    claude plugin marketplace remove "$MARKETPLACE" || true
  fi
  if command -v cargo >/dev/null 2>&1; then
    say "Removing the binary"
    cargo uninstall specos || true
  fi
  say "Done. Your specs/ folders stay in your projects."
}

install() {
  need cargo "Install Rust first: https://rustup.rs"
  need claude "Install Claude Code first: https://claude.com/claude-code"

  if [ -n "$here" ]; then
    say "Building specos from $here"
    cargo install --locked --path "$here"
    source="$here"
  else
    say "Building specos from github.com/$REPO"
    cargo install --locked --git "https://github.com/$REPO"
    source="$REPO"
  fi

  if has_marketplace; then
    say "Updating the marketplace"
    claude plugin marketplace update "$MARKETPLACE"
  else
    say "Adding the marketplace ($source)"
    claude plugin marketplace add "$source"
  fi

  say "Installing the plugin"
  claude plugin install "$PLUGIN" || claude plugin update "$PLUGIN"

  say "Installed $(specos --version)."
  command -v codeos >/dev/null 2>&1 || echo "Note: specos runs tests through CodeOS. Install it: https://github.com/feryadialoi/codeos"
  echo "Restart Claude Code (or run /reload-plugins), then write a spec: specos new <name>"
}

case "${1:-}" in
  "") install ;;
  --uninstall) uninstall ;;
  -h|--help)
    cat <<EOF
Install or remove SpecOS: the specos binary and the Claude Code plugin.

  ./install.sh               from a clone: build this checkout
  curl -fsSL https://raw.githubusercontent.com/$REPO/main/install.sh | bash
                             without a clone: build from GitHub
  ./install.sh --uninstall   remove the plugin, the marketplace and the binary
EOF
    ;;
  *) die "unknown option: $1 (use --uninstall or --help)" ;;
esac
