#!/usr/bin/env bash
#
# setup-debian.sh — one-shot installer for pbc-media on a fresh Debian VM.
#
# Run as root from a checkout of this repository:
#
#   sudo ./deploy/setup-debian.sh
#
# It will:
#   1. install dependencies (udisks2, proxmox-backup-client, build tools, rust)
#   2. build pbc-media and install it to /usr/local/bin
#   3. create the service user
#   4. write /etc/pbc-media/config.toml (mode 600) if missing
#   5. install the systemd template unit, udev rule and polkit rule
#   6. reload udev / systemd / polkit
#
# Configure via environment variables (or edit the defaults below):
#
#   PBC_USER=pbcmedia \
#   PBS_REPOSITORY='user@pbs!pbc-media@nas:datastore' \
#   PBS_PASSWORD='your-api-token-secret' \
#   sudo -E ./deploy/setup-debian.sh
#
# PBS_REPOSITORY / PBS_PASSWORD are optional; if omitted, a placeholder config
# is written for you to edit afterwards. Re-running the script is safe.

set -euo pipefail

# ---- configuration -----------------------------------------------------------

PBC_USER="${PBC_USER:-pbcmedia}"
PBS_REPOSITORY="${PBS_REPOSITORY:-}"
PBS_PASSWORD="${PBS_PASSWORD:-}"
BIN_DEST="/usr/local/bin/pbc-media"
CONFIG_DIR="/etc/pbc-media"
CONFIG_FILE="${CONFIG_DIR}/config.toml"

# Repo root = parent of this script's directory.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

log() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "must be run as root (use sudo)"
[ -f "${REPO_DIR}/Cargo.toml" ] || die "run this from the pbc-media repo checkout"

CODENAME="$(. /etc/os-release && echo "${VERSION_CODENAME:-}")"
[ -n "${CODENAME}" ] || die "could not determine Debian codename from /etc/os-release"

# ---- 1. dependencies ---------------------------------------------------------

log "Installing base packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
    ca-certificates curl wget gnupg udisks2 polkitd build-essential pkg-config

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

# ---- 2. build + install binary ----------------------------------------------

# edition 2024 needs Rust >= 1.85, which is newer than Debian's packaged cargo,
# so install the toolchain via rustup if a recent enough cargo isn't present.
need_rustup=1
if command -v cargo >/dev/null 2>&1; then
    ver="$(cargo --version | awk '{print $2}')"
    major="${ver%%.*}"; rest="${ver#*.}"; minor="${rest%%.*}"
    if [ "${major}" -gt 1 ] || { [ "${major}" -eq 1 ] && [ "${minor}" -ge 85 ]; }; then
        need_rustup=0
    fi
fi

CARGO_BIN="cargo"
if [ "${need_rustup}" -eq 1 ]; then
    log "Installing Rust toolchain via rustup"
    export RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal
    CARGO_BIN="/opt/rust/cargo/bin/cargo"
fi

log "Building pbc-media (release)"
( cd "${REPO_DIR}" && "${CARGO_BIN}" build --release )
install -m 0755 "${REPO_DIR}/target/release/pbc-media" "${BIN_DEST}"
log "Installed ${BIN_DEST}"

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
