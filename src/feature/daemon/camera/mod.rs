mod netlink;

use crate::common::camera_event::{Event, Facing, SOCKET_PATH};
use anyhow::{Context, Result};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::{
        fs::{FileExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const CAMERA_EVENT_GUID: &str = "ABBC0F5C-8EA1-11D1-A000-C90629100000";
const MAX_SUBSCRIBERS: usize = 32;

#[derive(Clone, Copy)]
struct CameraStatus {
    stored: bool,
    facing: Facing,
}

impl CameraStatus {
    fn read(memory: &File) -> io::Result<Self> {
        let mut bytes = [0u8; 8];
        memory.read_exact_at(&mut bytes, 0xFE0B0308)?;
        let camera_bits = bytes[5];
        Ok(Self {
            stored: camera_bits & 2 != 0,
            facing: if camera_bits & 1 == 0 {
                Facing::User
            } else {
                Facing::Lid
            },
        })
    }

    fn storage_change(self, next: Self) -> Option<Event> {
        match (self.stored, next.stored) {
            (true, false) => Some(Event::Ejected),
            (false, true) => Some(Event::Stored),
            _ => None,
        }
    }
}

fn camera_bus() -> io::Result<String> {
    for entry in fs::read_dir("/sys/bus/wmi/devices")? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(CAMERA_EVENT_GUID)
            || fs::read_to_string(entry.path().join("notify_id"))?.trim() != "A0"
        {
            continue;
        }
        let path = entry.path().canonicalize()?;
        if let Some(name) = path
            .iter()
            .filter_map(|name| name.to_str())
            .find(|name| name.starts_with("PNP0C14:"))
        {
            return Ok(name.to_owned());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "camera WMI device not found",
    ))
}

struct Subscribers {
    listener: UnixListener,
    streams: Vec<UnixStream>,
}

impl Subscribers {
    fn open() -> io::Result<Self> {
        let listener = UnixListener::bind(SOCKET_PATH)?;
        let subscribers = Self {
            listener,
            streams: Vec::new(),
        };
        subscribers.listener.set_nonblocking(true)?;
        fs::set_permissions(SOCKET_PATH, fs::Permissions::from_mode(0o666))?;
        Ok(subscribers)
    }

    fn accept(&mut self) -> io::Result<()> {
        if self.streams.len() == MAX_SUBSCRIBERS {
            self.streams.retain(|stream| {
                let mut descriptor = netlink::descriptor(stream);
                descriptor.events = 0;
                unsafe { libc::poll(&mut descriptor, 1, 0) };
                descriptor.revents & (libc::POLLHUP | libc::POLLERR) == 0
            });
        }
        match self.listener.accept() {
            Ok((stream, _)) if self.streams.len() < MAX_SUBSCRIBERS => {
                stream.set_nonblocking(true)?;
                self.streams.push(stream);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn send(&mut self, event: Event) {
        self.streams
            .retain_mut(|stream| stream.write_all(&[event.encode()]).is_ok());
    }
}

impl Drop for Subscribers {
    fn drop(&mut self) {
        let _ = fs::remove_file(SOCKET_PATH);
    }
}

fn matches_platform() -> io::Result<bool> {
    for (field, expected) in [
        ("sys_vendor", "HONOR"),
        ("product_name", "MRA-XXX"),
        ("bios_version", "3.05"),
    ] {
        if fs::read_to_string(Path::new("/sys/class/dmi/id").join(field))?.trim() != expected {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn run(stop: &AtomicBool) -> Result<()> {
    if !matches_platform().context("cannot read camera platform information")? {
        eprintln!("camera_notifications: unsupported model or BIOS; disabled");
        return Ok(());
    }
    let bus_id = camera_bus().context("cannot discover the camera WMI event source")?;
    let memory = File::open("/dev/mem").context("cannot open /dev/mem for camera status reads")?;
    let (acpi, family) = netlink::acpi_socket().context("cannot subscribe to ACPI events")?;
    let usb = netlink::usb_socket().context("cannot subscribe to USB events")?;
    let mut status = CameraStatus::read(&memory).context("cannot read initial camera status")?;
    let mut subscribers = Subscribers::open()
        .with_context(|| format!("cannot set up the camera notification socket {SOCKET_PATH}"))?;
    let mut poll_fds = [
        netlink::descriptor(&subscribers.listener),
        netlink::descriptor(&acpi),
        netlink::descriptor(&usb),
    ];
    let mut buffer = [0u8; 8192];
    eprintln!("camera_notifications: listening for {bus_id} and USB camera arrivals");
    while !stop.load(Ordering::Relaxed) {
        let ready =
            |descriptor: &libc::pollfd| descriptor.revents & (libc::POLLIN | libc::POLLERR) != 0;
        netlink::poll(&mut poll_fds).context("cannot poll camera event sources")?;
        if ready(&poll_fds[0]) {
            subscribers
                .accept()
                .context("cannot accept a camera notification subscriber")?;
        }
        if ready(&poll_fds[1])
            && let Some(length) =
                read_event(&acpi, &mut buffer).context("cannot receive an ACPI event")?
            && netlink::wmi_notification(&buffer[..length], family, bus_id.as_bytes())
        {
            let next = CameraStatus::read(&memory).context("cannot read camera storage status")?;
            if let Some(event) = status.storage_change(next) {
                subscribers.send(event);
            }
            status = next;
        }
        if ready(&poll_fds[2])
            && let Some(length) =
                read_event(&usb, &mut buffer).context("cannot receive a USB event")?
            && netlink::camera_attached(&buffer[..length])
        {
            let facing = CameraStatus::read(&memory)
                .context("cannot read camera orientation")?
                .facing;
            subscribers.send(Event::Attached(facing));
        }
    }
    Ok(())
}

fn read_event(socket: &std::os::fd::OwnedFd, buffer: &mut [u8]) -> io::Result<Option<usize>> {
    match netlink::receive(socket, buffer) {
        Ok(length) => Ok(Some(length)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) || error.raw_os_error() == Some(libc::ENOBUFS) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_is_not_a_storage_change() {
        let stored = CameraStatus {
            stored: true,
            facing: Facing::User,
        };
        let ejected = CameraStatus {
            stored: false,
            facing: Facing::User,
        };
        let flipped = CameraStatus {
            stored: false,
            facing: Facing::Lid,
        };
        assert_eq!(stored.storage_change(ejected), Some(Event::Ejected));
        assert_eq!(ejected.storage_change(flipped), None);
        assert_eq!(flipped.storage_change(stored), Some(Event::Stored));
    }
}
