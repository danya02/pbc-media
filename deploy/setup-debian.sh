#!/usr/bin/env bash
#
# setup-debian.sh — one-shot installer for pbc-media on a fresh Debian VM.
#
# Run as root from a checkout of this repository:
#
#   sudo ./deploy/setup-debian.sh
#
# It will:
#   1. install dependencies (udisks2, proxmox-backup-client)
#   2. install pbc-media to /usr/local/bin (prebuilt download, or build fallback)
#   3. create the service user
#   4. write /etc/pbc-media/config.toml (mode 600) if missing
#   5. install the systemd template unit, udev rule and polkit rule
#   6. reload udev / systemd / polkit
#
# By default it downloads a prebuilt static binary from the GitHub Releases of
# danya02/pbc-media, so no Rust toolchain is needed on the VM. It also works
# from a repo checkout, and can build from source as a fallback.
#
# Configure via environment variables (or edit the defaults below):
#
#   PBC_USER=pbcmedia \
#   PBS_REPOSITORY='user@pbs!pbc-media@nas:datastore' \
#   PBS_PASSWORD='your-api-token-secret' \
#   sudo -E ./deploy/setup-debian.sh
#
#   PBC_VERSION=v0.1.0          # pin a release tag (default: latest)
#   PBC_BUILD_FROM_SOURCE=1     # build with cargo instead of downloading
#
# PBS_REPOSITORY / PBS_PASSWORD are optional; if omitted, a placeholder config
# is written for you to edit afterwards. Re-running the script is safe.

set -euo pipefail

# ---- configuration -----------------------------------------------------------

PBC_USER="${PBC_USER:-pbcmedia}"
PBS_REPOSITORY="${PBS_REPOSITORY:-}"
PBS_PASSWORD="${PBS_PASSWORD:-}"
PBC_REPO="${PBC_REPO:-danya02/pbc-media}"
PBC_VERSION="${PBC_VERSION:-latest}"
PBC_BUILD_FROM_SOURCE="${PBC_BUILD_FROM_SOURCE:-0}"
BIN_DEST="/usr/local/bin/pbc-media"
CONFIG_DIR="/etc/pbc-media"
CONFIG_FILE="${CONFIG_DIR}/config.toml"

# Repo root = parent of this script's directory, if we're inside a checkout.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
[ -f "${REPO_DIR}/Cargo.toml" ] || REPO_DIR=""

log() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "must be run as root (use sudo)"
if [ "${PBC_BUILD_FROM_SOURCE}" = "1" ] && [ -z "${REPO_DIR}" ]; then
    die "PBC_BUILD_FROM_SOURCE=1 requires running from a repo checkout"
fi

CODENAME="$(. /etc/os-release && echo "${VERSION_CODENAME:-}")"
[ -n "${CODENAME}" ] || die "could not determine Debian codename from /etc/os-release"

# Map the host architecture to a release target triple.
case "$(uname -m)" in
    x86_64|amd64)  TARGET="x86_64-unknown-linux-musl" ;;
    aarch64|arm64) TARGET="aarch64-unknown-linux-musl" ;;
    *) TARGET="" ;;  # unknown arch -> fall back to building from source
esac

# ---- 1. dependencies ---------------------------------------------------------

log "Installing base packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
    ca-certificates curl wget gnupg tar udisks2 polkitd

log "Configuring the Proxmox Backup client APT repository"
install -d -m 0755 /etc/apt/keyrings
if [ ! -f /etc/apt/keyrings/proxmox-release.gpg ]; then
    wget -qO /etc/apt/keyrings/proxmox-release.gpg \
        "https://enterprise.proxmox.com/debian/proxmox-release-${CODENAME}.gpg"
fi
cat >/etc/apt/sources.list.d/pbs-client.list <<EOF
deb [signed-by=/etc/apt/keyrings/proxmox-release.gpg] http://download.proxmox.com/debian/pbs-client ${CODENAME} main
EOF
apt-get update -qq

log "Installing proxmox-backup-client"
apt-get install -y --no-install-recommends proxmox-backup-client

# ---- 2. install binary -------------------------------------------------------

build_from_source() {
    [ -n "${REPO_DIR}" ] || die "no repo checkout available to build from"
    apt-get install -y --no-install-recommends build-essential pkg-config

    # edition 2024 needs Rust >= 1.85, newer than Debian's packaged cargo, so
    # install the toolchain via rustup if a recent enough cargo isn't present.
    local cargo_bin="cargo" need_rustup=1 ver major rest minor
    if command -v cargo >/dev/null 2>&1; then
        ver="$(cargo --version | awk '{print $2}')"
        major="${ver%%.*}"; rest="${ver#*.}"; minor="${rest%%.*}"
        if [ "${major}" -gt 1 ] || { [ "${major}" -eq 1 ] && [ "${minor}" -ge 85 ]; }; then
            need_rustup=0
        fi
    fi
    if [ "${need_rustup}" -eq 1 ]; then
        log "Installing Rust toolchain via rustup"
        export RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo
        curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal
        cargo_bin="/opt/rust/cargo/bin/cargo"
    fi

    log "Building pbc-media from source (release)"
    ( cd "${REPO_DIR}" && "${cargo_bin}" build --release )
    install -m 0755 "${REPO_DIR}/target/release/pbc-media" "${BIN_DEST}"
}

download_prebuilt() {
    [ -n "${TARGET}" ] || { warn "no prebuilt binary for $(uname -m)"; return 1; }

    local base archive url tmp
    if [ "${PBC_VERSION}" = "latest" ]; then
        base="https://github.com/${PBC_REPO}/releases/latest/download"
    else
        base="https://github.com/${PBC_REPO}/releases/download/${PBC_VERSION}"
    fi
    archive="pbc-media-${TARGET}.tar.gz"
    url="${base}/${archive}"
    tmp="$(mktemp -d)"
    # shellcheck disable=SC2064
    trap "rm -rf '${tmp}'" RETURN

    log "Downloading ${url}"
    curl -fsSL "${url}" -o "${tmp}/${archive}" || { warn "download failed"; return 1; }

    # Verify the checksum if the release publishes one (best effort). The
    # .sha256 file already names the archive, so sha256sum -c works directly.
    if curl -fsSL "${url}.sha256" -o "${tmp}/${archive}.sha256" 2>/dev/null; then
        ( cd "${tmp}" && sha256sum -c "${archive}.sha256" ) \
            || { warn "checksum verification failed"; return 1; }
        log "Checksum verified"
    fi

    tar -xzf "${tmp}/${archive}" -C "${tmp}"
    local bin
    bin="$(find "${tmp}" -type f -name pbc-media | head -n1)"
    [ -n "${bin}" ] || { warn "pbc-media not found in archive"; return 1; }
    install -m 0755 "${bin}" "${BIN_DEST}"
}

if [ "${PBC_BUILD_FROM_SOURCE}" = "1" ]; then
    build_from_source
elif download_prebuilt; then
    :
else
    warn "falling back to building from source"
    build_from_source
fi
log "Installed ${BIN_DEST} ($("${BIN_DEST}" --version 2>/dev/null || echo pbc-media))"

# ---- 3. service user ---------------------------------------------------------

if id "${PBC_USER}" >/dev/null 2>&1; then
    log "Service user '${PBC_USER}' already exists"
else
    log "Creating service user '${PBC_USER}'"
    # A real home is handy but not required; --system keeps it out of login UIs.
    useradd --system --create-home --shell /usr/sbin/nologin "${PBC_USER}"
fi
# udisks needs the user in these groups on some setups for plugdev/disk access.
for grp in plugdev disk; do
    getent group "${grp}" >/dev/null 2>&1 && usermod -aG "${grp}" "${PBC_USER}" || true
done

# ---- 4. global config --------------------------------------------------------

install -d -m 0755 "${CONFIG_DIR}"
if [ -f "${CONFIG_FILE}" ]; then
    log "Config ${CONFIG_FILE} already exists — leaving it untouched"
else
    log "Writing ${CONFIG_FILE}"
    repo_val="${PBS_REPOSITORY:-CHANGE_ME-user@pbs!token@nas:datastore}"
    if [ -n "${PBS_PASSWORD}" ]; then
        pw_line="password   = \"${PBS_PASSWORD}\""
    else
        pw_line="# password = \"your-api-token-secret-here\"  # or set PBS_PASSWORD in the environment"
    fi
    cat >"${CONFIG_FILE}" <<EOF
# /etc/pbc-media/config.toml
repository = "${repo_val}"
${pw_line}

# default_namespace = "portable-drives"
# on_success   = "logger -t pbc-media \"backed up \$PBC_DRIVE_NAME\""
# on_failure   = "logger -t pbc-media -p user.err \"backup FAILED: \$PBC_ERROR\""
# on_new_drive = "logger -t pbc-media \"new drive at \$PBC_MOUNT_POINT\""
EOF
fi
chown root:"${PBC_USER}" "${CONFIG_FILE}"
chmod 0640 "${CONFIG_FILE}"

# ---- 5. systemd unit, udev rule, polkit rule --------------------------------

log "Installing systemd unit"
sed "s/^User=YOUR_USER/User=${PBC_USER}/" \
    "${REPO_DIR}/examples/pbc-media@.service" >/etc/systemd/system/pbc-media@.service

log "Installing udev rule"
install -m 0644 "${REPO_DIR}/examples/pbc-media.rules" \
    /etc/udev/rules.d/99-pbc-media.rules

log "Installing polkit rule"
install -d -m 0755 /etc/polkit-1/rules.d
sed "s/YOUR_USER/${PBC_USER}/" \
    "${REPO_DIR}/examples/pbc-media.polkit.rules" \
    >/etc/polkit-1/rules.d/49-pbc-media.rules

# ---- 6. reload --------------------------------------------------------------

log "Reloading systemd / udev / polkit"
systemctl daemon-reload
udevadm control --reload-rules
systemctl restart polkit 2>/dev/null || systemctl restart polkit.service 2>/dev/null || true

cat <<EOF

$(log "Done.")

Next steps:
  1. Edit ${CONFIG_FILE} and set 'repository' (and 'password' or PBS_PASSWORD).
  2. Verify connectivity as the service user:
       sudo -u ${PBC_USER} env PBS_PASSWORD=... \\
         proxmox-backup-client list --repository '<your-repo>'
  3. Plug in a USB drive. Watch it run:
       journalctl -f -u 'pbc-media@*'
  4. First time for each drive, pbc-media writes PBC-CONFIG.toml to the drive
     and ejects it. Edit that file (enabled = true, name = ...), then plug the
     drive back in to run a real backup.
EOF
