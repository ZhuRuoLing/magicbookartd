mod camera;
mod config;
mod touchpad_slider;

use anyhow::{Context, Result, anyhow, bail};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub(crate) fn run(args: &[String]) -> Result<()> {
    let mut path = PathBuf::from("/etc/magicbookartd.toml");
    let mut check = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-c" | "--config" => path = iter.next().context("-c requires a file path")?.into(),
            "--check-config" => check = true,
            "-h" | "--help" => {
                println!(
                    "magicbookartd daemon [-c FILE] [--check-config]\nDefault configuration: /etc/magicbookartd.toml\nRuns in foreground; use systemd for background operation."
                );
                return Ok(());
            }
            _ => bail!("unknown argument: {arg}"),
        }
    }
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read configuration {}", path.display()))?;
    let config: config::Config = toml::from_str(&contents)
        .with_context(|| format!("cannot parse configuration {}", path.display()))?;
    if check {
        println!("Configuration valid: {}", path.display());
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&stop))
            .with_context(|| format!("cannot register shutdown signal {signal}"))?;
    }
    // Feature modules own their resources; the daemon owns configuration and lifecycle.
    let worker = if config.touchpad_slider.enabled {
        let stop = Arc::clone(&stop);
        Some(
            thread::Builder::new()
                .name("touchpad_slider".into())
                .spawn(move || touchpad_slider::run(config.touchpad_slider, &stop))
                .context("cannot start touchpad_slider thread")?,
        )
    } else {
        eprintln!("touchpad_slider: disabled");
        None
    };
    let camera_worker = if config.camera_notifications.enabled {
        let stop = Arc::clone(&stop);
        Some(
            thread::Builder::new()
                .name("camera_notifications".into())
                .spawn(move || {
                    if let Err(error) = camera::run(&stop) {
                        eprintln!("camera_notifications: {error:#}; disabled");
                    }
                })
                .context("cannot start camera_notifications thread")?,
        )
    } else {
        None
    };
    while !stop.load(Ordering::Relaxed) {
        if worker.as_ref().is_some_and(|w| w.is_finished()) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    stop.store(true, Ordering::Relaxed);
    if let Some(camera_worker) = camera_worker {
        camera_worker
            .join()
            .map_err(|_| anyhow!("camera_notifications thread panicked"))?;
    }
    if let Some(worker) = worker {
        worker
            .join()
            .map_err(|_| anyhow!("touchpad_slider thread panicked"))??;
    }
    Ok(())
}
