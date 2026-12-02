#!/usr/bin/env sh
# AgentNeo cross-platform self-bootstrapping installer (Linux / macOS)
# Usage: curl -fsSL https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.sh | sh
set -eu

REPO="bkoustoov-oss/AgentNeo"
INSTALL_DIR="${AGENTNEO_INSTALL_DIR:-$HOME/.agentneo}"
BIN_DIR="$INSTALL_DIR/bin"
SRC_DIR="$INSTALL_DIR/src"

echo "[AgentNeo] Installing to $INSTALL_DIR ..."
mkdir -p "$BIN_DIR"

run_priv() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo "$@"
  else
    "$@"
  fi
}

fetch_file() {
  url="$1"
  out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$out"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$out" "$url"
  else
    return 1
  fi
}

install_linux_pkg() {
  if command -v apt-get >/dev/null 2>&1; then
    run_priv apt-get update -y
    run_priv apt-get install -y "$@"
  elif command -v dnf >/dev/null 2>&1; then
    run_priv dnf install -y "$@"
  elif command -v yum >/dev/null 2>&1; then
    run_priv yum install -y "$@"
  elif command -v pacman >/dev/null 2>&1; then
    run_priv pacman -Sy --noconfirm "$@"
  elif command -v apk >/dev/null 2>&1; then
    run_priv apk add --no-cache "$@"
  elif command -v zypper >/dev/null 2>&1; then
    run_priv zypper --non-interactive install "$@"
  else
    return 1
  fi
}

ensure_prereqs() {
  OS_NAME="$(uname -s)"
  echo "[AgentNeo] Checking prerequisites for $OS_NAME..."

  if [ "$OS_NAME" = "Darwin" ]; then
    if ! xcode-select -p >/dev/null 2>&1; then
      echo "[AgentNeo] Installing Apple Xcode Command Line Tools..."
      xcode-select --install || true
    fi
    if ! command -v git >/dev/null 2>&1 && command -v brew >/dev/null 2>&1; then
      brew install git
    fi
  else
    missing=""
    command -v curl >/dev/null 2>&1 || missing="$missing curl"
    command -v git  >/dev/null 2>&1 || missing="$missing git"
    if ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1 && ! command -v clang >/dev/null 2>&1; then
      if command -v apt-get >/dev/null 2>&1; then
        missing="$missing build-essential"
      else
        missing="$missing gcc"
      fi
    fi
    if [ -n "$missing" ]; then
      echo "[AgentNeo] Installing missing system prerequisites:$missing"
      # shellcheck disable=SC2086
      install_linux_pkg $missing || {
        echo "[AgentNeo] Could not auto-install:$missing. Please install them and re-run."
        exit 1
      }
    fi
  fi

  if ! command -v cargo >/dev/null 2>&1; then
    echo "[AgentNeo] Rust/Cargo not found. Installing rustup toolchain..."
    fetch_file "https://sh.rustup.rs" "$INSTALL_DIR/rustup-init.sh"
    sh "$INSTALL_DIR/rustup-init.sh" -y --profile minimal
    rm -f "$INSTALL_DIR/rustup-init.sh"
    # shellcheck disable=SC1091
    [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
    export PATH="$HOME/.cargo/bin:$PATH"
  fi
}

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS-$ARCH" in
  Linux-x86_64)   TARGET="x86_64-unknown-linux-gnu" ;;
  Linux-aarch64)  TARGET="aarch64-unknown-linux-gnu" ;;
  Linux-arm64)    TARGET="aarch64-unknown-linux-gnu" ;;
  Darwin-x86_64)  TARGET="x86_64-apple-darwin" ;;
  Darwin-arm64)   TARGET="aarch64-apple-darwin" ;;
  *)              TARGET="" ;;
esac

RELEASE_URL="https://github.com/$REPO/releases/latest/download/agentneo-$TARGET.tar.gz"

if [ -n "$TARGET" ] && fetch_file "$RELEASE_URL" "$INSTALL_DIR/agentneo.tar.gz" 2>/dev/null; then
  tar -xzf "$INSTALL_DIR/agentneo.tar.gz" -C "$BIN_DIR"
  chmod +x "$BIN_DIR/agentneo"
  rm -f "$INSTALL_DIR/agentneo.tar.gz"
  echo "[AgentNeo] Installed prebuilt binary to $BIN_DIR/agentneo"
else
  echo "[AgentNeo] Prebuilt release not available for $OS-$ARCH; bootstrapping source build..."
  ensure_prereqs
  rm -rf "$SRC_DIR"
  git clone --depth 1 "https://github.com/$REPO.git" "$SRC_DIR"
  (cd "$SRC_DIR" && cargo build --release)
  cp "$SRC_DIR/target/release/agentneo" "$BIN_DIR/agentneo"
  chmod +x "$BIN_DIR/agentneo"
fi

# Add BIN_DIR to shell rc & optionally /usr/local/bin
for rc in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
  if [ -f "$rc" ] && ! grep -q "$BIN_DIR" "$rc" 2>/dev/null; then
    echo "export PATH=\"$BIN_DIR:\$PATH\"" >> "$rc"
  fi
done
if [ -d "/usr/local/bin" ] && [ -w "/usr/local/bin" ]; then
  ln -sf "$BIN_DIR/agentneo" /usr/local/bin/agentneo
fi

"$BIN_DIR/agentneo" --version
echo "[AgentNeo] Ready! Launch GUI with:"
echo "  $BIN_DIR/agentneo gui --port 8420"
