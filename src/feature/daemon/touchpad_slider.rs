use super::config::TouchpadSlider;
use crate::common::{
    touchpad_device,
    touchpad_protocol::{self as protocol, Direction, Slider, SliderEvent},
};
use anyhow::{Context, Result};
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, uinput::VirtualDevice};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::fd::AsRawFd,
    os::unix::fs::OpenOptionsExt,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

fn key(event: SliderEvent, swap: bool) -> KeyCode {
    let volume = (event.slider == Slider::Volume) != swap;
    match (volume, event.direction) {
        (true, Direction::Up) => KeyCode::KEY_VOLUMEUP,
        (true, Direction::Down) => KeyCode::KEY_VOLUMEDOWN,
        (false, Direction::Up) => KeyCode::KEY_BRIGHTNESSUP,
        (false, Direction::Down) => KeyCode::KEY_BRIGHTNESSDOWN,
    }
}

fn virtual_device() -> io::Result<VirtualDevice> {
    let keys: AttributeSet<KeyCode> = [
        KeyCode::KEY_VOLUMEUP,
        KeyCode::KEY_VOLUMEDOWN,
        KeyCode::KEY_BRIGHTNESSUP,
        KeyCode::KEY_BRIGHTNESSDOWN,
        KeyCode::KEY_SYSRQ,
    ]
    .into_iter()
    .collect();
    VirtualDevice::builder()?
        .name("magicbookartd touchpad_slider")
        .with_keys(&keys)?
        .build()
}

fn read_reports(
    file: &mut File,
    output: &mut VirtualDevice,
    swap: bool,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut buffer = [0u8; 4096];
    while !stop.load(Ordering::Relaxed) {
        let mut fd = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: fd points to one initialized pollfd and remains valid for this call.
        let ready = unsafe { libc::poll(&mut fd, 1, 250) };
        if ready < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if ready == 0 {
            continue;
        }
        if fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "HID device disconnected",
            ));
        }
        match file.read(&mut buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "HID device closed",
                ));
            }
            Ok(n) => {
                let report = &buffer[..n];
                let key_code = if protocol::is_knuckle_report(report) {
                    Some(KeyCode::KEY_SYSRQ)
                } else {
                    protocol::decode(report).map(|event| key(event, swap))
                };
                if let Some(key_code) = key_code {
                    let code = key_code.code();
                    // emit appends SYN_REPORT; separate frames ensure a complete key click.
                    output.emit(&[InputEvent::new(EventType::KEY.0, code, 1)])?;
                    output.emit(&[InputEvent::new(EventType::KEY.0, code, 0)])?;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub(super) fn run(config: TouchpadSlider, stop: &AtomicBool) -> Result<()> {
    // Keep one virtual device across HID reconnections; no duplicate desktop devices.
    let mut output =
        virtual_device().context("touchpad_slider: cannot create /dev/uinput device")?;
    eprintln!(
        "touchpad_slider: started, swap_left_right={}",
        config.swap_left_right
    );
    let mut last_error = String::new();
    while !stop.load(Ordering::Relaxed) {
        let result = (|| -> Result<()> {
            let path = touchpad_device::discover()
                .context("cannot discover the TOPS0102 touchpad")?
                .context("waiting for TOPS0102 35CC:0104")?;
            let mut file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
                .with_context(|| format!("cannot open {}", path.display()))?;
            eprintln!("touchpad_slider: listening on {}", path.display());
            last_error.clear();
            read_reports(&mut file, &mut output, config.swap_left_right, stop)
                .with_context(|| format!("cannot process reports from {}", path.display()))
        })();
        if let Err(error) = result {
            let message = format!("{error:#}");
            if message != last_error {
                eprintln!("touchpad_slider: {message}; retrying in 2 seconds");
                last_error = message;
            }
            for _ in 0..20 {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
    eprintln!("touchpad_slider: stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swap_changes_function_without_reversing_direction() {
        for (slider, direction, normal, swapped) in [
            (
                Slider::Volume,
                Direction::Up,
                KeyCode::KEY_VOLUMEUP,
                KeyCode::KEY_BRIGHTNESSUP,
            ),
            (
                Slider::Volume,
                Direction::Down,
                KeyCode::KEY_VOLUMEDOWN,
                KeyCode::KEY_BRIGHTNESSDOWN,
            ),
            (
                Slider::Brightness,
                Direction::Up,
                KeyCode::KEY_BRIGHTNESSUP,
                KeyCode::KEY_VOLUMEUP,
            ),
            (
                Slider::Brightness,
                Direction::Down,
                KeyCode::KEY_BRIGHTNESSDOWN,
                KeyCode::KEY_VOLUMEDOWN,
            ),
        ] {
            assert_eq!(key(SliderEvent { slider, direction }, false), normal);
            assert_eq!(key(SliderEvent { slider, direction }, true), swapped);
        }
    }
}
