//! The command line of the ssh that reaches a machine's server.

use poimen_protocol::Channel;

/// The server's command on a Windows machine, for PowerShell 5.1 and 7 (ADR 0035): the
/// `poimen-server.exe` of the version that `%LOCALAPPDATA%\\poimen-server\\machine\\current` names.
/// Without an install it fails as a missing program does on Linux (exit 127). No double quote: sshd
/// puts the whole command between two. Arguments may follow.
pub fn windows_server(channel: Channel) -> String {
    let dir = channel.named("poimen-server");
    let exe = channel.server_program(true);
    format!(
        "$d = Join-Path $env:LOCALAPPDATA '{dir}\\machine'; $c = Join-Path $d 'current'; \
         if (-not (Test-Path -LiteralPath $c)) {{ [Console]::Error.WriteLine('{exe}: command not found, ' + $c + ' does not exist'); exit 127 }}; \
         $v = ([string](Get-Content -LiteralPath $c -TotalCount 1)).Trim(); \
         & (Join-Path (Join-Path $d $v) '{exe}')"
    )
}

/// The arguments of ssh for `target`: no terminal, never a prompt, bounded connect, a dead link
/// noticed within 45 s, and the server of this build's channel in stdio mode.
pub fn ssh_args(target: &str, server: &str) -> Vec<String> {
    ssh_args_with(target, server, &[])
}

/// [`ssh_args`] with extra ssh options (the connection sharing of #1012) before the target.
pub fn ssh_args_with(target: &str, server: &str, extra: &[String]) -> Vec<String> {
    let fixed = [
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
    ];
    fixed
        .iter()
        .map(|s| (*s).to_owned())
        .chain(extra.iter().cloned())
        .chain(["--", target, server, "stdio"].map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_command_is_one_line_for_both_powershells() {
        let command = windows_server(Channel::Stable);
        assert!(command.contains(r"'poimen-server\machine'"), "{command}");
        assert!(command.ends_with("'poimen-server.exe')"), "{command}");
        for refused in ["\"", "\n", "&&", "||"] {
            assert!(!command.contains(refused), "{refused:?} in {command}");
        }
        let rc = windows_server(Channel::Rc);
        assert!(rc.contains(r"'poimen-server-rc\machine'"), "{rc}");
        assert!(rc.ends_with("'poimen-server-rc.exe')"), "{rc}");
        let args = ssh_args("win", &command);
        assert_eq!(args[args.len() - 2..], [command.as_str(), "stdio"]);
    }

    #[test]
    fn shared_connection_options_come_before_the_target() {
        let extra = vec!["-o".to_owned(), "ControlMaster=auto".to_owned()];
        let args = ssh_args_with("box", "poimen-server", &extra);
        let at = |x: &str| args.iter().position(|a| a == x).unwrap();
        assert!(at("ControlMaster=auto") < at("--"));
        assert_eq!(&args[at("--") + 1..], ["box", "poimen-server", "stdio"]);
        assert_eq!(
            ssh_args_with("box", "poimen-server", &[]),
            ssh_args("box", "poimen-server")
        );
    }
}
