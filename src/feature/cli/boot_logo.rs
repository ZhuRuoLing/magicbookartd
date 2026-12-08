use anyhow::{Context, Result, bail};
use std::{
    fs::{File, OpenOptions},
    io,
    os::fd::AsRawFd,
};

const DEVICE: &str = "/dev/honor-boot-logo";
const HELP: &str = "Usage: magicbookartd boot-logo <info | validate FILE.bmp | reset>\n\n  info               Query the firmware buffer\n  validate FILE.bmp  Validate a staged BMP\n  reset              Restore the firmware default boot logo";

// Keep the ioctl numbers and layout in sync with dkms/magicbookartd_boot_logo.h.
const GET_INFO: libc::Ioctl = libc::_IOR::<LogoInfo>(b'M' as u32, 0);
const VALIDATE: libc::Ioctl = libc::_IO(b'M' as u32, 1);
const RESET: libc::Ioctl = libc::_IO(b'M' as u32, 2);
const ACPI_NVS: u32 = 1;

#[repr(C)]
#[derive(Default)]
struct LogoInfo {
    capacity: u32,
    flags: u32,
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [] => println!("{HELP}"),
        [arg] if matches!(arg.as_str(), "-h" | "--help") => println!("{HELP}"),
        [arg] if arg == "info" => {
            let device = File::open(DEVICE).with_context(|| format!("open {DEVICE}"))?;
            let mut info = LogoInfo::default();
            // GET_INFO writes exactly one LogoInfo to this initialized stack slot.
            if unsafe { libc::ioctl(device.as_raw_fd(), GET_INFO, &mut info as *mut LogoInfo) } < 0
            {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(libc::ENODATA) {
                    return Err(error).context("firmware returned no Logo upload buffer");
                }
                return Err(error).context("query firmware Logo buffer");
            }
            println!("Firmware buffer capacity: {} bytes", info.capacity);
            println!("Entire buffer in ACPI NVS: {}", info.flags & ACPI_NVS != 0);
        }
        [arg, path] if arg == "validate" => {
            let mut bmp = File::open(path).with_context(|| format!("open {path}"))?;
            let mut device = OpenOptions::new()
                .write(true)
                .open(DEVICE)
                .with_context(|| format!("open {DEVICE}"))?;
            io::copy(&mut bmp, &mut device).context("stage boot Logo BMP")?;
            // VALIDATE inspects the staged bytes for this file descriptor.
            if unsafe { libc::ioctl(device.as_raw_fd(), VALIDATE) } < 0 {
                return Err(io::Error::last_os_error()).context("validate boot Logo BMP");
            }
            println!("Valid boot Logo BMP: {path}");
        }
        [arg] if arg == "reset" => {
            let device = OpenOptions::new()
                .write(true)
                .open(DEVICE)
                .with_context(|| format!("open {DEVICE}"))?;
            // RESET has no argument and returns the firmware operation status.
            if unsafe { libc::ioctl(device.as_raw_fd(), RESET) } < 0 {
                return Err(io::Error::last_os_error()).context("restore default boot Logo");
            }
            println!("Firmware accepted the default boot Logo reset. Check it after reboot.");
        }
        _ => bail!("{HELP}"),
    }
    Ok(())
}
