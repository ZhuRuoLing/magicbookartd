use std::{fs, io, path::PathBuf};

pub fn discover() -> io::Result<Option<PathBuf>> {
    let entries = match fs::read_dir("/sys/class/hidraw") {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let info = match fs::read_to_string(entry.path().join("device/uevent")) {
            Ok(info) => info,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if info
            .lines()
            .any(|line| line == "HID_ID=0018:000035CC:00000104")
        {
            return Ok(Some(PathBuf::from("/dev").join(entry.file_name())));
        }
    }
    Ok(None)
}
