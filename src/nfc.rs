//! NFC CLI for the verified NTAG0001 user-area layout. No CC, UID, lock or config writes.
use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    path::PathBuf,
    thread,
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SIZE: usize = 872;
fn load(path: &str) -> Result<Vec<u8>> {
    let b = fs::read(path)?;
    if b.len() != SIZE || b[0] != 3 {
        return Err("expected an 872-byte user-area image starting with NDEF TLV".into());
    }
    Ok(b)
}
fn read(file: &mut File, addr: u16, n: usize) -> Result<Vec<u8>> {
    if file.write(&addr.to_be_bytes())? != 2 {
        return Err("short pointer write".into());
    }
    let mut b = vec![0; n];
    if file.read(&mut b)? != n {
        return Err("short I2C read".into());
    }
    Ok(b)
}
fn read_area(file: &mut File) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    for offset in (0..SIZE).step_by(16) {
        b.extend(read(file, 0x10 + offset as u16, (SIZE - offset).min(16))?);
    }
    Ok(b)
}
fn block(file: &mut File, offset: usize, bytes: &[u8]) -> Result<()> {
    if !offset.is_multiple_of(16) || bytes.len() > 16 || offset + bytes.len() > SIZE {
        return Err("write outside aligned user area".into());
    }
    let address = 0x10 + offset as u16;
    let mut packet = address.to_be_bytes().to_vec();
    packet.extend(bytes);
    // Do not continue a short write: each syscall is a complete I2C transaction.
    if file.write(&packet)? != packet.len() {
        return Err("short storage write; stop and inspect state".into());
    }
    // Write timing is experimental; never repeat a storage write on readback failure.
    thread::sleep(Duration::from_millis(20));
    let actual = read(file, address, bytes.len())?;
    if actual != bytes {
        return Err(format!("readback mismatch at {address:04x}; stopped").into());
    }
    Ok(())
}
fn uri_image(url: &str) -> Result<Vec<u8>> {
    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.chars().any(char::is_control)
    {
        return Err("expected an http(s) URL without control characters".into());
    }
    if url.len() > SIZE {
        return Err("URL exceeds tag capacity".into());
    }
    let payload_len = url.len() + 1;
    let mut ndef = if payload_len <= 255 {
        vec![0xd1, 1, payload_len as u8, b'U', 0]
    } else {
        let mut v = vec![0xc1, 1];
        v.extend((payload_len as u32).to_be_bytes());
        v.extend([b'U', 0]);
        v
    };
    ndef.extend(url.as_bytes());
    let mut area = vec![3];
    if ndef.len() < 255 {
        area.push(ndef.len() as u8);
    } else {
        area.push(255);
        area.extend((ndef.len() as u16).to_be_bytes());
    }
    area.extend(ndef);
    area.push(0xfe);
    if area.len() > SIZE {
        return Err("URL exceeds tag capacity".into());
    }
    area.resize(SIZE, 0);
    Ok(area)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uri_encoding() {
        let b = uri_image("https://example.com/").unwrap();
        assert_eq!(&b[..7], &[3, 25, 0xd1, 1, 21, b'U', 0]);
        assert_eq!(b[27], 0xfe);
        assert_eq!(b.len(), 872);
    }
    #[test]
    fn bounds() {
        assert!(uri_image("javascript:test").is_err());
        assert!(uri_image(&format!("https://{}", "x".repeat(900))).is_err());
        let b = uri_image(&format!("https://{}", "x".repeat(250))).unwrap();
        assert_eq!(b[1], 255);
        assert_eq!(b[4], 0xc1);
    }
}

const HELP: &str = "Usage: magicbookartd nfc\n\
  read\n\
  backup OUTPUT.bin\n\
  write-url URL --backup BEFORE.bin\n\
  write-text TEXT --backup BEFORE.bin\n\
  restore IMAGE.bin --backup BEFORE.bin\n\
  prepare-url URL OUTPUT.bin\n\
  prepare-text TEXT OUTPUT.bin\n\
Files contain the 872-byte user area. Existing backup/output files are never overwritten.\n\
Hardware commands require i2c-dev access. Keep the phone away during access.\n\
Commands run once, independently of daemon configuration.";

fn save(path: &str, bytes: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

fn text_image(text: &str) -> Result<Vec<u8>> {
    let mut payload = vec![2, b'e', b'n'];
    payload.extend(text.as_bytes());
    if payload.len() > SIZE {
        return Err("text exceeds tag capacity".into());
    }
    let mut ndef = if payload.len() <= 255 {
        vec![0xd1, 1, payload.len() as u8]
    } else {
        let mut b = vec![0xc1, 1];
        b.extend((payload.len() as u32).to_be_bytes());
        b
    };
    ndef.push(b'T');
    ndef.extend(payload);
    let mut area = vec![3];
    if ndef.len() < 255 {
        area.push(ndef.len() as u8);
    } else {
        area.push(255);
        area.extend((ndef.len() as u16).to_be_bytes());
    }
    area.extend(ndef);
    area.push(254);
    if area.len() > SIZE {
        return Err("text exceeds tag capacity".into());
    }
    area.resize(SIZE, 0);
    Ok(area)
}

// Supports the observed first-TLV NDEF layout. Reject unfamiliar images before writing.
fn message(area: &[u8]) -> Result<&[u8]> {
    if area.len() != SIZE || area[0] != 3 {
        return Err("expected 872-byte NDEF user-area image".into());
    }
    let (start, len) = if area[1] == 255 {
        (4, usize::from(u16::from_be_bytes([area[2], area[3]])))
    } else {
        (2, usize::from(area[1]))
    };
    if len == 0 || start + len >= SIZE || area[start + len] != 254 {
        return Err("invalid NDEF TLV length or missing terminator".into());
    }
    let msg = &area[start..start + len];
    records(msg)?;
    Ok(msg)
}

#[derive(Debug)]
struct Record<'a> {
    tnf: u8,
    kind: &'a [u8],
    payload: &'a [u8],
}
fn records(msg: &[u8]) -> Result<Vec<Record<'_>>> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
        if n > b.len() {
            return Err("truncated NDEF record".into());
        }
        let (head, tail) = b.split_at(n);
        *b = tail;
        Ok(head)
    }
    let mut rest = msg;
    let mut result = Vec::new();
    let mut ended = false;
    while !rest.is_empty() {
        let h = take(&mut rest, 1)?[0];
        if ended || (h & 128 != 0) != result.is_empty() || h & 32 != 0 || h & 7 >= 6 {
            return Err("unsupported NDEF flags or chunking".into());
        }
        let tl = take(&mut rest, 1)?[0] as usize;
        let pl = if h & 16 != 0 {
            take(&mut rest, 1)?[0] as usize
        } else {
            u32::from_be_bytes(take(&mut rest, 4)?.try_into()?) as usize
        };
        let il = if h & 8 != 0 {
            take(&mut rest, 1)?[0] as usize
        } else {
            0
        };
        let kind = take(&mut rest, tl)?;
        take(&mut rest, il)?;
        let payload = take(&mut rest, pl)?;
        if h & 7 == 0 && (tl != 0 || pl != 0 || il != 0) {
            return Err("invalid empty NDEF record".into());
        }
        if h & 7 == 5 && tl != 0 {
            return Err("unknown TNF requires empty type".into());
        }
        result.push(Record {
            tnf: h & 7,
            kind,
            payload,
        });
        ended = h & 64 != 0;
    }
    if !ended {
        return Err("NDEF message missing final record".into());
    }
    Ok(result)
}

fn open_device() -> Result<File> {
    let node = fs::canonicalize("/sys/bus/i2c/devices/i2c-NTAG0001:00")?;
    let adapter = node
        .parent()
        .and_then(|p| p.file_name())
        .ok_or("missing adapter")?;
    let path = PathBuf::from("/dev").join(adapter);
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| {
            format!(
                "{}: {e}; load i2c-dev and provide device access",
                path.display()
            )
        })?;
    // SAFETY: live fd, flock scalar operation. Serializes cooperating CLI processes.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } < 0 {
        return Err("another cooperating process is using this I2C adapter".into());
    }
    // SAFETY: live i2c-dev fd and scalar 7-bit address. No FORCE override.
    if unsafe { libc::ioctl(f.as_raw_fd(), 0x0703, 0x57 as libc::c_ulong) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    if read(&mut f, 12, 4)? != [0xe1, 0x10, 0x6d, 0] {
        return Err("unsupported CC; expected E1 10 6D 00".into());
    }
    Ok(f)
}
fn snapshot(f: &mut File) -> Result<Vec<u8>> {
    let b = read_area(f)?;
    if read_area(f)? != b {
        return Err("data changed during read; keep phone away".into());
    }
    Ok(b)
}
fn apply(f: &mut File, expected: &[u8], desired: &[u8]) -> Result<()> {
    if snapshot(f)? != expected {
        return Err("data changed after backup; no writes".into());
    }
    if expected == desired {
        println!("Already identical; no writes");
        return Ok(());
    }
    // Publish length last. For partial/invalid existing content, create empty TLV first.
    let mut head = desired[..16].to_vec();
    head[1] = 0;
    block(f, 0, &head)?;
    for offset in (16..SIZE).step_by(16) {
        let end = (offset + 16).min(SIZE);
        if expected[offset..end] != desired[offset..end] {
            block(f, offset, &desired[offset..end])?;
        }
    }
    block(f, 0, &desired[..16])?;
    if snapshot(f)? != desired {
        return Err("full-area verification failed".into());
    }
    println!("Written and verified 872 user bytes; confirm with phone.");
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let desired = match a.as_slice() {
        [] | ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["prepare-url", url, path] => {
            let b = uri_image(url)?;
            message(&b)?;
            save(path, &b)?;
            println!("Prepared {path}; no device access");
            return Ok(());
        }
        ["prepare-text", text, path] => {
            let b = text_image(text)?;
            message(&b)?;
            save(path, &b)?;
            println!("Prepared {path}; no device access");
            return Ok(());
        }
        ["write-url", url, "--backup", _] => Some(uri_image(url)?),
        ["write-text", text, "--backup", _] => Some(text_image(text)?),
        ["restore", path, "--backup", _] => Some(load(path)?),
        ["read"] | ["backup", _] => None,
        _ => return Err(HELP.into()),
    };
    if let Some(b) = &desired {
        message(b)?;
    }
    let mut f = open_device()?;
    let current = snapshot(&mut f)?;
    match a.as_slice() {
        ["read"] => {
            let msg = message(&current)?;
            println!("NDEF message: {} bytes; user area: 872 bytes", msg.len());
            for (i, r) in records(msg)?.iter().enumerate() {
                println!(
                    "Record {}: TNF={}, type={:?}, payload={} bytes",
                    i + 1,
                    r.tnf,
                    String::from_utf8_lossy(r.kind),
                    r.payload.len()
                );
                if r.tnf == 1 && r.kind == b"U" && !r.payload.is_empty() {
                    let prefix = match r.payload[0] {
                        0 => Some(""),
                        1 => Some("http://www."),
                        2 => Some("https://www."),
                        3 => Some("http://"),
                        4 => Some("https://"),
                        _ => None,
                    };
                    if let Some(prefix) = prefix {
                        println!(
                            "  URI: {:?}",
                            format!("{prefix}{}", String::from_utf8_lossy(&r.payload[1..]))
                        );
                    }
                }
                if r.tnf == 1 && r.kind == b"T" && !r.payload.is_empty() && r.payload[0] & 128 == 0
                {
                    let start = 1 + (r.payload[0] & 63) as usize;
                    if start <= r.payload.len() {
                        println!("  Text: {:?}", String::from_utf8_lossy(&r.payload[start..]));
                    }
                }
            }
        }
        ["backup", path] => {
            save(path, &current)?;
            println!("Saved 872 bytes to {path}");
        }
        [_, _, "--backup", path] => {
            save(path, &current)?;
            println!("Saved pre-write backup to {path}");
            apply(&mut f, &current, desired.as_ref().unwrap()).map_err(|e| {
                format!(
                    "{e}; stopped; keep backup {path}. Restore may be needed after a partial write."
                )
            })?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod ndef_tests {
    use super::*;
    #[test]
    fn text_and_long_record_roundtrip() {
        for text in ["你好，世界".to_string(), "字".repeat(100)] {
            let image = text_image(&text).unwrap();
            let rs = records(message(&image).unwrap()).unwrap();
            assert_eq!(rs.len(), 1);
            assert_eq!(rs[0].kind, b"T");
            assert_eq!(&rs[0].payload[..3], &[2, b'e', b'n']);
            assert_eq!(&rs[0].payload[3..], text.as_bytes());
        }
        assert!(text_image(&"字".repeat(300)).is_err());
    }
    #[test]
    fn rejects_corrupt_images() {
        let image = uri_image("https://example.com/").unwrap();
        assert!(message(&image).is_ok());
        for (offset, value) in [(0, 0), (1, 254), (2, 0x51), (3, 255), (4, 255), (27, 0)] {
            let mut broken = image.clone();
            broken[offset] = value;
            assert!(message(&broken).is_err(), "offset {offset}");
        }
        assert!(message(&image[..100]).is_err());
        assert!(records(&[0xd1, 1, 255, b'U']).is_err());
    }
    #[test]
    fn multi_record_message() {
        let mut a = uri_image("https://example.com/").unwrap();
        let b = text_image("hello").unwrap();
        let mut msg = message(&a).unwrap().to_vec();
        msg[0] &= !64;
        let mut second = message(&b).unwrap().to_vec();
        second[0] &= !128;
        msg.extend(second);
        a.fill(0);
        a[0] = 3;
        a[1] = msg.len() as u8;
        a[2..2 + msg.len()].copy_from_slice(&msg);
        a[2 + msg.len()] = 254;
        assert_eq!(records(message(&a).unwrap()).unwrap().len(), 2);
    }
}
