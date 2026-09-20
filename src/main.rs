mod capture;
mod config;
mod daemon;
mod nfc;
mod touchpad_device;
mod touchpad_settings;
mod touchpad_slider;

use std::error::Error;

const HELP: &str = "Usage: magicbookartd <COMMAND>\n\nCommands:\n  daemon     Run background-service features (-c FILE, --check-config)\n  touchpad   Set press sensitivity or vibration strength\n  nfc        Read, back up, write or restore NDEF content\n  list       List touchpad input devices\n  capture    Capture input events: SECONDS LABEL OUTPUT.md\n\nUse daemon, touchpad or nfc --help for details.";

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        None | Some("-h" | "--help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("daemon") => daemon::run(&args[2..]),
        Some("touchpad") => touchpad_settings::run(&args[2..]),
        Some("nfc") => nfc::run(&args[2..]),
        Some("list" | "capture") => capture::run(args),
        Some(other) => Err(format!("unknown command: {other}\n{HELP}").into()),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("magicbookartd: {error}");
        std::process::exit(1);
    }
}
