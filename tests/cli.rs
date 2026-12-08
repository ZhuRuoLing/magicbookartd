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
fn configuration_failure_reports_path_and_underlying_error() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/config/magicbookartd.toml/missing"
    );
    let output = run(&["daemon", "-c", path, "--check-config"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains(&format!("cannot read configuration {path}:")));
    assert!(error.contains("os error"));
}
#[test]
fn independent_cli_commands_still_work() {
    assert!(run(&["nfc", "--help"]).status.success());
    assert!(run(&["camera-notify", "--help"]).status.success());
    let output = run(&["touchpad", "vibration", "2", "--dry-run"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "0e 02 02 00 00 00 00 00 00"
    );
}

#[test]
fn capture_arguments_are_validated_before_opening_devices() {
    for (args, message) in [
        (vec!["capture"], "Usage: magicbookartd list | capture"),
        (
            vec!["capture", "0", "test", "unused.md"],
            "SECONDS must be positive",
        ),
    ] {
        let output = run(&args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
}
