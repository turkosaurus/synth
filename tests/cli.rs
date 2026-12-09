use std::process::Command;

/// `--version` and `version` print one line a script can split on the space.
#[test]
fn version() {
    let expected = format!("synth {}\n", synth::release::VERSION);
    for arg in ["--version", "version"] {
        let out = Command::new(env!("CARGO_BIN_EXE_synth"))
            .arg(arg)
            .output()
            .expect("run synth");
        assert!(out.status.success(), "{arg}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{arg}");
    }
}

/// `install` copies the running binary to `XDG_BIN_HOME`,
/// and the installed copy's `uninstall` removes it. A fake home and no
/// terminal keep it from offering to edit a real profile.
#[test]
fn install_then_uninstall() {
    let root = std::env::temp_dir().join(format!("synth-cli-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, bin, home) = (root.join("src"), root.join("bin"), root.join("home"));
    std::fs::create_dir_all(&src).unwrap();
    // synth.exe on Windows, which runs nothing without it
    let file = format!("synth{}", std::env::consts::EXE_SUFFIX);
    let exe = src.join(&file);
    std::fs::copy(env!("CARGO_BIN_EXE_synth"), &exe).unwrap();

    let run = |exe: &std::path::Path, arg: &str| {
        let out = Command::new(exe)
            .arg(arg)
            .env("XDG_BIN_HOME", &bin)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("SHELL", "/bin/zsh")
            .stdin(std::process::Stdio::null())
            .output()
            .expect("run synth");
        assert!(
            out.status.success(),
            "{arg}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    let installed = bin.join(&file);
    let first = run(&exe, "install");
    assert!(first.starts_with("synth installed to"), "{first}");
    assert!(first.contains("To fix, run:"), "no terminal: {first}");
    assert!(installed.exists());
    assert!(!home.exists(), "no profile written");
    let again = run(&installed, "install");
    assert!(again.starts_with("synth installed to"));
    assert!(!again.contains("not in $PATH"), "{again}");
    assert!(again.contains("/synth tui"), "full path off PATH: {again}");
    assert!(run(&installed, "uninstall").starts_with("removed"));
    assert!(!installed.exists());
    assert!(exe.exists(), "uninstall removes only the binary it runs as");

    std::fs::remove_dir_all(&root).unwrap();
}
