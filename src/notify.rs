use std::process::Command;

/// Context passed to a hook as environment variables, so the shell command can
/// tell which drive/event it is reacting to (useful for notifications).
#[derive(Default)]
pub struct HookContext<'a> {
    /// "success" | "failure" | "new_drive"
    pub event: &'a str,
    pub drive_name: Option<&'a str>,
    pub mount_point: Option<&'a str>,
    pub device: Option<&'a str>,
    pub error: Option<&'a str>,
}

/// Run an optional hook command if it is set.
pub fn run_hook_opt(shell_command: &Option<String>, ctx: &HookContext) {
    if let Some(cmd) = shell_command {
        run_hook(cmd, ctx);
    }
}

pub fn run_hook(shell_command: &str, ctx: &HookContext) {
    let mut command = Command::new("sh");
    command.args(["-c", shell_command]);
    command.env("PBC_EVENT", ctx.event);
    if let Some(v) = ctx.drive_name {
        command.env("PBC_DRIVE_NAME", v);
    }
    if let Some(v) = ctx.mount_point {
        command.env("PBC_MOUNT_POINT", v);
    }
    if let Some(v) = ctx.device {
        command.env("PBC_DEVICE", v);
    }
    if let Some(v) = ctx.error {
        command.env("PBC_ERROR", v);
    }

    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("warning: hook {:?} exited with {}", shell_command, status),
        Err(e) => eprintln!("warning: failed to run hook {:?}: {}", shell_command, e),
    }
}
