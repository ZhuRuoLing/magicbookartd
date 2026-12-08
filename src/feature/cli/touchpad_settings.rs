//! Vendor output report described by ZAMBAR:
//! https://zambar.dev/posts/hook-touchpad-of-honor/
use anyhow::{Context, Result, bail};
use std::{
    fs::OpenOptions,
    io::{self, Write},
};

const HELP: &str = "Usage: magicbookartd touchpad <sensitivity|vibration> <0|1|2> [--dry-run]\n\
  sensitivity: hardware press sensitivity (not pointer speed); level meanings unverified\n\
  vibration: haptic feedback strength, 0=low, 1=medium, 2=high\n\
  --dry-run: print the report without opening or changing the device\n\
Settings are sent once, without reading daemon configuration. Persistence is firmware-dependent.";

#[derive(Debug, PartialEq, Eq)]
struct Command {
    setting: Setting,
    level: u8,
    dry_run: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Setting {
    Sensitivity,
    Vibration,
}

fn parse(args: &[String]) -> Result<Command> {
    let mut positional = Vec::new();
    let mut dry_run = false;
    for arg in args {
        if arg == "--dry-run" && !dry_run {
            dry_run = true;
        } else {
            positional.push(arg.as_str());
        }
    }
    if positional.len() != 2 {
        bail!(HELP);
    }
    let setting = match positional[0] {
        "sensitivity" => Setting::Sensitivity,
        "vibration" => Setting::Vibration,
        other => bail!("unknown touchpad setting: {other}\n{HELP}"),
    };
    let level = match positional[1] {
        "0" => 0,
        "1" => 1,
        "2" => 2,
        other => bail!("invalid level {other:?}: expected 0, 1 or 2"),
    };
    Ok(Command {
        setting,
        level,
        dry_run,
    })
}

fn report(command: &Command) -> [u8; 9] {
    let mut bytes = [0; 9];
    bytes[0] = 0x0e;
    bytes[1] = match command.setting {
        Setting::Sensitivity => 1,
        Setting::Vibration => 2,
    };
    bytes[2] = command.level;
    bytes
}

// A HID write is a whole report. Do not retry a short write with a suffix,
// since the suffix would be interpreted as a new report with a different ID.
fn send(writer: &mut impl Write, bytes: &[u8; 9]) -> io::Result<()> {
    loop {
        match writer.write(bytes) {
            Ok(9) => return Ok(()),
            Ok(n) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    format!("short HID report write: {n}/9 bytes; device state is unconfirmed"),
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

pub fn run(args: &[String]) -> Result<()> {
    if args.len() == 1 && matches!(args[0].as_str(), "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    let command = parse(args)?;
    let bytes = report(&command);
    if command.dry_run {
        println!(
            "{}",
            bytes
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        return Ok(());
    }
    let path = crate::common::touchpad_device::discover()
        .context("discover touchpad HID device in /sys/class/hidraw")?
        .context("TOPS0102 35CC:0104 not found")?;
    let mut file = OpenOptions::new()
        .write(true)
        .open(&path)
        .with_context(|| {
            format!(
                "open {} for writing (write access to this HID device is required)",
                path.display()
            )
        })?;
    send(&mut file, &bytes).with_context(|| format!("write HID report to {}", path.display()))?;
    println!(
        "Sent {:?} level {} to {} (9 bytes; no hardware readback available)",
        command.setting,
        command.level,
        path.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| (*v).into()).collect()
    }
    #[test]
    fn reference_output_reports() {
        for level in 0..=2 {
            for (setting, id) in [("sensitivity", 1), ("vibration", 2)] {
                let command = parse(&args(&[setting, &level.to_string(), "--dry-run"])).unwrap();
                assert!(command.dry_run);
                assert_eq!(report(&command), [14, id, level, 0, 0, 0, 0, 0, 0]);
            }
        }
    }
    #[test]
    fn rejects_invalid_commands_before_device_access() {
        for input in [
            vec![],
            vec!["sensitivity"],
            vec!["vibration", "3"],
            vec!["vibration", "-1"],
            vec!["vibration", "256"],
            vec!["vibration", "low"],
            vec!["unknown", "1"],
            vec!["sensitivity", "1", "extra"],
            vec!["vibration", "1", "--dry-run", "--dry-run"],
        ] {
            assert!(parse(&args(&input)).is_err(), "{input:?}");
        }
    }
    #[test]
    fn short_writes_are_not_retried_as_reports() {
        struct ShortWriter {
            calls: usize,
        }
        impl Write for ShortWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                self.calls += 1;
                Ok(3)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut writer = ShortWriter { calls: 0 };
        assert!(send(&mut writer, &[0; 9]).is_err());
        assert_eq!(writer.calls, 1);
        let mut output = Vec::new();
        send(&mut output, &[14, 2, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(output, [14, 2, 1, 0, 0, 0, 0, 0, 0]);
    }
}
