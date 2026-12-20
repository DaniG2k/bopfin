#!/usr/bin/env sh
# Official Bopfin Media Server Installer
# https://github.com/DaniG2k/bopfin
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/DaniG2k/bopfin/main/install.sh | sh
#   ./install.sh --from-source
#   ./install.sh --prefix /usr/local --port 8096
#   ./install.sh --ssh ubuntu@mini-pc
#
# Security:
#   - Strictly POSIX sh (`set -eu`).
#   - Mandatory SHA-256 verification against release SHA256SUMS before extracting
#     or installing any downloaded release archive.
#   - Provisions a hardened systemd unit with VAAPI/QSV render+video access.

set -eu

REPO="DaniG2k/bopfin"
PREFIX="/usr/local"
DATA_DIR="/var/lib/bopfin"
PORT="8096"
VERSION=""
FROM_SOURCE=0
NO_SYSTEMD=0
SSH_TARGET=""
TMP_DIR=""

# ------------------------------------------------------------------------------
# Logging & Cleanup
# ------------------------------------------------------------------------------
info() {
  printf '\033[1;34m[bopfin]\033[0m %s\n' "$*"
}

ok() {
  printf '\033[1;32m[bopfin]\033[0m %s\n' "$*"
}

warn() {
  printf '\033[1;33m[bopfin]\033[0m %s\n' "$*" >&2
}

err() {
  printf '\033[1;31m[bopfin]\033[0m ERROR: %s\n' "$*" >&2
  exit 1
}

cleanup() {
  if [ -n "${TMP_DIR:-}" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}

# Exiting runs the EXIT trap. A trap that merely cleaned up on a signal would let the script
# carry on afterwards.
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# ------------------------------------------------------------------------------
# Usage
# ------------------------------------------------------------------------------
usage() {
  cat <<'EOF'
Bopfin Media Server Installer (MIT License)

Usage:
  install.sh [OPTIONS]

Options:
  --version <tag>     Install a specific release tag (e.g. v0.1.0). Default: latest.
  --prefix <dir>      Installation prefix (binary goes to <prefix>/bin/bopfin).
                      Default: /usr/local
  --data-dir <dir>    Persistent SQLite & artwork directory for systemd service.
                      Default: /var/lib/bopfin
  --port <port>       HTTP listening port for systemd service. Default: 8096
  --from-source       Build web UI (Bun) and server binary (Cargo) from source.
  --no-systemd        Skip systemd service creation on Linux.
  --ssh <user@host>   Deploy Bopfin remotely to an Ubuntu/Linux host (e.g. GMKtec
                      N100/Ryzen mini-PC) over SSH.
  -h, --help          Show this help text.

Examples:
  curl -fsSL https://raw.githubusercontent.com/DaniG2k/bopfin/main/install.sh | sh
  ./install.sh --from-source --no-systemd
  ./install.sh --ssh ubuntu@192.168.1.50
EOF
}

# ------------------------------------------------------------------------------
# Argument Parsing
# ------------------------------------------------------------------------------
parse_args() {
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --version)
        [ "$#" -ge 2 ] || err "--version requires a value"
        VERSION="$2"
        shift 2
        ;;
      --prefix)
        [ "$#" -ge 2 ] || err "--prefix requires a value"
        PREFIX="$2"
        shift 2
        ;;
      --data-dir)
        [ "$#" -ge 2 ] || err "--data-dir requires a value"
        DATA_DIR="$2"
        shift 2
        ;;
      --port)
        [ "$#" -ge 2 ] || err "--port requires a value"
        PORT="$2"
        shift 2
        ;;
      --from-source)
        FROM_SOURCE=1
        shift
        ;;
      --no-systemd)
        NO_SYSTEMD=1
        shift
        ;;
      --ssh)
        [ "$#" -ge 2 ] || err "--ssh requires a user@host target"
        SSH_TARGET="$2"
        shift 2
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        err "Unknown option: $1 (use --help for usage)"
        ;;
    esac
  done

  # These end up in URLs, commands and the systemd unit.
  check_version
  case "$PORT" in
    ''|*[!0-9]*) err "--port must be a number: $PORT" ;;
  esac
  case "$SSH_TARGET" in
    # ssh would take it for an option, and some of those run commands.
    -*) err "--ssh requires a user@host target, not an option: $SSH_TARGET" ;;
  esac
}

check_version() {
  case "$VERSION" in
    -*|*[!0-9A-Za-z._+-]*) err "Not a valid release tag: $VERSION" ;;
  esac
}

# ------------------------------------------------------------------------------
# Helpers
#
# The shell ignores `set -e` inside of any function that is called as a condition, such as
# `if ! install_from_release`. Every step that matters therefore has its own `|| err`.
# ------------------------------------------------------------------------------
need_cmd() {
  command -v "$1" >/dev/null 2>&1 || err "Required command '$1' was not found in PATH."
}

run_elevated() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo "$@"
  else
    err "Root privileges are required for: $* (install sudo or run as root, or use --prefix \"\$HOME/.local\" --no-systemd)"
  fi
}

# Quotes a value for the shell on the other end of an SSH connection.
shell_quote() {
  printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"
}

download_file() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https' --tlsv1.2 -o "$dest" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    err "Neither curl nor wget is installed."
  fi
}

compute_sha256() {
  file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$file" | awk '{print $NF}'
  else
    err "No SHA-256 verification utility found (need sha256sum, shasum, or openssl)."
  fi
}

# ------------------------------------------------------------------------------
# Platform Detection
# ------------------------------------------------------------------------------
detect_platform() {
  os_raw="$(uname -s)"
  arch_raw="$(uname -m)"

  case "$os_raw" in
    Linux)  OS="linux" ;;
    Darwin) OS="darwin" ;;
    *)      err "Unsupported operating system: $os_raw (Bopfin supports Linux and macOS)." ;;
  esac

  case "$arch_raw" in
    x86_64|amd64)  ARCH="x86_64" ;;
    aarch64|arm64) ARCH="aarch64" ;;
    *)             err "Unsupported CPU architecture: $arch_raw (supported: x86_64, aarch64/arm64)." ;;
  esac

  case "${OS}-${ARCH}" in
    linux-x86_64)   TARGET="x86_64-unknown-linux-gnu" ;;
    linux-aarch64)  TARGET="aarch64-unknown-linux-gnu" ;;
    darwin-aarch64) TARGET="aarch64-apple-darwin" ;;
    darwin-x86_64)  TARGET="x86_64-apple-darwin" ;;
    *)              err "No target mapping for ${OS}-${ARCH}." ;;
  esac
}

# ------------------------------------------------------------------------------
# Remote SSH Deployment Helper (e.g. Ubuntu GMKtec N100 / Ryzen Mini-PC)
# ------------------------------------------------------------------------------
deploy_over_ssh() {
  need_cmd ssh
  info "Deploying Bopfin to remote host: ${SSH_TARGET}"

  remote_args=""
  if [ -n "$VERSION" ]; then
    remote_args="$remote_args --version $(shell_quote "$VERSION")"
  fi
  if [ "$PREFIX" != "/usr/local" ]; then
    remote_args="$remote_args --prefix $(shell_quote "$PREFIX")"
  fi
  if [ "$DATA_DIR" != "/var/lib/bopfin" ]; then
    remote_args="$remote_args --data-dir $(shell_quote "$DATA_DIR")"
  fi
  if [ "$PORT" != "8096" ]; then
    remote_args="$remote_args --port $(shell_quote "$PORT")"
  fi
  if [ "$FROM_SOURCE" -eq 1 ]; then
    remote_args="$remote_args --from-source"
  fi
  if [ "$NO_SYSTEMD" -eq 1 ]; then
    remote_args="$remote_args --no-systemd"
  fi

  # Stream this installer over SSH if running locally, otherwise fetch from GitHub.
  if [ -f "$0" ] && grep -q "Official Bopfin Media Server Installer" "$0" 2>/dev/null; then
    # shellcheck disable=SC2029
    ssh -t -- "$SSH_TARGET" "sh -s -- $remote_args" < "$0" || err "Installation on ${SSH_TARGET} failed."
  else
    # Downloaded completely before it is run: the status of `curl | sh` is only that of `sh`.
    fetch="script=\$(curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh)"
    # shellcheck disable=SC2029
    ssh -t -- "$SSH_TARGET" "$fetch && printf '%s\\n' \"\$script\" | sh -s -- $remote_args" \
      || err "Installation on ${SSH_TARGET} failed."
  fi
  exit 0
}

# ------------------------------------------------------------------------------
# Release Resolution & Verified Binary Install
# ------------------------------------------------------------------------------
resolve_latest_version() {
  api_url="https://api.github.com/repos/${REPO}/releases/latest"
  api_json="$TMP_DIR/release.json"

  if ! download_file "$api_url" "$api_json" 2>/dev/null; then
    return 1
  fi

  tag="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$api_json" | head -n 1)"
  if [ -z "$tag" ]; then
    return 1
  fi
  VERSION="$tag"
  check_version
  return 0
}

install_from_release() {
  if [ -z "$VERSION" ]; then
    info "Checking latest GitHub release for ${REPO}..."
    if ! resolve_latest_version; then
      warn "No published GitHub release found for ${REPO} yet."
      return 1
    fi
  fi

  asset="bopfin-${VERSION}-${TARGET}.tar.gz"
  base_url="https://github.com/${REPO}/releases/download/${VERSION}"
  asset_url="${base_url}/${asset}"
  sums_url="${base_url}/SHA256SUMS"

  archive_path="$TMP_DIR/$asset"
  sums_path="$TMP_DIR/SHA256SUMS"

  info "Downloading ${asset} (${VERSION})..."
  if ! download_file "$asset_url" "$archive_path" 2>/dev/null; then
    warn "Prebuilt archive '${asset}' is not available for ${VERSION}."
    return 1
  fi

  info "Downloading SHA256SUMS for mandatory integrity verification..."
  if ! download_file "$sums_url" "$sums_path" 2>/dev/null; then
    err "Refusing to install '${asset}': SHA256SUMS file could not be downloaded from ${sums_url}."
  fi

  expected_hash="$(awk -v name="$asset" '$2 == name || $2 == ("*" name) {print $1; exit}' "$sums_path")" \
    || err "Could not read SHA256SUMS."
  if [ -z "$expected_hash" ]; then
    err "Refusing to install '${asset}': no matching entry found in SHA256SUMS."
  fi

  actual_hash="$(compute_sha256 "$archive_path")" || err "Could not compute the checksum of ${asset}."
  if [ "$actual_hash" != "$expected_hash" ]; then
    err "SHA-256 verification FAILED for ${asset}!
  Expected: ${expected_hash}
  Actual:   ${actual_hash}
Aborting installation."
  fi

  ok "SHA-256 verified (${actual_hash})."

  extract_dir="$TMP_DIR/extract"
  mkdir -p "$extract_dir" || err "Could not create ${extract_dir}."
  tar -xzf "$archive_path" -C "$extract_dir" || err "Could not extract ${asset}."

  bin_candidate=""
  if [ -f "$extract_dir/bopfin" ]; then
    bin_candidate="$extract_dir/bopfin"
  else
    bin_candidate="$(find "$extract_dir" -maxdepth 2 -type f -name 'bopfin' | head -n 1 || true)"
  fi

  [ -n "$bin_candidate" ] || err "Downloaded archive did not contain a 'bopfin' binary."

  install_binary "$bin_candidate"
  return 0
}

# ------------------------------------------------------------------------------
# Source Build Fallback (Bun + Cargo)
# ------------------------------------------------------------------------------
install_from_source() {
  info "Building Bopfin from source..."
  need_cmd cargo
  need_cmd bun

  src_dir=""
  if [ -f "./server/Cargo.toml" ] && [ -f "./web/package.json" ]; then
    src_dir="$(pwd)"
    info "Using local repository checkout at ${src_dir}"
  else
    need_cmd git
    src_dir="$TMP_DIR/bopfin-src"
    info "Cloning https://github.com/${REPO}.git..."
    if [ -n "$VERSION" ]; then
      git clone --depth 1 --branch "$VERSION" "https://github.com/${REPO}.git" "$src_dir" || err "Could not clone ${VERSION}."
    else
      git clone --depth 1 "https://github.com/${REPO}.git" "$src_dir" || err "Could not clone the repository."
    fi
  fi

  info "Building embedded web UI with Bun..."
  (cd "$src_dir/web" && bun install --frozen-lockfile && bun run build) || err "Building the web UI failed."

  info "Compiling Rust release binary with Cargo..."
  (cd "$src_dir/server" && cargo build --release --locked) || err "Compiling the server failed."

  built_bin="$src_dir/target/release/bopfin"
  [ -f "$built_bin" ] || err "Expected compiled binary at ${built_bin}, but it was not found."

  install_binary "$built_bin"
}

# Puts the binary next to its destination first, and replaces an existing one only after the
# new one has proven that it runs on this machine.
install_binary() {
  src_bin="$1"
  bin_dir="${PREFIX}/bin"
  dest_bin="${bin_dir}/bopfin"
  new_bin="${bin_dir}/.bopfin.new"

  info "Installing bopfin binary to ${dest_bin}..."
  elevate="run_elevated"
  if [ -w "$bin_dir" ] || { [ ! -e "$bin_dir" ] && [ -w "$(dirname "$bin_dir")" ]; }; then
    elevate=""
  fi
  $elevate mkdir -p "$bin_dir" || err "Could not create ${bin_dir}."
  $elevate install -m 0755 "$src_bin" "$new_bin" || err "Could not write to ${bin_dir}."
  if ! installed="$("$new_bin" --version)"; then
    $elevate rm -f "$new_bin"
    err "The new binary does not run on this machine. Nothing has been changed."
  fi
  $elevate mv -f "$new_bin" "$dest_bin" || err "Could not replace ${dest_bin}."
  ok "Installed ${dest_bin} (${installed})"
}

# ------------------------------------------------------------------------------
# Hardened systemd Service Setup (Ubuntu / Linux)
# ------------------------------------------------------------------------------
setup_systemd() {
  if [ "$OS" != "linux" ] || [ "$NO_SYSTEMD" -eq 1 ]; then
    return 0
  fi

  if ! command -v systemctl >/dev/null 2>&1 || [ ! -d /run/systemd/system ]; then
    warn "systemd does not appear active on this host; skipping service creation."
    return 0
  fi

  info "Configuring hardened systemd service (bopfin.service)..."

  # Create dedicated system user if missing
  if ! id -u bopfin >/dev/null 2>&1; then
    nologin_bin="/usr/sbin/nologin"
    [ -x "$nologin_bin" ] || nologin_bin="/sbin/nologin"
    [ -x "$nologin_bin" ] || nologin_bin="/bin/false"
    run_elevated useradd --system --no-create-home --home-dir "$DATA_DIR" --shell "$nologin_bin" bopfin \
      || err "Could not create the 'bopfin' user."
  fi

  # Collect hardware transcoding supplementary groups present on this system
  supp_groups=""
  for grp in render video; do
    if getent group "$grp" >/dev/null 2>&1; then
      run_elevated usermod -aG "$grp" bopfin 2>/dev/null || true
      if [ -z "$supp_groups" ]; then
        supp_groups="$grp"
      else
        supp_groups="$supp_groups $grp"
      fi
    fi
  done

  # Ensure persistent data directory exists
  run_elevated mkdir -p "$DATA_DIR" || err "Could not create ${DATA_DIR}."
  run_elevated chown -R bopfin:bopfin "$DATA_DIR" || err "Could not change the owner of ${DATA_DIR}."
  run_elevated chmod 0700 "$DATA_DIR" || err "Could not change the permissions of ${DATA_DIR}."

  unit_tmp="$TMP_DIR/bopfin.service"
  cat > "$unit_tmp" <<EOF
[Unit]
Description=Bopfin Media Server
Documentation=https://github.com/${REPO}
After=network-online.target local-fs.target
Wants=network-online.target

[Service]
Type=simple
User=bopfin
Group=bopfin
EOF

  if [ -n "$supp_groups" ]; then
    printf 'SupplementaryGroups=%s\n' "$supp_groups" >> "$unit_tmp"
  fi

  cat >> "$unit_tmp" <<EOF
WorkingDirectory=${DATA_DIR}
Environment=BOPFIN_BIND=0.0.0.0:${PORT}
Environment=BOPFIN_DATA_DIR=${DATA_DIR}
Environment=RUST_LOG=info
ExecStart=${PREFIX}/bin/bopfin
Restart=on-failure
RestartSec=3
LimitNOFILE=65535

# Hardening
UMask=0077
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=strict
ProtectHome=read-only
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
LockPersonality=yes
ReadWritePaths=${DATA_DIR}
DeviceAllow=/dev/dri rw
DeviceAllow=/dev/nvidia0 rw
DeviceAllow=/dev/nvidiactl rw
DeviceAllow=/dev/nvidia-uvm rw

[Install]
WantedBy=multi-user.target
EOF

  run_elevated install -m 0644 "$unit_tmp" /etc/systemd/system/bopfin.service || err "Could not install bopfin.service."
  run_elevated systemctl daemon-reload || err "systemd could not reload its configuration."
  run_elevated systemctl enable bopfin.service || err "Could not enable bopfin.service."
  # Unlike `enable --now`, this also replaces a version that is already running.
  run_elevated systemctl restart bopfin.service || err "Could not start bopfin.service (see: journalctl -u bopfin)."

  ok "systemd service 'bopfin.service' enabled and (re)started."
}

# ------------------------------------------------------------------------------
# Post-Install Hints
# ------------------------------------------------------------------------------
print_summary() {
  printf '\n'
  ok "Bopfin Media Server installation complete!"
  printf '  Binary:   %s/bin/bopfin\n' "$PREFIX"
  if [ "$OS" = "linux" ] && [ "$NO_SYSTEMD" -eq 0 ] && [ -f /etc/systemd/system/bopfin.service ]; then
    printf '  Service:  systemctl status bopfin\n'
    printf '  Logs:     journalctl -u bopfin -f\n'
    printf '  Data dir: %s\n' "$DATA_DIR"
    printf '  Web UI:   http://localhost:%s\n' "$PORT"
  else
    printf '  Run:      BOPFIN_BIND=0.0.0.0:%s bopfin\n' "$PORT"
    printf '  Web UI:   http://localhost:%s\n' "$PORT"
  fi

  if ! command -v ffmpeg >/dev/null 2>&1; then
    printf '\n'
    warn "ffmpeg was not detected in PATH. Direct Play works without it, but"
    warn "install ffmpeg for HLS transcoding & subtitle extraction:"
    if [ "$OS" = "linux" ]; then
      printf '  sudo apt update && sudo apt install -y ffmpeg intel-media-va-driver-non-free vainfo\n'
    else
      printf '  brew install ffmpeg\n'
    fi
  fi
  printf '\n'
}

# ------------------------------------------------------------------------------
# Main
# ------------------------------------------------------------------------------
main() {
  parse_args "$@"

  if [ -n "$SSH_TARGET" ]; then
    deploy_over_ssh
  fi

  detect_platform
  TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/bopfin-install.XXXXXX")" || err "Could not create a temporary directory."

  info "Detected platform: ${OS}/${ARCH} (${TARGET})"

  if [ "$FROM_SOURCE" -eq 1 ]; then
    install_from_source
  else
    if ! install_from_release; then
      if command -v cargo >/dev/null 2>&1 && command -v bun >/dev/null 2>&1; then
        warn "Falling back to --from-source build (cargo + bun detected)..."
        install_from_source
      else
        err "Prebuilt release binary unavailable and cargo/bun not found for source build.
Install Rust & Bun, then re-run with: ./install.sh --from-source"
      fi
    fi
  fi

  setup_systemd
  print_summary
}

main "$@"
