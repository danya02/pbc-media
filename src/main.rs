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
    DRIVE_CONFIG_FILENAME, load_drive_config, load_global_config, write_drive_config_template,
};
use notify::run_hook;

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

    let config_path = mount_point.join(DRIVE_CONFIG_FILENAME);
    if !config_path.exists() {
        match write_drive_config_template(mount_point) {
            Ok(()) => {
                println!(
                    "Created {} — edit it to enable backups, then run again.",
                    config_path.display()
                );
                if let Some(cmd) = &global.on_new_drive {
                    run_hook(cmd);
                }
            }
            Err(e) => {
                if let Some(cmd) = &global.on_failure {
                    run_hook(cmd);
                }
                return Err(e);
            }
        }
        return Ok(());
    }

    let drive = load_drive_config(mount_point)?;
    if !drive.enabled {
        println!("Backup is disabled for this drive (enabled = false in config).");
        return Ok(());
    }

    let result = run_backup(&BackupArgs {
        mount_point,
        global: &global,
        drive: &drive,
    });

    match &result {
        Ok(()) => {
            if let Some(cmd) = &global.on_success {
                run_hook(cmd);
            }
        }
        Err(_) => {
            if let Some(cmd) = &global.on_failure {
                run_hook(cmd);
            }
        }
    }

    result
}

fn backup_device(device_path: &Path) -> Result<()> {
    let global = load_global_config()?;

    let mount_point = match udisks::mount(device_path) {
        Ok(mp) => mp,
        Err(e) => {
            if let Some(cmd) = &global.on_failure {
                run_hook(cmd);
            }
            return Err(e);
        }
    };

    let config_path = mount_point.join(DRIVE_CONFIG_FILENAME);
    if !config_path.exists() {
        match write_drive_config_template(&mount_point) {
            Ok(()) => {
                println!(
                    "Created {} — edit it to enable backups, then plug the drive back in.",
                    config_path.display()
                );
                if let Some(cmd) = &global.on_new_drive {
                    run_hook(cmd);
                }
            }
            Err(e) => {
                if let Some(cmd) = &global.on_failure {
                    run_hook(cmd);
                }
                // drive is read-only or unwritable; still eject cleanly
                warn_on_err(udisks::unmount(device_path), "unmount");
                warn_on_err(udisks::power_off(device_path), "power-off");
                return Err(e);
            }
        }
        warn_on_err(udisks::unmount(device_path), "unmount");
        warn_on_err(udisks::power_off(device_path), "power-off");
        return Ok(());
    }

    let drive = load_drive_config(&mount_point)?;
    if !drive.enabled {
        warn_on_err(udisks::unmount(device_path), "unmount");
        warn_on_err(udisks::power_off(device_path), "power-off");
        return Ok(());
    }

    let result = run_backup(&BackupArgs {
        mount_point: &mount_point,
        global: &global,
        drive: &drive,
    });

    match &result {
        Ok(()) => {
            if let Some(cmd) = &global.on_success {
                run_hook(cmd);
            }
        }
        Err(_) => {
            if let Some(cmd) = &global.on_failure {
                run_hook(cmd);
            }
        }
    }

    warn_on_err(udisks::unmount(device_path), "unmount");
    warn_on_err(udisks::power_off(device_path), "power-off");

    result
}

fn warn_on_err(result: Result<()>, operation: &str) {
    if let Err(e) = result {
        eprintln!("warning: {} failed: {:#}", operation, e);
    }
}
