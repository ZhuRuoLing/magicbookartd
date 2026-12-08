mod boot_logo;
mod camera_notify;
mod capture;
mod nfc;
mod touchpad_settings;

use anyhow::{Result, bail};

const HELP: &str = "Usage: magicbookartd <COMMAND>\n\nCommands:\n  daemon     Run background-service features (-c FILE, --check-config)\n  touchpad   Set press sensitivity or vibration strength\n  nfc        Read, back up, write or restore NDEF content\n  boot-logo  Query, validate or reset the boot logo\n  list       List touchpad input devices\n  capture    Capture input events: SECONDS LABEL OUTPUT.md\n  camera-notify  Display camera notifications in the desktop session\n\nUse daemon, touchpad, nfc or boot-logo --help for details.";

pub(crate) fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("touchpad") => touchpad_settings::run(&args[1..]),
        Some("nfc") => nfc::run(&args[1..]),
        Some("boot-logo") => boot_logo::run(&args[1..]),
        Some("list" | "capture") => capture::run(args),
        Some("camera-notify") => camera_notify::run(&args[1..]),
        Some(other) => bail!("unknown command: {other}\n{HELP}"),
    }
}
