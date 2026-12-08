//! The install on a Windows machine (ADR 0035): PowerShell commands, one directory per version in
//! `%LOCALAPPDATA%\poimen-server\machine` and the file `current` there that names the installed one
//! (read by the connection, `poimen_client::ssh::windows_server`).
//!
//! Every command is one line in the syntax of Windows PowerShell 5.1 (no `&&`, no `||`), and holds no
//! double quote: sshd puts the whole command between two. The user's directory is only ever the
//! value of a variable on the machine, so no character of a user name is read as PowerShell.

use poimen_client::protocol::Channel;

use super::{CONSOLE_MARKER, Names, PlanStep};

/// The step that removes versions nothing runs from.
pub(super) const CLEAN: &str = "clean";

/// What `sh`, `cmd` and PowerShell all accept, and answer differently.
pub(super) const SHELL_PROBE: &str = "echo $PSVersionTable.PSVersion.Major; echo %OS%";

/// The release target; arm64 is none.
const TARGET: &str = "x86_64-pc-windows-msvc";

/// The archive inside the staging directory.
const ARCHIVE: &str = "archive.tar.gz";

/// A PowerShell function that is true when a program of the directory `$p` runs: Windows refuses
/// to open the file of a running program for writing. Nothing is written.
const RUNS: &str = "function Runs($p) { foreach ($f in [IO.Directory]::GetFiles($p, '*.exe')) { \
     try { [IO.File]::Open($f, 'Open', 'ReadWrite', 'None').Dispose() } catch { return $true } }; return $false }";

/// `'text'` for PowerShell, which also takes typographic quotes for the single quote.
pub(super) fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// Whether the answer to [`SHELL_PROBE`] is that of a supported PowerShell; `cmd` and another
/// PowerShell are refused, and any other answer is a shell that is asked with `uname`.
pub(super) fn is_powershell(machine: &str, answer: &str) -> Result<bool, String> {
    let first = answer.lines().next().unwrap_or("").trim();
    match first.parse::<u32>() {
        Ok(5 | 7..) => Ok(true),
        Ok(version) => Err(refused_shell(machine, &format!("PowerShell {version}"))),
        Err(_) if answer.contains("Windows_NT") => Err(refused_shell(machine, "cmd")),
        Err(_) => Ok(false),
    }
}

/// The error for a Windows machine whose ssh connection runs in `shell`.
pub(super) fn refused_shell(machine: &str, shell: &str) -> String {
    format!(
        "the ssh connection to {machine} runs in {shell}; on Windows poimen needs Windows PowerShell 5.1 or PowerShell 7 or later. \
         Set it as the DefaultShell of the OpenSSH server in an elevated PowerShell on {machine}, then try again: \
         New-ItemProperty -Path HKLM:\\SOFTWARE\\OpenSSH -Name DefaultShell -Value C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -PropertyType String -Force"
    )
}

/// `body` with `$d` (the install directory) and `$s` (the staging directory) set; an error ends
/// the command with its message alone and exit code 1.
fn script(channel: Channel, body: &str) -> String {
    let dir = quote(&format!("{}\\machine", channel.named("poimen-server")));
    format!(
        "$ErrorActionPreference = 'Stop'; try {{ $d = Join-Path $env:LOCALAPPDATA {dir}; $s = Join-Path $d '.install'; {body} }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
    )
}

/// The read-only question for the system, its native architecture (the registry value is not that
/// of an emulated process) and the installed version, as `key=value` lines.
pub(super) fn system_probe(channel: Channel) -> String {
    format!(
        "'os=' + $env:OS; if ($env:OS -eq 'Windows_NT') {{ {} }}",
        script(
            channel,
            "'arch=' + (Get-ItemProperty -LiteralPath 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment').PROCESSOR_ARCHITECTURE; \
             $c = Join-Path $d 'current'; \
             if (Test-Path -LiteralPath $c) { 'current=' + ([string](Get-Content -LiteralPath $c -TotalCount 1)).Trim() }"
        )
    )
}

fn value<'a>(answer: &'a str, key: &str) -> &'a str {
    answer
        .lines()
        .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
        .unwrap_or("")
}

/// The release target of the answer to [`system_probe`].
pub(super) fn target_of(answer: &str) -> Result<&'static str, String> {
    match (value(answer, "os"), value(answer, "arch")) {
        ("Windows_NT", "AMD64") => Ok(TARGET),
        ("Windows_NT", arch) => Err(format!(
            "poimen installs the server on Windows only on x86_64; this machine reports {arch:?}"
        )),
        _ => Err(
            "poimen supports PowerShell as the shell of the ssh connection only on Windows".into(),
        ),
    }
}

/// The directory of the installed version in the answer to [`system_probe`], as shown.
pub(super) fn existing(channel: Channel, answer: &str) -> Option<String> {
    let current = value(answer, "current");
    (!current.is_empty()).then(|| shown_dir(channel, current))
}

/// The directory of a version, as shown.
pub(super) fn shown_dir(channel: Channel, version: &str) -> String {
    format!(
        "%LOCALAPPDATA%\\{}\\machine\\{version}",
        channel.named("poimen-server")
    )
}

const REMOVE_STAGE: &str =
    "if (Test-Path -LiteralPath $s) { Remove-Item -LiteralPath $s -Recurse -Force }";

/// What removes the staging directory.
pub(super) fn cleanup(channel: Channel) -> String {
    script(channel, REMOVE_STAGE)
}

/// The steps with their exact commands.
pub(super) fn steps(channel: Channel, names: &Names, version: &str, sha256: &str) -> Vec<PlanStep> {
    let [server, host, scripts, console] = [
        &names.server,
        &names.host,
        &names.agent_scripts,
        &names.console,
    ]
    .map(|n| quote(n));
    let (version, sha256, archive) = (quote(version), quote(sha256), quote(ARCHIVE));
    let step = |id, label, body: String| PlanStep {
        id,
        label,
        command: script(channel, &body),
    };
    // Checked before anything is moved: a locked program stops the install, nothing stops it.
    let locked = quote(&format!(
        "{} (or a program next to it) is running and Windows locks its file, so this version cannot be replaced. \
         poimen stopped nothing and the installed files are unchanged; end it on the machine, then install again: ",
        names.server
    ));
    vec![
        step(
            "mkdir",
            "Create the staging directory",
            format!("{REMOVE_STAGE}; [void][IO.Directory]::CreateDirectory($s)"),
        ),
        // Bytes, never a PowerShell pipeline; tar runs in the directory, so it gets no path.
        step(
            "copy",
            "Copy the archive, check its SHA-256 and unpack it into the staging directory",
            format!(
                "$a = Join-Path $s {archive}; $f = [IO.File]::Create($a); \
                 try {{ [Console]::OpenStandardInput().CopyTo($f) }} finally {{ $f.Dispose() }}; \
                 if ((Get-FileHash -LiteralPath $a -Algorithm SHA256).Hash -ne {sha256}) {{ throw 'the archive did not arrive intact (SHA-256)' }}; \
                 Set-Location -LiteralPath $s; \
                 & (Join-Path $env:SystemRoot 'System32\\tar.exe') -xzf {archive}; \
                 if ($LASTEXITCODE -ne 0) {{ throw 'tar.exe failed' }}; \
                 Remove-Item -LiteralPath $a"
            ),
        ),
        step(
            "verify",
            "Check the staged binaries (--version)",
            format!(
                "$names = @({server}, {host}, {scripts}); \
                 if (Test-Path -LiteralPath (Join-Path $s {console})) {{ $names += {console} }}; \
                 foreach ($n in $names) {{ \
                 if ($n -eq {console}) {{ '{CONSOLE_MARKER}' }}; \
                 & (Join-Path $s $n) --version; \
                 if ($LASTEXITCODE -ne 0) {{ throw ($n + ' --version failed') }} }}"
            ),
        ),
        // `$o` is this same version of an earlier install, put back when a later part fails.
        step(
            "move",
            "Move them into place and make them the current version",
            format!(
                "{RUNS}; $v = Join-Path $d {version}; $o = Join-Path $d '.old'; $c = Join-Path $d 'current'; $n = Join-Path $d 'current.new'; $moved = $false; \
                 $had = Test-Path -LiteralPath $v; \
                 if ($had) {{ if (Runs $v) {{ throw ({locked} + $v) }}; \
                 if (Test-Path -LiteralPath $o) {{ Remove-Item -LiteralPath $o -Recurse -Force }}; \
                 [IO.Directory]::Move($v, $o) }}; \
                 try {{ [IO.Directory]::Move($s, $v); $moved = $true; \
                 [IO.File]::WriteAllText($n, {version}); \
                 if (Test-Path -LiteralPath $c) {{ [IO.File]::Replace($n, $c, [NullString]::Value) }} else {{ [IO.File]::Move($n, $c) }} }} \
                 catch {{ $e = $_.Exception.Message; \
                 if ($moved) {{ [IO.Directory]::Move($v, $s) }}; \
                 if ($had) {{ [IO.Directory]::Move($o, $v) }}; \
                 throw $e }}"
            ),
        ),
        // Only directories that hold a server, and never the one `current` names.
        step(
            CLEAN,
            "Remove older versions that nothing runs from",
            format!(
                "{RUNS}; foreach ($p in [IO.Directory]::GetDirectories($d)) {{ \
                 if (([IO.Path]::GetFileName($p) -ne {version}) -and (Test-Path -LiteralPath (Join-Path $p {server})) -and -not (Runs $p)) \
                 {{ Remove-Item -LiteralPath $p -Recurse -Force }} }}"
            ),
        ),
    ]
}
