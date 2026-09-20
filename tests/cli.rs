use std::process::Command;
fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_magicbookartd"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn no_command_and_help_do_not_start_daemon() {
    for args in [vec![], vec!["--help"], vec!["daemon", "--help"]] {
        let output = run(&args);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("daemon"));
        assert!(output.stderr.is_empty());
    }
}
#[test]
fn daemon_config_is_scoped_to_subcommand() {
    let config = concat!(env!("CARGO_MANIFEST_DIR"), "/config/magicbookartd.toml");
    assert!(
        run(&["daemon", "-c", config, "--check-config"])
            .status
            .success()
    );
    assert!(!run(&["-c", config, "--check-config"]).status.success());
    assert!(!run(&["daemon", "-c"]).status.success());
    assert!(!run(&["daemon", "--unknown"]).status.success());
}
#[test]
fn independent_cli_commands_still_work() {
    assert!(run(&["nfc", "--help"]).status.success());
    let output = run(&["touchpad", "vibration", "2", "--dry-run"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "0e 02 02 00 00 00 00 00 00"
    );
}
