# Deploying pbc-media on a fresh Debian VM

This directory contains a one-shot installer, [`setup-debian.sh`](setup-debian.sh),
that takes a clean Debian install to a working pbc-media setup. It is tested
against Debian 12 (bookworm) and 13 (trixie).

## Quick start

By default the script **downloads a prebuilt static binary** from the project's
GitHub Releases, so the VM needs no Rust toolchain. On the VM, as root:

```sh
git clone https://github.com/danya02/pbc-media && cd pbc-media

# Option A — fill the config in now:
PBS_REPOSITORY='user@pbs!pbc-media@your-nas:datastore' \
PBS_PASSWORD='your-api-token-secret' \
sudo -E ./deploy/setup-debian.sh

# Option B — install first, edit /etc/pbc-media/config.toml afterwards:
sudo ./deploy/setup-debian.sh
```

> Use `sudo -E` (or run as root directly) so the `PBS_*` environment variables
> reach the script.

### Knobs

| Variable | Default | Meaning |
|----------|---------|---------|
| `PBC_USER` | `pbcmedia` | service user to create/run as |
| `PBC_VERSION` | `latest` | release tag to download, e.g. `v0.1.0` |
| `PBC_BUILD_FROM_SOURCE` | `0` | set `1` to build with cargo instead of downloading |
| `PBC_REPO` | `danya02/pbc-media` | GitHub repo to fetch releases from |
| `PBS_REPOSITORY`, `PBS_PASSWORD` | — | written into the config if provided |

If no prebuilt binary exists for the host architecture (or the download fails),
the script automatically falls back to building from source — which requires
running from a repo checkout and pulls in a Rust toolchain via rustup.

## What it does

1. Installs `udisks2`, `polkitd`, the Proxmox APT repo, and
   `proxmox-backup-client`.
2. Installs `pbc-media` to `/usr/local/bin/pbc-media` — by default by
   downloading the static musl binary for the host architecture (with checksum
   verification when the release publishes one), or by building from source as
   a fallback.
3. Creates a system user (default `pbcmedia`, override with `PBC_USER=`).
4. Writes `/etc/pbc-media/config.toml` (mode 0640, owned `root:pbcmedia`) if it
   doesn't already exist. Re-running never clobbers an existing config.
5. Installs and templates:
   - `/etc/systemd/system/pbc-media@.service` (with `User=` set)
   - `/etc/udev/rules.d/99-pbc-media.rules`
   - `/etc/polkit-1/rules.d/49-pbc-media.rules`
6. Reloads systemd, udev, and polkit.

## Why the polkit rule matters

On a headless server the service user has **no active login session**. By
default udisks2 then requires admin authentication to mount a drive, and since
pbc-media runs `udisksctl --no-user-interaction`, that prompt can never be
answered — the mount would silently fail. The polkit rule grants the mount,
unmount, eject, and power-off actions to the service user so automated backups
work without anyone logged in.

## USB passthrough (VM only)

If the VM gets its USB via PCI passthrough or per-device USB passthrough, make
sure the device shows up as a `block` device with `ID_BUS=usb` inside the guest
(`udevadm info /dev/sdX1` should list `ID_BUS=usb`). The udev rule keys on that;
if your passthrough presents the drive as something else, adjust
`examples/pbc-media.rules` accordingly.

## Verifying

```sh
# Connectivity to the PBS, as the service user:
sudo -u pbcmedia env PBS_PASSWORD='...' \
  proxmox-backup-client list --repository 'user@pbs!pbc-media@your-nas:datastore'

# Watch backups as drives are plugged in:
journalctl -f -u 'pbc-media@*'

# Trigger manually against a known device:
sudo -u pbcmedia /usr/local/bin/pbc-media device /dev/sdb1
```

The first time a given drive is seen, pbc-media writes a `PBC-CONFIG.toml`
template to its root and ejects it. Edit that file (`enabled = true`,
`name = "..."`) and plug the drive back in to run a real backup.

## Updating

Pull new code and re-run the installer; it reinstalls the binary (downloading
the latest release by default) and refreshes the unit/rule files while leaving
your config in place:

```sh
git pull && sudo ./deploy/setup-debian.sh
# or pin a version:
PBC_VERSION=v0.2.0 sudo ./deploy/setup-debian.sh
```

## Cutting a release (maintainer)

Binaries are built by [`.github/workflows/release.yml`](../.github/workflows/release.yml)
on tag push. It cross-compiles static musl binaries for `x86_64` and `aarch64`,
then attaches `pbc-media-<target>.tar.gz` (+ `.sha256`) to a GitHub Release.

```sh
# bump version in Cargo.toml first, then:
git tag v0.1.0
git push origin v0.1.0
```

The deploy script's `latest` download tracks the newest such release.

## Uninstalling

```sh
sudo rm -f /usr/local/bin/pbc-media \
           /etc/systemd/system/pbc-media@.service \
           /etc/udev/rules.d/99-pbc-media.rules \
           /etc/polkit-1/rules.d/49-pbc-media.rules
sudo systemctl daemon-reload && sudo udevadm control --reload-rules
# Optional: remove config and user
sudo rm -rf /etc/pbc-media && sudo userdel -r pbcmedia
```
