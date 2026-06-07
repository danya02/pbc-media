# pbc-media

A wrapper around `proxmox-backup-client` that backs up removable media (USB
drives, etc.) to a Proxmox Backup Server. When a drive is plugged in, the tool
mounts it, reads a config file from the drive root, runs the backup, and ejects
the drive. Unknown drives get a template config written to them on first
detection so they can be set up with a text editor.

## Requirements

- `proxmox-backup-client` installed and on `$PATH`
- `udisksctl` (from the `udisks2` package) for rootless mount/unmount
- Rust toolchain (for building from source)

---

## 1. Build and install

```sh
cargo build --release
sudo cp target/release/pbc-media /usr/local/bin/pbc-media
```

---

## 2. Authenticate with the Proxmox Backup Server

The recommended approach for automation is a **PBS API token**. Tokens never
expire and do not require an interactive login session — important when you
might only plug a drive in once a month.

1. In the PBS web UI go to **Configuration → Access Control → API Tokens**,
   click **Add**, choose the user, give the token a name (e.g. `pbc-media`).
   Leave "Privilege Separation" unchecked unless you need fine-grained
   permissions. Copy the token secret — **it is only shown once**.

2. Put the token secret and repository URL in the global config (see step 3).
   The repository URL for a token uses the format `user@pbs!tokenname@host:datastore`.

> **Verify it works** once you have the config set up (step 3):
> ```sh
> proxmox-backup-client list --repository user@pbs!pbc-media@your-nas:datastore
> ```
> Set `PBS_PASSWORD` in your shell if you haven't written the config yet:
> ```sh
> PBS_PASSWORD=your-secret proxmox-backup-client list --repository ...
> ```

---

## 3. Create the global config

`pbc-media` looks for its config in `$XDG_CONFIG_HOME/pbc-media/config.toml`
(usually `~/.config/pbc-media/config.toml`) and falls back to
`/etc/pbc-media/config.toml`.

Create the file and its directory:

```sh
mkdir -p ~/.config/pbc-media
```

Minimal config:

```toml
# ~/.config/pbc-media/config.toml
repository = "user@pbs!pbc-media@your-nas:datastore"
password   = "your-api-token-secret-here"
```

Full config with all optional fields:

```toml
repository = "user@pbs!pbc-media@your-nas:datastore"
password   = "your-api-token-secret-here"

# Default PBS namespace for all drives (can be overridden per drive).
default_namespace = "portable-drives"

# Shell commands run after each backup. Use notify-send, curl, mail, etc.
on_success = "notify-send 'Backup complete' \"$PBC_DRIVE_NAME backed up and ejected.\""
on_failure = "notify-send -u critical 'Backup FAILED' \"$PBC_DRIVE_NAME: $PBC_ERROR\""

# Shell command run when an unknown drive is detected for the first time.
# The drive has been ejected at this point; the template config is on the drive.
on_new_drive = "notify-send 'New drive detected' 'Edit PBC-CONFIG.toml on the drive to enable backups.'"
```

Hooks receive context as environment variables, so a single command can report
which drive and what happened:

| Variable | Set for | Meaning |
|----------|---------|---------|
| `PBC_EVENT` | all hooks | `success`, `failure`, or `new_drive` |
| `PBC_DRIVE_NAME` | once the drive config is read | the `name` from `PBC-CONFIG.toml` |
| `PBC_MOUNT_POINT` | when mounted | where the drive is mounted |
| `PBC_DEVICE` | `device` mode | the block device path, e.g. `/dev/sdb1` |
| `PBC_ERROR` | `on_failure` | the error message |

If `password` is omitted, `pbc-media` inherits `PBS_PASSWORD` from the
environment, so you can still override it externally if needed.

---

## 4. Set up a drive

Plug the drive in and run `pbc-media device /dev/sdb1` (or wait for the udev
rule below to trigger). If no config file is found on the drive, `pbc-media`
writes a template `PBC-CONFIG.toml` to the drive root and ejects it.

Open `PBC-CONFIG.toml` in a text editor:

```toml
# PBC-CONFIG.toml — lives at the root of the drive.
# Set enabled = true and fill in the fields below to enable backups for this drive.
enabled = false
name = "Unnamed drive"
# namespace = "portable-drives"
# excludes = ["*.tmp", "cache/"]
```

Edit it:

```toml
enabled = true
name = "digital keyboard performance recordings flash drive"
namespace = "keyboards"
excludes = ["System Volume Information/", "*.tmp"]
```

The `name` field is turned into a Proxmox backup group ID by lowercasing and
replacing non-alphanumeric characters with hyphens, so the example above
becomes the group `digital-keyboard-performance-recordings-flash-drive`.

Plug the drive back in (or run `pbc-media device /dev/sdb1` again) and the
backup will run.

---

## 5. Manual use

To back up an already-mounted directory:

```sh
pbc-media backup /run/media/you/MY_DRIVE
```

To mount, back up, and eject a block device:

```sh
pbc-media device /dev/sdb1
```

---

## 6. Automatic detection via udev and systemd

> **Deploying on a server?** See [`deploy/DEPLOY.md`](deploy/DEPLOY.md) for a
> one-shot installer (`deploy/setup-debian.sh`) that does everything in this
> section, including the polkit rule required for headless mounting.

Install the example files so any plugged-in USB drive triggers a backup
automatically.

**Install the systemd unit:**

```sh
sudo cp examples/pbc-media@.service /etc/systemd/system/
sudo systemctl daemon-reload
```

Edit the unit to set the correct `User=`:

```sh
sudo systemctl edit pbc-media@.service
```

**Install the udev rule:**

```sh
sudo cp examples/pbc-media.rules /etc/udev/rules.d/99-pbc-media.rules
sudo udevadm control --reload-rules
```

**Install the polkit rule (required on headless servers):**

Without an active login session, udisks2 refuses to mount drives for the
service user. Grant the needed actions explicitly (edit `YOUR_USER` first):

```sh
sudo cp examples/pbc-media.polkit.rules /etc/polkit-1/rules.d/49-pbc-media.rules
sudo systemctl restart polkit
```

From now on, plugging in any USB storage device fires
`pbc-media@<kernel-device>.service` (e.g. `pbc-media@sdb1.service`).

To watch what happens in real time:

```sh
journalctl -f -u "pbc-media@*"
```

---

## Config reference

### Global config (`~/.config/pbc-media/config.toml`)

| Key | Required | Description |
|-----|----------|-------------|
| `repository` | yes | PBS repository URL passed to `proxmox-backup-client` |
| `password` | no | API token secret set as `PBS_PASSWORD`; falls back to the environment variable if omitted |
| `default_namespace` | no | PBS namespace used when the drive config omits one |
| `on_success` | no | Shell command run on successful backup |
| `on_failure` | no | Shell command run on failed backup |
| `on_new_drive` | no | Shell command run after a template config is written to an unknown drive |

### Drive config (`PBC-CONFIG.toml` at drive root)

| Key | Required | Description |
|-----|----------|-------------|
| `enabled` | yes | Set to `true` to enable backups; `false` skips the drive silently |
| `name` | yes | Human-readable name, slugified to produce the PBS backup group ID |
| `namespace` | no | PBS namespace for this drive; overrides `default_namespace` |
| `excludes` | no | List of glob patterns passed as `--exclude` to `proxmox-backup-client` |
