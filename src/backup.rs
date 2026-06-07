use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::config::{DriveConfig, GlobalConfig};
use crate::slug::slugify;

pub struct BackupArgs<'a> {
    pub mount_point: &'a Path,
    pub global: &'a GlobalConfig,
    pub drive: &'a DriveConfig,
}

pub fn run_backup(args: &BackupArgs) -> Result<()> {
    let mut cmd = build_command(args)?;
    let status = cmd
        .status()
        .context("failed to run proxmox-backup-client")?;
    if !status.success() {
        bail!("proxmox-backup-client exited with {}", status);
    }
    Ok(())
}

fn build_command(args: &BackupArgs) -> Result<Command> {
    let mount_display = args
        .mount_point
        .to_str()
        .context("mount point is not valid UTF-8")?;

    let backup_id = slugify(&args.drive.name);
    if backup_id.is_empty() {
        bail!(
            "drive name {:?} produces an empty backup-id after slugification",
            args.drive.name
        );
    }

    let archive_spec = format!("data.pxar:{}", mount_display);

    let mut cmd = Command::new("proxmox-backup-client");
    if let Some(pw) = &args.global.password {
        cmd.env("PBS_PASSWORD", pw);
    }
    cmd.arg("backup")
        .arg(&archive_spec)
        .arg("--repository")
        .arg(&args.global.repository)
        .arg("--backup-id")
        .arg(&backup_id);

    let namespace = args
        .drive
        .namespace
        .as_deref()
        .or(args.global.default_namespace.as_deref());
    if let Some(ns) = namespace {
        cmd.arg("--ns").arg(ns);
    }

    if let Some(excludes) = &args.drive.excludes {
        for pattern in excludes {
            cmd.arg("--exclude").arg(pattern);
        }
    }

    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DriveConfig, GlobalConfig};

    fn global(repository: &str) -> GlobalConfig {
        GlobalConfig {
            repository: repository.to_string(),
            password: None,
            default_namespace: None,
            on_success: None,
            on_failure: None,
            on_new_drive: None,
        }
    }

    fn drive(name: &str) -> DriveConfig {
        DriveConfig {
            enabled: true,
            name: name.to_string(),
            namespace: None,
            excludes: None,
        }
    }

    fn args_for<'a>(
        mount: &'a std::path::Path,
        global: &'a GlobalConfig,
        drive: &'a DriveConfig,
    ) -> BackupArgs<'a> {
        BackupArgs {
            mount_point: mount,
            global,
            drive,
        }
    }

    #[test]
    fn basic_command_args() {
        let g = global("user@server:store");
        let d = drive("my flash drive");
        let mount = std::path::Path::new("/mnt/usb");
        let cmd = build_command(&args_for(mount, &g, &d)).unwrap();
        let prog = cmd.get_program();
        let collected: Vec<_> = cmd.get_args().collect();
        assert_eq!(prog, "proxmox-backup-client");
        assert!(collected.contains(&std::ffi::OsStr::new("backup")));
        assert!(collected.contains(&std::ffi::OsStr::new("data.pxar:/mnt/usb")));
        assert!(collected.contains(&std::ffi::OsStr::new("--backup-id")));
        assert!(collected.contains(&std::ffi::OsStr::new("my-flash-drive")));
        assert!(collected.contains(&std::ffi::OsStr::new("--repository")));
        assert!(collected.contains(&std::ffi::OsStr::new("user@server:store")));
    }

    #[test]
    fn namespace_from_drive_config() {
        let g = global("r");
        let mut d = drive("x");
        d.namespace = Some("keyboards".to_string());
        let mount = std::path::Path::new("/mnt/usb");
        let cmd = build_command(&args_for(mount, &g, &d)).unwrap();
        let collected: Vec<_> = cmd.get_args().collect();
        assert!(collected.contains(&std::ffi::OsStr::new("--ns")));
        assert!(collected.contains(&std::ffi::OsStr::new("keyboards")));
    }

    #[test]
    fn namespace_falls_back_to_global() {
        let mut g = global("r");
        g.default_namespace = Some("portable-drives".to_string());
        let d = drive("x");
        let mount = std::path::Path::new("/mnt/usb");
        let cmd = build_command(&args_for(mount, &g, &d)).unwrap();
        let collected: Vec<_> = cmd.get_args().collect();
        assert!(collected.contains(&std::ffi::OsStr::new("portable-drives")));
    }

    #[test]
    fn no_namespace_when_both_absent() {
        let g = global("r");
        let d = drive("x");
        let mount = std::path::Path::new("/mnt/usb");
        let cmd = build_command(&args_for(mount, &g, &d)).unwrap();
        let collected: Vec<_> = cmd.get_args().collect();
        assert!(!collected.contains(&std::ffi::OsStr::new("--ns")));
    }

    #[test]
    fn excludes_appended() {
        let g = global("r");
        let mut d = drive("x");
        d.excludes = Some(vec!["*.tmp".to_string(), "cache/".to_string()]);
        let mount = std::path::Path::new("/mnt/usb");
        let cmd = build_command(&args_for(mount, &g, &d)).unwrap();
        let collected: Vec<_> = cmd.get_args().collect();
        let exclude_count = collected
            .iter()
            .filter(|a| **a == std::ffi::OsStr::new("--exclude"))
            .count();
        assert_eq!(exclude_count, 2);
        assert!(collected.contains(&std::ffi::OsStr::new("*.tmp")));
        assert!(collected.contains(&std::ffi::OsStr::new("cache/")));
    }

    #[test]
    fn empty_name_is_error() {
        let g = global("r");
        let d = drive("!!! ###");
        let mount = std::path::Path::new("/mnt/usb");
        assert!(build_command(&args_for(mount, &g, &d)).is_err());
    }
}
