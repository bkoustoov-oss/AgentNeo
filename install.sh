#!/usr/bin/env sh
# AgentNeo cross-platform installer (Linux / macOS)
# Usage: curl -fsSL https://raw.githubusercontent.com/Koustoov/AgentNeo/main/install.sh | sh
set -eu

REPO="bkoustoov-oss/AgentNeo"
INSTALL_DIR="${AGENTNEO_INSTALL_DIR:-$HOME/.agentneo}"
BIN_DIR="$INSTALL_DIR/bin"
SRC_DIR="$INSTALL_DIR/src"

echo "[AgentNeo] Installing to $INSTALL_DIR ..."
mkdir -p "$BIN_DIR"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS-$ARCH" in
  Linux-x86_64)   TARGET="x86_64-unknown-linux-gnu" ;;
  Linux-aarch64)  TARGET="aarch64-unknown-linux-gnu" ;;
  Darwin-x86_64)  TARGET="x86_64-apple-darwin" ;;
  Darwin-arm64)   TARGET="aarch64-apple-darwin" ;;
  *)              TARGET="" ;;
esac

RELEASE_URL="https://github.com/$REPO/releases/latest/download/agentneo-$TARGET.tar.gz"

if [ -n "$TARGET" ] && command -v curl >/dev/null 2>&1; then
  if curl -fsSL "$RELEASE_URL" -o "$INSTALL_DIR/agentneo.tar.gz" 2>/dev/null; then
    tar -xzf "$INSTALL_DIR/agentneo.tar.gz" -C "$BIN_DIR"
    chmod +x "$BIN_DIR/agentneo"
    rm -f "$INSTALL_DIR/agentneo.tar.gz"
    echo "[AgentNeo] Installed prebuilt binary to $BIN_DIR/agentneo"
  fi
fi

if [ ! -x "$BIN_DIR/agentneo" ]; then
  echo "[AgentNeo] Prebuilt binary not available for $OS-$ARCH; building from source..."
  if ! command -v cargo >/dev/null 2>&1; then
    echo "[AgentNeo] Rust/Cargo not found. Installing rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    . "$HOME/.cargo/env"
  fi
  rm -rf "$SRC_DIR"
  git clone --depth 1 "https://github.com/$REPO.git" "$SRC_DIR"
  (cd "$SRC_DIR" && cargo build --release)
  cp "$SRC_DIR/target/release/agentneo" "$BIN_DIR/agentneo"
  chmod +x "$BIN_DIR/agentneo"
fi

echo "[AgentNeo] Done! Run:"
echo "  export PATH=\"$BIN_DIR:\$PATH\""
echo "  agentneo gui --port 8420"
