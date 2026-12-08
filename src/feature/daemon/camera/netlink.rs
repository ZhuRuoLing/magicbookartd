use std::{
    io,
    mem::size_of,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

const HEADER: usize = 16;
const GENL_HEADER: usize = 4;
const CONTROL: u16 = 0x10;

fn word(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn dword(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn records(
    mut bytes: &[u8],
    header: usize,
    length: impl Fn(&[u8]) -> Option<usize>,
    kind: impl Fn(&[u8]) -> Option<u16>,
) -> impl Iterator<Item = (u16, &[u8])> {
    std::iter::from_fn(move || {
        let len = length(bytes)?;
        let payload = bytes.get(header..len)?;
        let kind = kind(bytes)?;
        bytes = bytes.get(len.next_multiple_of(4)..).unwrap_or_default();
        Some((kind, payload))
    })
}

fn messages(bytes: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    records(
        bytes,
        HEADER,
        |bytes| dword(bytes, 0).map(|len| len as usize),
        |bytes| word(bytes, 4),
    )
}

fn attributes(bytes: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    records(
        bytes,
        4,
        |bytes| word(bytes, 0).map(usize::from),
        |bytes| word(bytes, 2).map(|kind| kind & 0x3fff),
    )
}

fn address(groups: u32) -> libc::sockaddr_nl {
    let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    address.nl_groups = groups;
    address
}

fn syscall(result: i32) -> io::Result<i32> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

fn socket(protocol: i32, groups: u32) -> io::Result<OwnedFd> {
    let raw = syscall(unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            protocol,
        )
    })?;
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    let local = address(groups);
    syscall(unsafe {
        libc::bind(
            socket.as_raw_fd(),
            (&raw const local).cast(),
            size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    })?;
    Ok(socket)
}

pub(super) fn receive(socket: &OwnedFd, bytes: &mut [u8]) -> io::Result<usize> {
    let mut sender = address(0);
    let mut sender_len = size_of::<libc::sockaddr_nl>() as libc::socklen_t;
    let count = unsafe {
        libc::recvfrom(
            socket.as_raw_fd(),
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            libc::MSG_DONTWAIT | libc::MSG_TRUNC,
            (&raw mut sender).cast(),
            &mut sender_len,
        )
    };
    if count < 0 {
        return Err(io::Error::last_os_error());
    }
    if sender.nl_pid != 0 || count as usize > bytes.len() {
        return Ok(0);
    }
    Ok(count as usize)
}

fn poll_inner(descriptors: &mut [libc::pollfd], timeout_ms: i32) -> io::Result<bool> {
    match syscall(unsafe {
        libc::poll(descriptors.as_mut_ptr(), descriptors.len() as _, timeout_ms)
    }) {
        Ok(ready) => Ok(ready > 0),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(false),
        Err(error) => Err(error),
    }
}

pub(super) fn poll(descriptors: &mut [libc::pollfd]) -> io::Result<()> {
    poll_inner(descriptors, 250)?;
    Ok(())
}

pub(super) fn descriptor(fd: &impl AsRawFd) -> libc::pollfd {
    libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }
}

pub(super) fn usb_socket() -> io::Result<OwnedFd> {
    socket(libc::NETLINK_KOBJECT_UEVENT, 1)
}

fn family_reply(bytes: &[u8]) -> io::Result<(u16, u32)> {
    for (kind, payload) in messages(bytes) {
        if kind == libc::NLMSG_ERROR as u16
            && let Some(code) = dword(payload, 0)
        {
            return Err(io::Error::from_raw_os_error((code as i32).saturating_neg()));
        }
        if kind != CONTROL || payload.len() < GENL_HEADER || payload[0] != 1 {
            continue;
        }
        let mut attrs = attributes(&payload[GENL_HEADER..]);
        let family = attrs.find_map(|(kind, value)| (kind == 1).then(|| word(value, 0)).flatten());
        let groups = attributes(&payload[GENL_HEADER..])
            .find_map(|(kind, value)| (kind == 7).then_some(value));
        if let (Some(family), Some(groups)) = (family, groups) {
            for (_, group) in attributes(groups) {
                if attributes(group).any(|(kind, value)| kind == 1 && value == b"acpi_mc_group\0")
                    && let Some(id) = attributes(group)
                        .find_map(|(kind, value)| (kind == 2).then(|| dword(value, 0)).flatten())
                {
                    return Ok((family, id));
                }
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "ACPI netlink multicast group not found",
    ))
}

pub(super) fn acpi_socket() -> io::Result<(OwnedFd, u16)> {
    let socket = socket(libc::NETLINK_GENERIC, 0)?;
    let mut request = [0u8; 36];
    request[0..4].copy_from_slice(&36u32.to_ne_bytes());
    request[4..6].copy_from_slice(&CONTROL.to_ne_bytes());
    request[6..8].copy_from_slice(&(libc::NLM_F_REQUEST as u16).to_ne_bytes());
    request[8..12].copy_from_slice(&1u32.to_ne_bytes());
    request[16..20].copy_from_slice(&[3, 2, 0, 0]);
    request[20..22].copy_from_slice(&15u16.to_ne_bytes());
    request[22..24].copy_from_slice(&2u16.to_ne_bytes());
    request[24..35].copy_from_slice(b"acpi_event\0");
    let kernel = address(0);
    if unsafe {
        libc::sendto(
            socket.as_raw_fd(),
            request.as_ptr().cast(),
            request.len(),
            0,
            (&raw const kernel).cast(),
            size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    if !poll_inner(&mut [descriptor(&socket)], 1000)? {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "ACPI netlink family lookup",
        ));
    }
    let mut reply = [0u8; 8192];
    let length = receive(&socket, &mut reply)?;
    let (family, group) = family_reply(&reply[..length])?;
    syscall(unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_NETLINK,
            libc::NETLINK_ADD_MEMBERSHIP,
            (&raw const group).cast(),
            size_of::<u32>() as libc::socklen_t,
        )
    })?;
    Ok((socket, family))
}

fn c_string(bytes: &[u8]) -> &[u8] {
    bytes.split(|&byte| byte == 0).next().unwrap_or_default()
}

pub(super) fn wmi_notification(bytes: &[u8], family: u16, bus_id: &[u8]) -> bool {
    messages(bytes).any(|(kind, payload)| {
        kind == family
            && payload.len() >= GENL_HEADER
            && payload[0] == 1
            && attributes(&payload[GENL_HEADER..]).any(|(kind, event)| {
                kind == 1
                    && event.len() >= 44
                    && c_string(&event[..20]) == b"wmi"
                    && c_string(&event[20..35]) == bus_id
                    && dword(event, 36) == Some(0xa0)
            })
    })
}

pub(super) fn camera_attached(bytes: &[u8]) -> bool {
    let mut action = false;
    let mut usb = false;
    let mut device = false;
    let mut product = false;
    for field in bytes.split(|&byte| byte == 0) {
        match field {
            b"ACTION=add" => action = true,
            b"SUBSYSTEM=usb" => usb = true,
            b"DEVTYPE=usb_device" => device = true,
            _ if field.starts_with(b"PRODUCT=") => {
                let mut ids = field[8..].split(|&byte| byte == b'/');
                let parse = |value| {
                    std::str::from_utf8(value)
                        .ok()
                        .and_then(|value| u16::from_str_radix(value, 16).ok())
                };
                product = ids.next().and_then(parse) == Some(0x3277)
                    && ids.next().and_then(parse) == Some(0x00a8);
            }
            _ => {}
        }
    }
    action && usb && device && product
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_camera_device_arrival() {
        for (action, subsystem, device, product, expected) in [
            ("add", "usb", "usb_device", "3277/a8/4", true),
            ("add", "usb", "usb_device", "3277/00A8/4", true),
            ("remove", "usb", "usb_device", "3277/a8/4", false),
            ("add", "usb", "usb_interface", "3277/a8/4", false),
            ("add", "usb", "usb_device", "3277/b6/4", false),
            ("add", "input", "usb_device", "3277/a8/4", false),
        ] {
            let event = format!(
                "ACTION={action}\0SUBSYSTEM={subsystem}\0DEVTYPE={device}\0PRODUCT={product}\0"
            );
            assert_eq!(camera_attached(event.as_bytes()), expected);
        }
    }

    #[test]
    fn matches_only_the_expected_acpi_notification() {
        let mut message = [0u8; 68];
        message[..4].copy_from_slice(&68u32.to_ne_bytes());
        message[4..6].copy_from_slice(&42u16.to_ne_bytes());
        message[16] = 1;
        message[20..22].copy_from_slice(&48u16.to_ne_bytes());
        message[22..24].copy_from_slice(&1u16.to_ne_bytes());
        message[24..27].copy_from_slice(b"wmi");
        message[44..54].copy_from_slice(b"PNP0C14:02");
        message[60..64].copy_from_slice(&0xa0u32.to_ne_bytes());
        assert!(wmi_notification(&message, 42, b"PNP0C14:02"));
        assert!(!wmi_notification(&message, 42, b"PNP0C14:01"));
        assert!(!wmi_notification(&message, 43, b"PNP0C14:02"));
        assert!(!wmi_notification(&message[..67], 42, b"PNP0C14:02"));
    }
}
