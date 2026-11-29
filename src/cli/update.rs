use std::io;
use std::process::Command;

#[cfg(not(windows))]
const UNIX_UPDATE_CMD: &str = "curl -fsSL https://nokky21.github.io/velm/install.sh | sh";
#[cfg(windows)]
const WINDOWS_UPDATE_CMD: &str = "irm https://nokky21.github.io/velm/install.ps1 | iex";

pub(super) fn run_update_command(args: &[String]) -> io::Result<i32> {
    let mut print_only = false;
    for arg in args {
        match arg.as_str() {
            "--print" | "--dry-run" => print_only = true,
            "-h" | "--help" => {
                print_help();
                return Ok(0);
            }
            other => {
                eprintln!("unknown option for `velm update`: {other}");
                print_help();
                return Ok(2);
            }
        }
    }

    let cmd_text = update_command_string();
    if print_only {
        println!("{cmd_text}");
        return Ok(0);
    }

    println!("Updating velm (SHA-256 verified release installer)...");
    println!("  {cmd_text}");

    // Best-effort stop of any running local server so the new version starts cleanly.
    let _ = super::send_request(&crate::api::schema::Request {
        id: "cli:update:stop-server".into(),
        method: crate::api::schema::Method::ServerStop(crate::api::schema::EmptyParams::default()),
    });

    let status = run_platform_updater()?;
    if status.success() {
        Ok(0)
    } else {
        Ok(status.code().unwrap_or(1))
    }
}

fn update_command_string() -> &'static str {
    #[cfg(windows)]
    {
        WINDOWS_UPDATE_CMD
    }
    #[cfg(not(windows))]
    {
        UNIX_UPDATE_CMD
    }
}

#[cfg(windows)]
fn run_platform_updater() -> io::Result<std::process::ExitStatus> {
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            WINDOWS_UPDATE_CMD,
        ])
        .status()
}

#[cfg(not(windows))]
fn run_platform_updater() -> io::Result<std::process::ExitStatus> {
    Command::new("/bin/sh")
        .args(["-c", UNIX_UPDATE_CMD])
        .status()
}

fn print_help() {
    println!("Update velm to the latest SHA-256 verified GitHub release.");
    println!();
    println!("Usage: velm update [--print]");
    println!("  --print, --dry-run   Print the update command without executing it");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_print_flag_succeeds_without_running_network() {
        assert_eq!(run_update_command(&["--print".into()]).unwrap(), 0);
        assert!(update_command_string().contains("nokky21.github.io/velm/install."));
    }
}
