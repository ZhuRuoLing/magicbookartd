use crate::common::{touchpad_device, touchpad_protocol};

use anyhow::{Context, Result, bail};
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
fn discover() -> Result<Vec<(PathBuf, bool)>> {
    let mut devices = Vec::new();
    for entry in fs::read_dir("/sys/class/hidraw").context("read directory /sys/class/hidraw")? {
        let entry = entry.context("read entry in /sys/class/hidraw")?;
        let path = entry.path().join("device/uevent");
        let info = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        if touchpad_device::matches_hid(&info) {
            devices.push((PathBuf::from("/dev").join(entry.file_name()), true));
        }
    }
    for entry in fs::read_dir("/sys/class/input").context("read directory /sys/class/input")? {
        let entry = entry.context("read entry in /sys/class/input")?;
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let path = entry.path().join("device/name");
        let name = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        if name.contains("TOPS0102:00 35CC:0104") {
            devices.push((PathBuf::from("/dev/input").join(entry.file_name()), false));
        }
    }
    devices.sort();
    if devices.is_empty() {
        bail!("TOPS0102 35CC:0104 not found");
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
    if let Some(event) = touchpad_protocol::decode(bytes) {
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
pub fn run(args: &[String]) -> Result<()> {
    if args.first().map(String::as_str) == Some("list") {
        for (path, raw) in discover()? {
            println!(
                "{} {}",
                path.display(),
                if raw { "hidraw" } else { "evdev" }
            );
        }
        return Ok(());
    }
    let (seconds, label, output) = match args {
        [command, seconds, label, output] if command == "capture" => (seconds, label, output),
        _ => bail!("Usage: magicbookartd list | capture SECONDS LABEL OUTPUT.md"),
    };
    let seconds: u64 = seconds
        .parse()
        .with_context(|| format!("parse capture duration SECONDS {seconds:?}"))?;
    if seconds == 0 {
        bail!("SECONDS must be positive");
    }
    let mut sources = Vec::new();
    for (path, raw) in discover()? {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(0x800)
            .open(&path)
            .with_context(|| format!("open capture source {} for reading", path.display()))?;
        sources.push(Source { path, file, raw });
    }
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .with_context(|| format!("create capture output {output:?}"))?;
    writeln!(
        out,
        "# Input capture\n\nLabel: {}\n\nStart Unix ms: {}\n\nDuration requested: {seconds}s\n\nSources: {}\n\n```text",
        label.replace(['\n', '\r', '`'], " "),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("compute capture start time since the Unix epoch")?
            .as_millis(),
        sources
            .iter()
            .map(|s| s.path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )
    .with_context(|| format!("write capture header to {output:?}"))?;
    out.flush()
        .with_context(|| format!("flush capture output {output:?}"))?;
    eprintln!("READY: {seconds} seconds, label={label}, output={output}");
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
                Ok(0) => bail!("{} disconnected", source.path.display()),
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
                        )
                        .with_context(|| format!("write capture record to {output:?}"))?;
                        count += 1;
                    } else {
                        if n % event_size != 0 {
                            bail!("partial input_event from {}", source.path.display());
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
                            )
                            .with_context(|| format!("write capture record to {output:?}"))?;
                            count += 1;
                        }
                    }
                    out.flush()
                        .with_context(|| format!("flush capture output {output:?}"))?;
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("read capture source {}", source.path.display()));
                }
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    writeln!(
        out,
        "```\n\nRecords: {count}\n\nCapture completed normally."
    )
    .with_context(|| format!("write capture footer to {output:?}"))?;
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
