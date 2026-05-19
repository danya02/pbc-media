use std::process::Command;

pub fn run_hook(shell_command: &str) {
    match Command::new("sh").args(["-c", shell_command]).status() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("warning: hook {:?} exited with {}", shell_command, status),
        Err(e) => eprintln!("warning: failed to run hook {:?}: {}", shell_command, e),
    }
}
