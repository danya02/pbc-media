# pbc-media — Claude context

## What this is

A Rust CLI tool (`pbc-media`) that wraps `proxmox-backup-client` to back up
removable USB drives to a Proxmox Backup Server. See README.md for full user
documentation.

## Build and test

```sh
cargo build
cargo test   # 20 unit tests, all pure (no I/O, no external binaries)
```

Binary name is `pbc-media` (set in `[[bin]]` in Cargo.toml).

## Module map

| File | Responsibility |
|------|---------------|
| `src/cli.rs` | Clap structs: `Args` + `Command` enum (`Backup`, `Device`) |
| `src/config.rs` | `GlobalConfig`, `DriveConfig`, loading functions, template constant |
| `src/slug.rs` | `slugify()` — drive name → PBS backup-id |
| `src/udisks.rs` | `mount`/`unmount`/`power_off` via `udisksctl` subprocess; `parse_mount_point` |
| `src/backup.rs` | Builds and runs the `proxmox-backup-client backup` command |
| `src/notify.rs` | `run_hook()` — runs a shell command, warns on failure, never aborts |
| `src/main.rs` | Top-level dispatch; all control flow and hook orchestration lives here |

## Key design decisions

- **No root required.** Mounting is done via `udisksctl` (udisks2) which works
  as a regular user. Mount/unmount/power-off always run even if backup fails.

- **Two subcommands:**
  - `backup <mount-point>` — drive already mounted, just read config and back up
  - `device <device-path>` — mount via udisksctl, back up, unmount + power-off

- **First-time setup flow.** If `PBC-CONFIG.toml` is absent on the drive,
  a template is written with `enabled = false` and the drive is ejected. The
  user edits the file and plugs the drive back in to trigger a real backup.
  `on_new_drive` hook fires on success; `on_failure` fires if the write fails
  (e.g. read-only filesystem).

- **Hook ordering in `device` mode:**
  1. Mount → on failure: fire `on_failure`, return error (no unmount needed)
  2. Template write → on failure: fire `on_failure`, eject, return error
  3. Backup → fire `on_success` or `on_failure`, then always eject

- **Authentication.** `password` in the global config is passed as
  `PBS_PASSWORD` env var to `proxmox-backup-client`. If omitted, the env var
  is inherited from the calling process. API tokens are recommended over
  interactive login tickets (tickets expire after ~2h of inactivity).

- **`udisksctl` output parsing.** Mount point is extracted from stdout with
  `rfind(" at ")` + strip trailing period. Fragile but sufficient for v1;
  a future upgrade path is the udisks2 D-Bus API via the `udisks2` or
  `dbus-udisks2` crates.

## Config files

- **Global:** `$XDG_CONFIG_HOME/pbc-media/config.toml` or `/etc/pbc-media/config.toml`
- **Per-drive:** `PBC-CONFIG.toml` at the root of the drive
  (constant `DRIVE_CONFIG_FILENAME` in `config.rs`)

## Example / integration files

`examples/pbc-media.rules` — udev rule (matches all USB storage partitions)
`examples/pbc-media@.service` — systemd template unit triggered by udev
