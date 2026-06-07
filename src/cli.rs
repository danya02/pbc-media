use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "pbc-media",
    version,
    about = "Back up removable media to Proxmox Backup Server"
)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Back up an already-mounted directory
    Backup {
        /// Path where the drive is already mounted
        mount_point: PathBuf,
    },
    /// Mount a block device, back it up, then unmount and power off
    Device {
        /// Block device path, e.g. /dev/sdb1
        device_path: PathBuf,
    },
}
