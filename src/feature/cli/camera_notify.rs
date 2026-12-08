use crate::common::{
    camera_event::{Event, Facing, SOCKET_PATH},
    i18n::{self, gettext},
};
use anyhow::{Context, Result, bail};
use std::{
    io::Read,
    os::unix::net::UnixStream,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn message(event: Event) -> String {
    match event {
        Event::Ejected => gettext("Camera ejected"),
        Event::Stored => gettext("Camera stowed"),
        Event::Attached(Facing::User) => gettext("Camera connected, facing the user"),
        Event::Attached(Facing::Lid) => gettext("Camera connected, facing away from the user"),
    }
}

pub(super) fn run(args: &[String]) -> Result<()> {
    if args.len() == 1 && matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "Usage: magicbookartd camera-notify\nRun in the desktop user session to display camera notifications."
        );
        return Ok(());
    }
    if !args.is_empty() {
        bail!("Usage: magicbookartd camera-notify");
    }
    i18n::initialize().context("initialize camera notification translations")?;
    loop {
        if let Ok(mut stream) = UnixStream::connect(SOCKET_PATH) {
            let mut byte = [0u8];
            while stream.read_exact(&mut byte).is_ok() {
                if let Some(event) = Event::decode(byte[0]) {
                    let status = Command::new("notify-send")
                        .args(["--app-name=magicbookartd", "--icon=camera-web", "--"])
                        .arg(message(event))
                        .stdin(Stdio::null())
                        .status()
                        .context("run notify-send for camera notification")?;
                    if !status.success() {
                        eprintln!("camera-notify: notify-send exited with {status}");
                    }
                }
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_messages_fall_back_to_english_without_catalogs() {
        for (event, expected) in [
            (Event::Ejected, "Camera ejected"),
            (Event::Stored, "Camera stowed"),
            (
                Event::Attached(Facing::User),
                "Camera connected, facing the user",
            ),
            (
                Event::Attached(Facing::Lid),
                "Camera connected, facing away from the user",
            ),
        ] {
            assert_eq!(message(event), expected);
        }
    }
}
