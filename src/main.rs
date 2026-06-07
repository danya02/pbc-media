mod backup;
mod cli;
mod config;
mod notify;
mod slug;
mod udisks;

use std::path::Path;
use std::process;

use anyhow::Result;
use clap::Parser;

use backup::{BackupArgs, run_backup};
use cli::{Args, Command};
use config::{
    DRIVE_CONFIG_FILENAME, GlobalConfig, load_drive_config, load_global_config,
    write_drive_config_template,
};
use notify::{HookContext, run_hook_opt};

fn main() {
    let args = Args::parse();
    let code = match run(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {:#}", e);
            1
        }
    };
    process::exit(code);
}

fn run(args: Args) -> Result<()> {
    match args.command {
        Command::Backup { mount_point } => backup_mounted(&mount_point),
        Command::Device { device_path } => backup_device(&device_path),
    }
}

fn backup_mounted(mount_point: &Path) -> Result<()> {
    let global = load_global_config()?;
    process_drive(&global, mount_point, None)
}

fn backup_device(device_path: &Path) -> Result<()> {
    let global = load_global_config()?;
    let device = device_path.to_string_lossy().into_owned();

    let mount_point = match udisks::mount(device_path) {
        Ok(mp) => mp,
        Err(e) => {
            let err = format!("{:#}", e);
            run_hook_opt(
                &global.on_failure,
                &HookContext {
                    event: "failure",
                    device: Some(&device),
                    error: Some(&err),
                    ..Default::default()
                },
            );
            return Err(e);
        }
    };

    // The guard ensures the drive is always unmounted and powered off when this
    // function returns, no matter how `process_drive` exits (success, backup
    // failure, or a malformed config error).
    let _guard = EjectGuard {
        device: device_path,
    };

    process_drive(&global, &mount_point, Some(&device))
}

/// Shared logic for both subcommands once a mount point is available.
///
/// `device` is `Some` only in `device` mode; it is used purely to vary user
/// messages and to populate hook context.
fn process_drive(global: &GlobalConfig, mount_point: &Path, device: Option<&str>) -> Result<()> {
    let mp_str = mount_point.to_str();

    let config_path = mount_point.join(DRIVE_CONFIG_FILENAME);
    if !config_path.exists() {
        return match write_drive_config_template(mount_point) {
            Ok(()) => {
                let next_step = if device.is_some() {
                    "plug the drive back in"
                } else {
                    "run again"
                };
                println!(
                    "Created {} — edit it to enable backups, then {}.",
                    config_path.display(),
                    next_step
                );
                run_hook_opt(
                    &global.on_new_drive,
                    &HookContext {
                        event: "new_drive",
                        mount_point: mp_str,
                        device,
                        ..Default::default()
                    },
                );
                Ok(())
            }
            Err(e) => {
                let err = format!("{:#}", e);
                run_hook_opt(
                    &global.on_failure,
                    &HookContext {
                        event: "failure",
                        mount_point: mp_str,
                        device,
                        error: Some(&err),
                        ..Default::default()
                    },
                );
                Err(e)
            }
        };
    }

    let drive = match load_drive_config(mount_point) {
        Ok(d) => d,
        Err(e) => {
            let err = format!("{:#}", e);
            run_hook_opt(
                &global.on_failure,
                &HookContext {
                    event: "failure",
                    mount_point: mp_str,
                    device,
                    error: Some(&err),
                    ..Default::default()
                },
            );
            return Err(e);
        }
    };

    if !drive.enabled {
        println!("Backup is disabled for this drive (enabled = false in config).");
        return Ok(());
    }

    let result = run_backup(&BackupArgs {
        mount_point,
        global,
        drive: &drive,
    });

    match &result {
        Ok(()) => run_hook_opt(
            &global.on_success,
            &HookContext {
                event: "success",
                drive_name: Some(&drive.name),
                mount_point: mp_str,
                device,
                ..Default::default()
            },
        ),
        Err(e) => {
            let err = format!("{:#}", e);
            run_hook_opt(
                &global.on_failure,
                &HookContext {
                    event: "failure",
                    drive_name: Some(&drive.name),
                    mount_point: mp_str,
                    device,
                    error: Some(&err),
                },
            );
        }
    }

    result
}

/// Unmounts and powers off the device when dropped, so cleanup always runs.
struct EjectGuard<'a> {
    device: &'a Path,
}

impl Drop for EjectGuard<'_> {
    fn drop(&mut self) {
        warn_on_err(udisks::unmount(self.device), "unmount");
        warn_on_err(udisks::power_off(self.device), "power-off");
    }
}

fn warn_on_err(result: Result<()>, operation: &str) {
    if let Err(e) = result {
        eprintln!("warning: {} failed: {:#}", operation, e);
    }
}
