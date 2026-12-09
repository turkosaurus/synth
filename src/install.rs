//! `synth install` and `synth uninstall`: put the running binary on PATH,
//! or take it off. `update` swaps binaries with the same `place`.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context};

/// The binary's name, without the platform's executable suffix.
pub(crate) const BIN: &str = "synth";

/// The binary's file name, installed and inside release archives.
#[cfg(windows)]
pub(crate) const FILE: &str = "synth.exe";
#[cfg(not(windows))]
pub(crate) const FILE: &str = "synth";

const XDG_BIN_HOME: &str = "XDG_BIN_HOME";
const HOME: &str = "HOME";
/// Windows' home, used when `HOME` is not set
const USERPROFILE: &str = "USERPROFILE";
const PATH: &str = "PATH";
const SHELL: &str = "SHELL";
const XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
/// The XDG spec's user bin directory, under `$HOME`.
const LOCAL_BIN: [&str; 2] = [".local", "bin"];

/// What `install` did.
#[derive(Debug)]
pub enum Installed {
    /// The running binary is the installed one.
    Already(PathBuf),
    /// The running binary was copied here.
    Copied(PathBuf),
}

/// The shell whose profile puts the install folder on PATH.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shell {
    Zsh,
    Bash,
    Fish,
    /// PowerShell, which `install.ps1` runs in.
    Windows,
    /// Any other Unix shell, assumed to read `~/.profile`.
    Other,
}

/// The user's shell, from the last component of `$SHELL`.
/// Windows is always PowerShell.
fn shell(var: Option<&OsStr>, windows: bool) -> Shell {
    if windows {
        return Shell::Windows;
    }
    match var
        .map(Path::new)
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
    {
        Some("zsh") => Shell::Zsh,
        Some("bash") => Shell::Bash,
        Some("fish") => Shell::Fish,
        _ => Shell::Other,
    }
}

/// Where a yes puts the install folder on PATH.
#[derive(Debug, PartialEq)]
enum Target {
    /// a shell profile, which gets one line
    Profile(PathBuf),
    /// the Windows user PATH, which PowerShell sets
    UserPath,
    /// no home to find a profile in, so the user adds it
    Unknown,
}

/// How to put the install folder on PATH for good.
#[derive(Debug, PartialEq)]
struct Fix {
    /// the target as the user reads it
    name: String,
    target: Target,
    /// the profile's line, or on Windows the PowerShell that adds the
    /// folder unless the user PATH has it
    line: String,
    /// what the user runs to do it themselves
    command: String,
}

/// How to put `dir` on PATH for `shell`. Profiles are under `home`, and
/// fish's under `config`, `$XDG_CONFIG_HOME`, when that is absolute.
/// macOS terminals open login shells, which read `.bash_profile`.
fn fix(dir: &Path, shell: Shell, macos: bool, home: Option<&Path>, config: Option<&Path>) -> Fix {
    let dir = dir.display();
    if shell == Shell::Windows {
        return Fix {
            name: "your user PATH".to_owned(),
            target: Target::UserPath,
            line: format!(
                "$p = [Environment]::GetEnvironmentVariable('Path','User'); \
                 if (($p -split ';') -notcontains '{dir}') {{ \
                 [Environment]::SetEnvironmentVariable('Path', \
                 (@($p, '{dir}') | Where-Object {{ $_ }}) -join ';', 'User') }}"
            ),
            command: format!(
                "[Environment]::SetEnvironmentVariable('Path', \
                 [Environment]::GetEnvironmentVariable('Path','User') + ';{dir}', 'User')"
            ),
        };
    }
    let export = format!(r#"export PATH="{dir}:$PATH""#);
    let (profile, line, command): (&[&str], _, _) = match shell {
        Shell::Zsh => (&[".zshrc"], export, None),
        Shell::Bash if macos => (&[".bash_profile"], export, None),
        Shell::Bash => (&[".bashrc"], export, None),
        Shell::Fish => {
            let add = format!("fish_add_path {dir}");
            (&["fish", "config.fish"], add.clone(), Some(add))
        }
        Shell::Windows | Shell::Other => (&[".profile"], export, None),
    };
    let base = match (shell, config.filter(|c| c.is_absolute())) {
        (Shell::Fish, Some(config)) => Some(config.to_path_buf()),
        (Shell::Fish, None) => home.map(|home| home.join(".config")),
        _ => home.map(Path::to_path_buf),
    };
    let path = base.map(|base| profile.iter().fold(base, |path, part| path.join(part)));
    let name = match &path {
        Some(path) => location(path, home, false),
        None => format!("~/{}", profile.join("/")),
    };
    let command = command.unwrap_or_else(|| format!("echo '{line}' >> {name}"));
    let target = path.map_or(Target::Unknown, Target::Profile);
    Fix {
        name,
        target,
        line,
        command,
    }
}

/// `dir` as the user would type it: under `home`, with `~` on Unix.
fn location(dir: &Path, home: Option<&Path>, windows: bool) -> String {
    match home.filter(|_| !windows).map(|home| dir.strip_prefix(home)) {
        Some(Ok(rest)) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(Ok(rest)) => {
            let parts: Vec<_> = rest.iter().map(OsStr::to_string_lossy).collect();
            format!("~/{}", parts.join("/"))
        }
        _ => dir.display().to_string(),
    }
}

/// How the PATH question gets its answer.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Consent {
    /// `--yes`
    Given,
    /// a terminal is there to answer
    Ask,
    /// no one to answer
    Absent,
}

/// `yes` answers the PATH question, with or without a terminal.
fn consent(yes: bool, terminal: bool) -> Consent {
    match (yes, terminal) {
        (true, _) => Consent::Given,
        (false, true) => Consent::Ask,
        (false, false) => Consent::Absent,
    }
}

/// Puts the install folder on PATH as `fix` says.
fn add(fix: &Fix) -> anyhow::Result<()> {
    match &fix.target {
        Target::Profile(path) => append(path, &fix.line),
        Target::UserPath => {
            let status = std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &fix.line])
                .status()
                .context("run powershell")?;
            if !status.success() {
                bail!("powershell exited with {status}");
            }
            Ok(())
        }
        Target::Unknown => bail!("no profile to add to"),
    }
}

/// Appends `line` to `path` unless a line of it already matches.
fn append(path: &Path, line: &str) -> anyhow::Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    if text.lines().any(|l| l.trim() == line) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let sep = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("open {}", path.display()))?;
    writeln!(file, "{sep}{line}").with_context(|| format!("write {}", path.display()))
}

/// Says where synth went; when `fix` is given, offers to put that on
/// PATH, or says how to; then says how to start playing, by full path
/// unless `on_path`, since a profile change reaches only new shells.
fn tell(
    location: &str,
    on_path: bool,
    fix: Option<&Fix>,
    consent: Consent,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> anyhow::Result<()> {
    writeln!(output, "{BIN} installed to {location}")?;
    if let Some(fix) = fix {
        let question = format!("{location} not in $PATH. Add it to {}?", fix.name);
        let yes = match (consent, &fix.target) {
            (_, Target::Unknown) | (Consent::Absent, _) => false,
            (Consent::Given, _) => {
                writeln!(output, "{question} [Y/n] y")?;
                true
            }
            (Consent::Ask, _) => crate::view::prompt::confirm(&question, input, output)?,
        };
        if yes {
            add(fix).with_context(|| format!("add {location} to {}", fix.name))?;
            writeln!(output, "added; open a new terminal to use it")?;
        } else {
            writeln!(
                output,
                "{location} not in $PATH. To fix, run:\n  {}",
                fix.command
            )?;
        }
    }
    let launch = match on_path {
        true => BIN.to_owned(),
        false => format!("{location}/{BIN}"),
    };
    writeln!(output, "To launch into play, run:\n  {launch} tui")?;
    Ok(())
}

/// Tells the user what `install` did, from this process's environment.
/// `yes` adds the folder to PATH without asking.
pub fn report(installed: &Installed, yes: bool) -> anyhow::Result<()> {
    let (to, copied) = match installed {
        Installed::Already(to) => (to, false),
        Installed::Copied(to) => (to, true),
    };
    let dir = to.parent().unwrap_or(to);
    let on_path = on_path(dir);
    let absolute = |var| {
        env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = absolute(HOME);
    let config = absolute(XDG_CONFIG_HOME);
    let shell = shell(env::var_os(SHELL).as_deref(), cfg!(windows));
    let fix = (copied && !on_path).then(|| {
        fix(
            dir,
            shell,
            cfg!(target_os = "macos"),
            home.as_deref(),
            config.as_deref(),
        )
    });
    let consent = consent(yes, std::io::stdin().is_terminal());
    tell(
        &location(dir, home.as_deref(), cfg!(windows)),
        on_path,
        fix.as_ref(),
        consent,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
    )
}

/// Whether `dir` is on this process's PATH.
fn on_path(dir: &Path) -> bool {
    env::var_os(PATH).is_some_and(|path| env::split_paths(&path).any(|d| d == dir))
}

/// The running binary, resolved through symlinks,
/// so a symlink on PATH acts on the file it points to.
pub(crate) fn exe() -> anyhow::Result<PathBuf> {
    env::current_exe()
        .and_then(fs::canonicalize)
        .context("find the running binary")
}

/// `$XDG_BIN_HOME`, else `~/.local/bin`, where `~` is `HOME`, or on
/// Windows, which does not set `HOME`, `USERPROFILE`.
/// The XDG spec names only `~/.local/bin`; `XDG_BIN_HOME` is not in it,
/// but installers such as uv honor it, uv uses the same folder on Windows,
/// and the spec ignores relative paths.
fn bin_dir(
    xdg: Option<OsString>,
    home: Option<OsString>,
    userprofile: Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let absolute = |value: Option<OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(xdg).or_else(|| {
        let home = absolute(home).or_else(|| windows.then(|| absolute(userprofile)).flatten())?;
        Some(LOCAL_BIN.iter().fold(home, |dir, part| dir.join(part)))
    })
}

/// Copies the running binary into the user's bin directory.
pub fn install() -> anyhow::Result<Installed> {
    let exe = exe()?;
    let Some(dir) = bin_dir(
        env::var_os(XDG_BIN_HOME),
        env::var_os(HOME),
        env::var_os(USERPROFILE),
        cfg!(windows),
    ) else {
        bail!("none of {XDG_BIN_HOME}, {HOME} or {USERPROFILE} is an absolute path");
    };
    let to = dir.join(FILE);
    if fs::canonicalize(&to).is_ok_and(|installed| installed == exe) {
        return Ok(Installed::Already(to));
    }
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let binary = fs::read(&exe).with_context(|| format!("read {}", exe.display()))?;
    place(&binary, &to)?;
    Ok(Installed::Copied(to))
}

/// Removes the running binary, wherever it was installed.
/// synth keeps no other files yet; when it does, they go here too.
pub fn uninstall() -> anyhow::Result<PathBuf> {
    let exe = exe()?;
    remove_running(&exe).with_context(|| format!("remove {}", exe.display()))?;
    remove_old(&exe);
    Ok(exe)
}

/// Unix deletes a running binary; the process keeps its inode until exit.
#[cfg(not(windows))]
fn remove_running(exe: &Path) -> std::io::Result<()> {
    fs::remove_file(exe)
}

/// Windows refuses to delete a running `.exe` but lets it be renamed. It
/// moves into the temp folder, which Windows cleans, or, when that is on
/// another drive a rename cannot cross, to `synth.exe.old` beside it, which
/// the next install or update removes.
#[cfg(windows)]
fn remove_running(exe: &Path) -> std::io::Result<()> {
    let temp = env::temp_dir().join(format!("{BIN}-{}.exe.old", std::process::id()));
    fs::rename(exe, &temp).or_else(|_| fs::rename(exe, exe.with_extension("exe.old")))
}

/// Writes `binary` beside `to` and renames it over `to`.
/// A rename within one directory is atomic. On Unix a running binary keeps
/// its old inode, so a process that replaces itself is unaffected.
pub(crate) fn place(binary: &[u8], to: &Path) -> anyhow::Result<()> {
    let staged = to.with_file_name(format!(".{BIN}-{}.tmp", std::process::id()));
    fs::write(&staged, binary).with_context(|| format!("write {}", staged.display()))?;
    let result = executable(&staged)
        .and_then(|()| set_aside(to))
        .and_then(|()| fs::rename(&staged, to));
    if let Err(e) = result {
        let _ = fs::remove_file(&staged);
        return Err(e).with_context(|| format!("replace {}", to.display()));
    }
    Ok(())
}

#[cfg(unix)]
fn executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Windows has no executable bit: the `.exe` name is what makes it run.
#[cfg(not(unix))]
fn executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Nothing to do on Unix, where a rename replaces a running binary.
#[cfg(not(windows))]
fn set_aside(_to: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(windows))]
fn remove_old(_exe: &Path) {}

/// Windows refuses to replace a running `.exe` but lets it be renamed, so
/// the old one moves to `synth.exe.old` first.
#[cfg(windows)]
fn set_aside(to: &Path) -> std::io::Result<()> {
    remove_old(to);
    match fs::rename(to, to.with_extension("exe.old")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Removes old copies that earlier runs set aside, beside `exe` or in the
/// temp folder, once nothing runs from them; one still running stays until
/// a later run.
#[cfg(windows)]
fn remove_old(exe: &Path) {
    let _ = fs::remove_file(exe.with_extension("exe.old"));
    if let Ok(entries) = fs::read_dir(env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&format!("{BIN}-")) && name.ends_with(".exe.old") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests;
