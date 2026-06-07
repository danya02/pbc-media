# Deploying pbc-media on a fresh Debian VM

This directory contains a one-shot installer, [`setup-debian.sh`](setup-debian.sh),
that takes a clean Debian install to a working pbc-media setup. It is tested
against Debian 12 (bookworm) and 13 (trixie).

## Quick start

On the VM, as root, from a checkout of this repository:

```sh
git clone <this-repo> pbc-media && cd pbc-media

# Option A — fill the config in now:
PBS_REPOSITORY='user@pbs!pbc-media@your-nas:datastore' \
PBS_PASSWORD='your-api-token-secret' \
sudo -E ./deploy/setup-debian.sh

# Option B — install first, edit /etc/pbc-media/config.toml afterwards:
sudo ./deploy/setup-debian.sh
```

> Use `sudo -E` (or run as root directly) so the `PBS_*` environment variables
> reach the script.

## What it does

1. Installs `udisks2`, `polkitd`, build tools, and the Proxmox APT repo, then
   `proxmox-backup-client`.
2. Installs a recent Rust toolchain via rustup if the packaged `cargo` is too
   old (edition 2024 needs Rust ≥ 1.85), builds `pbc-media --release`, and
   installs it to `/usr/local/bin/pbc-media`.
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

Pull new code and re-run the installer; it rebuilds, reinstalls the binary, and
refreshes the unit/rule files while leaving your config in place:

```sh
git pull && sudo ./deploy/setup-debian.sh
```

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
