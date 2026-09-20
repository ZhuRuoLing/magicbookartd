use crate::touchpad_slider::protocol as sliders;

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Source {
    path: PathBuf,
    file: File,
    raw: bool,
}
fn discover() -> io::Result<Vec<(PathBuf, bool)>> {
    let mut devices = Vec::new();
    for entry in fs::read_dir("/sys/class/hidraw")? {
        let entry = entry?;
        let info = fs::read_to_string(entry.path().join("device/uevent"))?;
        if info.lines().any(|l| l == "HID_ID=0018:000035CC:00000104") {
            devices.push((PathBuf::from("/dev").join(entry.file_name()), true));
        }
    }
    for entry in fs::read_dir("/sys/class/input")? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let name = fs::read_to_string(entry.path().join("device/name"))?;
        if name.contains("TOPS0102:00 35CC:0104") {
            devices.push((PathBuf::from("/dev/input").join(entry.file_name()), false));
        }
    }
    devices.sort();
    if devices.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "TOPS0102 35CC:0104 not found",
        ));
    }
    Ok(devices)
}
fn key_name(code: u16) -> &'static str {
    match code {
        113 => "KEY_MUTE",
        114 => "KEY_VOLUMEDOWN",
        115 => "KEY_VOLUMEUP",
        224 => "KEY_BRIGHTNESSDOWN",
        225 => "KEY_BRIGHTNESSUP",
        _ => "",
    }
}
fn raw_description(bytes: &[u8]) -> String {
    if let Some(event) = sliders::decode(bytes) {
        return format!("slider={:?} direction={:?}", event.slider, event.direction);
    }
    if bytes.len() == 3 && bytes[0] == 8 {
        let usage = u16::from_le_bytes([bytes[1], bytes[2]]);
        let name = match usage {
            0 => "release",
            0xe2 => "mute",
            0xe9 => "volume increment",
            0xea => "volume decrement",
            0x6f => "brightness increment",
            0x70 => "brightness decrement",
            _ => "unknown consumer usage",
        };
        format!("consumer usage=0x{usage:04x} {name}")
    } else {
        match bytes.first() {
            Some(4) => "touchpad report".into(),
            Some(14) => "vendor report (meaning unconfirmed)".into(),
            _ => "unclassified report".into(),
        }
    }
}
pub fn run(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    if args.get(1).map(String::as_str) == Some("list") {
        for (path, raw) in discover()? {
            println!(
                "{} {}",
                path.display(),
                if raw { "hidraw" } else { "evdev" }
            );
        }
        return Ok(());
    }
    if args.len() != 5 || args[1] != "capture" {
        return Err("Usage: magicbookartd list | capture SECONDS LABEL OUTPUT.md".into());
    }
    let seconds: u64 = args[2].parse()?;
    if seconds == 0 {
        return Err("SECONDS must be positive".into());
    }
    let mut sources = Vec::new();
    for (path, raw) in discover()? {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(0x800)
            .open(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        sources.push(Source { path, file, raw });
    }
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[4])?;
    writeln!(
        out,
        "# Input capture\n\nLabel: {}\n\nStart Unix ms: {}\n\nDuration requested: {seconds}s\n\nSources: {}\n\n```text",
        args[3].replace(['\n', '\r', '`'], " "),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
        sources
            .iter()
            .map(|s| s.path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    out.flush()?;
    eprintln!(
        "READY: {} seconds, label={}, output={}",
        seconds, args[3], args[4]
    );
    let start = Instant::now();
    let mut count = 0u64;
    let mut buf = [0u8; 4096];
    // Linux input_event: two native longs, u16 type/code, i32 value.
    let offset = 2 * size_of::<std::os::raw::c_long>();
    let event_size = offset + 8;
    while start.elapsed() < Duration::from_secs(seconds) {
        for source in &mut sources {
            let read_len = if source.raw {
                buf.len()
            } else {
                event_size * (buf.len() / event_size)
            };
            match source.file.read(&mut buf[..read_len]) {
                Ok(0) => return Err(format!("{} disconnected", source.path.display()).into()),
                Ok(n) => {
                    let elapsed = start.elapsed().as_micros();
                    if source.raw {
                        let hex = buf[..n]
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<Vec<_>>()
                            .join(" ");
                        writeln!(
                            out,
                            "{elapsed:012}us {} {hex} | {}",
                            source.path.display(),
                            raw_description(&buf[..n])
                        )?;
                        count += 1;
                    } else {
                        if n % event_size != 0 {
                            return Err("partial input_event".into());
                        }
                        for event in buf[..n].chunks_exact(event_size) {
                            let kind = u16::from_ne_bytes(event[offset..offset + 2].try_into()?);
                            let code =
                                u16::from_ne_bytes(event[offset + 2..offset + 4].try_into()?);
                            let value =
                                i32::from_ne_bytes(event[offset + 4..offset + 8].try_into()?);
                            let name = if kind == 1 {
                                key_name(code)
                            } else if kind == 0 && code == 3 {
                                "SYN_DROPPED: events lost"
                            } else {
                                ""
                            };
                            writeln!(
                                out,
                                "{elapsed:012}us {} type={kind} code={code} value={value} {name}",
                                source.path.display()
                            )?;
                            count += 1;
                        }
                    }
                    out.flush()?;
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    writeln!(
        out,
        "```\n\nRecords: {count}\n\nCapture completed normally."
    )?;
    eprintln!("DONE: {count} records");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consumer_reports() {
        assert_eq!(
            raw_description(&[8, 0xe9, 0]),
            "consumer usage=0x00e9 volume increment"
        );
        assert_eq!(
            raw_description(&[8, 0x70, 0]),
            "consumer usage=0x0070 brightness decrement"
        );
        assert_eq!(raw_description(&[8, 0, 0]), "consumer usage=0x0000 release");
        assert_eq!(raw_description(&[8]), "unclassified report");
        assert_eq!(
            raw_description(&[14, 1]),
            "vendor report (meaning unconfirmed)"
        );
    }
}
