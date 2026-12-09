use super::*;

/// `path`, a Unix-style absolute path, made absolute on the test host:
/// Windows needs a drive, so `/h` becomes `C:/h` there.
fn abs(path: &str) -> PathBuf {
    match cfg!(windows) {
        true => PathBuf::from(format!("C:{path}")),
        false => PathBuf::from(path),
    }
}

/// An environment value: absolute ones go through [`abs`], relative
/// ones are passed as written.
fn var(value: &str) -> OsString {
    match value.starts_with('/') {
        true => abs(value).into_os_string(),
        false => OsString::from(value),
    }
}

fn dir(xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    bin_dir(xdg.map(var), home.map(var), None, false)
}

#[test]
fn windows_falls_back_to_userprofile() {
    let profile = Some(var("/users/me"));
    assert_eq!(
        bin_dir(None, None, profile.clone(), true),
        Some(abs("/users/me/.local/bin"))
    );
    assert_eq!(
        bin_dir(None, Some(var("/h")), profile.clone(), true),
        Some(abs("/h/.local/bin")),
        "HOME still wins when set"
    );
    assert_eq!(bin_dir(None, None, profile, false), None, "Unix ignores it");
}

#[test]
fn place_replaces_an_existing_binary() {
    let dir = std::env::temp_dir().join(format!("synth-place-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let to = dir.join(FILE);
    fs::write(&to, b"old").unwrap();
    place(b"new", &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bin_dir_prefers_xdg() {
    assert_eq!(dir(Some("/x/bin"), Some("/h")), Some(abs("/x/bin")));
    assert_eq!(dir(None, Some("/h")), Some(abs("/h/.local/bin")));
}

#[test]
fn bin_dir_ignores_relative_paths() {
    assert_eq!(dir(Some("bin"), Some("/h")), Some(abs("/h/.local/bin")));
    assert_eq!(dir(Some(""), Some("/h")), Some(abs("/h/.local/bin")));
    assert_eq!(dir(None, Some("h")), None);
    assert_eq!(dir(None, None), None);
}

#[test]
fn shell_comes_from_the_last_part_of_shell() {
    let unix = |var: Option<&str>| shell(var.map(OsStr::new), false);
    assert_eq!(unix(Some("/bin/zsh")), Shell::Zsh);
    assert_eq!(unix(Some("/usr/local/bin/bash")), Shell::Bash);
    assert_eq!(unix(Some("/opt/homebrew/bin/fish")), Shell::Fish);
    assert_eq!(unix(Some("/bin/dash")), Shell::Other);
    assert_eq!(unix(None), Shell::Other);
    assert_eq!(shell(Some(OsStr::new("/bin/zsh")), true), Shell::Windows);
}

#[test]
fn location_shortens_home_on_unix() {
    let home = Some(Path::new("/h"));
    assert_eq!(
        location(Path::new("/h/.local/bin"), home, false),
        "~/.local/bin"
    );
    assert_eq!(location(Path::new("/h"), home, false), "~");
    assert_eq!(location(Path::new("/hx/bin"), home, false), "/hx/bin");
    assert_eq!(location(Path::new("/x/bin"), None, false), "/x/bin");
    assert_eq!(
        location(Path::new("/h/.local/bin"), home, true),
        "/h/.local/bin"
    );
}

/// A fresh folder under the system temp folder, standing in for `HOME`.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("synth-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn fix_suits_each_shell() {
    let (dir, home) = (Path::new("/h/.local/bin"), Some(Path::new("/h")));
    let export = r#"export PATH="/h/.local/bin:$PATH""#;
    let profile = |shell, macos| fix(dir, shell, macos, home, None);
    for (shell, macos, name) in [
        (Shell::Zsh, false, "~/.zshrc"),
        (Shell::Bash, false, "~/.bashrc"),
        (Shell::Bash, true, "~/.bash_profile"),
        (Shell::Other, false, "~/.profile"),
    ] {
        let want = Fix {
            name: name.to_owned(),
            target: Target::Profile(PathBuf::from(name.replace('~', "/h"))),
            line: export.to_owned(),
            command: format!("echo '{export}' >> {name}"),
        };
        assert_eq!(profile(shell, macos), want, "{shell:?} macos={macos}");
    }
    let fish = Fix {
        name: "~/.config/fish/config.fish".to_owned(),
        target: Target::Profile(PathBuf::from("/h/.config/fish/config.fish")),
        line: "fish_add_path /h/.local/bin".to_owned(),
        command: "fish_add_path /h/.local/bin".to_owned(),
    };
    assert_eq!(profile(Shell::Fish, false), fish);
}

#[test]
fn fish_honors_xdg_config_home() {
    let (dir, home) = (abs("/h/.local/bin"), abs("/h"));
    let at = |config| fix(&dir, Shell::Fish, false, Some(&home), config).target;
    let xdg = Target::Profile(abs("/x/fish/config.fish"));
    let config = abs("/x");
    assert_eq!(at(Some(&config)), xdg);
    let home = Target::Profile(abs("/h/.config/fish/config.fish"));
    assert_eq!(at(Some(Path::new("x"))), home, "relative is ignored");
}

#[test]
fn fix_without_home_cannot_add() {
    let fix = fix(Path::new("/x/bin"), Shell::Zsh, false, None, None);
    assert_eq!(fix.target, Target::Unknown);
    assert_eq!(
        fix.command,
        r#"echo 'export PATH="/x/bin:$PATH"' >> ~/.zshrc"#
    );
}

#[test]
fn windows_sets_the_user_path() {
    let fix = fix(Path::new(r"C:\me\bin"), Shell::Windows, false, None, None);
    assert_eq!(fix.name, "your user PATH");
    assert_eq!(fix.target, Target::UserPath);
    assert_eq!(
        fix.command,
        "[Environment]::SetEnvironmentVariable('Path', \
         [Environment]::GetEnvironmentVariable('Path','User') + ';C:\\me\\bin', 'User')"
    );
    assert!(
        fix.line.contains(r"-notcontains 'C:\me\bin'"),
        "{}",
        fix.line
    );
}

#[test]
fn append_adds_a_line_once() {
    let home = scratch("append");
    let profile = home.join(".config/fish/config.fish");
    append(&profile, "fish_add_path /b").unwrap();
    append(&profile, "fish_add_path /b").unwrap();
    assert_eq!(fs::read_to_string(&profile).unwrap(), "fish_add_path /b\n");

    let rc = home.join(".zshrc");
    fs::write(&rc, "alias l=ls").unwrap();
    append(&rc, "export X=1").unwrap();
    assert_eq!(fs::read_to_string(&rc).unwrap(), "alias l=ls\nexport X=1\n");
    let _ = fs::remove_dir_all(&home);
}

/// What `tell` prints for a Zsh user whose fake home is `home`, with
/// `answers` typed, and the profile it leaves.
fn told(home: &Path, on_path: bool, consent: Consent, answers: &str) -> (String, String) {
    let dir = home.join(".local/bin");
    let fix = fix(&dir, Shell::Zsh, false, Some(home), None);
    let mut output = Vec::new();
    let off = (!on_path).then_some(&fix);
    tell(
        "~/.local/bin",
        on_path,
        off,
        consent,
        &mut answers.as_bytes(),
        &mut output,
    )
    .unwrap();
    let profile = fs::read_to_string(home.join(".zshrc")).unwrap_or_default();
    (String::from_utf8(output).unwrap(), profile)
}

#[test]
fn tell_on_path_says_where_and_how_to_play() {
    let home = scratch("tell-on-path");
    let (output, profile) = told(&home, true, Consent::Ask, "");
    assert_eq!(
        output,
        "synth installed to ~/.local/bin\nTo launch into play, run:\n  synth tui\n"
    );
    assert_eq!(profile, "");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn tell_adds_to_the_profile_on_enter() {
    let home = scratch("tell-enter");
    let (output, profile) = told(&home, false, Consent::Ask, "\n");
    assert_eq!(
        output,
        "synth installed to ~/.local/bin\n\
         ~/.local/bin not in $PATH. Add it to ~/.zshrc? [Y/n] \
         added; open a new terminal to use it\n\
         To launch into play, run:\n  ~/.local/bin/synth tui\n"
    );
    let line = format!(
        r#"export PATH="{}:$PATH""#,
        home.join(".local/bin").display()
    );
    assert_eq!(profile, format!("{line}\n"));

    told(&home, false, Consent::Given, "");
    let profile = fs::read_to_string(home.join(".zshrc")).unwrap();
    assert_eq!(profile, format!("{line}\n"), "never added twice");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn yes_answers_with_or_without_a_terminal() {
    assert_eq!(consent(true, true), Consent::Given);
    assert_eq!(consent(true, false), Consent::Given);
    assert_eq!(consent(false, true), Consent::Ask);
    assert_eq!(consent(false, false), Consent::Absent);
}

#[test]
fn tell_with_yes_adds_without_reading_input() {
    let home = scratch("tell-yes");
    let (output, profile) = told(&home, false, Consent::Given, "n\n");
    assert_eq!(
        output,
        "synth installed to ~/.local/bin\n\
         ~/.local/bin not in $PATH. Add it to ~/.zshrc? [Y/n] y\n\
         added; open a new terminal to use it\n\
         To launch into play, run:\n  ~/.local/bin/synth tui\n"
    );
    let line = format!(
        r#"export PATH="{}:$PATH""#,
        home.join(".local/bin").display()
    );
    assert_eq!(profile, format!("{line}\n"), "the typed n is never read");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn tell_on_no_or_no_terminal_says_how() {
    let home = scratch("tell-no");
    for (consent, answers) in [(Consent::Ask, "n\n"), (Consent::Absent, "")] {
        let (output, profile) = told(&home, false, consent, answers);
        let rc = home.join(".local/bin").display().to_string();
        assert!(
            output.ends_with(&format!(
                "~/.local/bin not in $PATH. To fix, run:\n  \
                 echo 'export PATH=\"{rc}:$PATH\"' >> ~/.zshrc\n\
                 To launch into play, run:\n  ~/.local/bin/synth tui\n"
            )),
            "{consent:?}: {output}"
        );
        assert_eq!(profile, "", "{consent:?}");
    }
    let _ = fs::remove_dir_all(&home);
}
