use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn mount(device: &Path) -> Result<PathBuf> {
    let output = Command::new("udisksctl")
        .args(["mount", "--no-user-interaction", "-b"])
        .arg(device)
        .output()
        .context("failed to run udisksctl mount")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // If the drive was already mounted (e.g. by a desktop automounter or a
        // previous failed run), reuse the existing mount point instead of
        // failing — the eject guard will still unmount it afterwards.
        if let Some(mp) = parse_already_mounted(&stderr) {
            return Ok(mp);
        }
        bail!("udisksctl mount failed: {}", stderr.trim());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_mount_point(&stdout)
}

pub fn unmount(device: &Path) -> Result<()> {
    let status = Command::new("udisksctl")
        .args(["unmount", "--no-user-interaction", "-b"])
        .arg(device)
        .status()
        .context("failed to run udisksctl unmount")?;

    if !status.success() {
        bail!("udisksctl unmount exited with {}", status);
    }
    Ok(())
}

pub fn power_off(device: &Path) -> Result<()> {
    let status = Command::new("udisksctl")
        .args(["power-off", "--no-user-interaction", "-b"])
        .arg(device)
        .status()
        .context("failed to run udisksctl power-off")?;

    if !status.success() {
        bail!("udisksctl power-off exited with {}", status);
    }
    Ok(())
}

pub fn parse_mount_point(stdout: &str) -> Result<PathBuf> {
    // udisksctl outputs: "Mounted /dev/sdX at /run/media/user/LABEL.\n"
    let marker = " at ";
    match stdout.rfind(marker) {
        Some(pos) => {
            let tail = stdout[pos + marker.len()..].trim();
            let path = tail.trim_end_matches('.');
            if path.is_empty() {
                bail!(
                    "could not parse mount point from udisksctl output: {:?}",
                    stdout
                );
            }
            Ok(PathBuf::from(path))
        }
        None => bail!(
            "unexpected udisksctl output (no ' at ' found): {:?}",
            stdout
        ),
    }
}

/// Extract the existing mount point from an "already mounted" udisksctl error.
///
/// The message looks like:
///   Error mounting /dev/sdb1: GDBus.Error:...AlreadyMounted: Device /dev/sdb1
///   is already mounted at `/run/media/user/LABEL'.
pub fn parse_already_mounted(stderr: &str) -> Option<PathBuf> {
    let marker = "already mounted at ";
    let pos = stderr.find(marker)? + marker.len();
    let tail = stderr[pos..].trim();
    // udisks wraps the path as `...' — strip the surrounding quoting and any
    // trailing period.
    let path = tail.trim_start_matches('`').trim_end_matches(['.', '\'']);
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn already_mounted_parsed() {
        let stderr = "Error mounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.AlreadyMounted: Device /dev/sdb1 is already mounted at `/run/media/user/LABEL'.\n";
        assert_eq!(
            parse_already_mounted(stderr),
            Some(PathBuf::from("/run/media/user/LABEL"))
        );
    }

    #[test]
    fn already_mounted_path_with_space() {
        let stderr = "...is already mounted at `/run/media/user/My Drive'.\n";
        assert_eq!(
            parse_already_mounted(stderr),
            Some(PathBuf::from("/run/media/user/My Drive"))
        );
    }

    #[test]
    fn not_already_mounted_returns_none() {
        assert_eq!(
            parse_already_mounted("Error mounting: permission denied"),
            None
        );
    }

    #[test]
    fn normal_output() {
        let mp = parse_mount_point("Mounted /dev/sdb1 at /run/media/user/MY_DRIVE.\n").unwrap();
        assert_eq!(mp, PathBuf::from("/run/media/user/MY_DRIVE"));
    }

    #[test]
    fn path_with_space() {
        let mp = parse_mount_point("Mounted /dev/sdb1 at /run/media/user/My Drive.\n").unwrap();
        assert_eq!(mp, PathBuf::from("/run/media/user/My Drive"));
    }

    #[test]
    fn no_trailing_period() {
        let mp = parse_mount_point("Mounted /dev/sdb1 at /run/media/user/LABEL\n").unwrap();
        assert_eq!(mp, PathBuf::from("/run/media/user/LABEL"));
    }

    #[test]
    fn missing_at_marker_is_error() {
        assert!(parse_mount_point("something unexpected\n").is_err());
    }

    #[test]
    fn device_name_containing_at() {
        // rfind means we pick the last " at ", which is the path
        let mp = parse_mount_point("Mounted /dev/disk/by-id/usb-drive at /mnt/usb.\n").unwrap();
        assert_eq!(mp, PathBuf::from("/mnt/usb"));
    }
}
