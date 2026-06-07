use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Deserialize, Debug)]
pub struct GlobalConfig {
    pub repository: String,
    pub password: Option<String>,
    pub default_namespace: Option<String>,
    pub on_success: Option<String>,
    pub on_failure: Option<String>,
    pub on_new_drive: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct DriveConfig {
    pub enabled: bool,
    pub name: String,
    pub namespace: Option<String>,
    pub excludes: Option<Vec<String>>,
}

pub fn load_global_config() -> Result<GlobalConfig> {
    let candidates = global_config_paths();
    for path in &candidates {
        if path.exists() {
            let text =
                fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
            return toml::from_str(&text).with_context(|| format!("parsing {}", path.display()));
        }
    }
    bail!(
        "no global config found; create one at {}",
        candidates[0].display()
    )
}

fn global_config_paths() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let non_empty = |s: std::ffi::OsString| (!s.is_empty()).then_some(s);
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").and_then(non_empty) {
        paths.push(Path::new(&xdg).join("pbc-media/config.toml"));
    } else if let Some(home) = std::env::var_os("HOME").and_then(non_empty) {
        paths.push(Path::new(&home).join(".config/pbc-media/config.toml"));
    }
    paths.push("/etc/pbc-media/config.toml".into());
    paths
}

pub const DRIVE_CONFIG_FILENAME: &str = "PBC-CONFIG.toml";

pub const DRIVE_CONFIG_TEMPLATE: &str = "\
# Proxmox Backup Client Media config file. This file is auto-generated on first detection.
# Set enabled = true and fill in the fields below to enable backups for this drive.
enabled = false
name = \"Unnamed drive\"
# namespace = \"portable-drives\"
# excludes = [\"*.tmp\", \"cache/\"]
";

pub fn load_drive_config(mount_point: &Path) -> Result<DriveConfig> {
    let path = mount_point.join(DRIVE_CONFIG_FILENAME);
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn write_drive_config_template(mount_point: &Path) -> Result<()> {
    let path = mount_point.join(DRIVE_CONFIG_FILENAME);
    fs::write(&path, DRIVE_CONFIG_TEMPLATE)
        .with_context(|| format!("writing template to {}", path.display()))
}
