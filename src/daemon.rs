use crate::{config, touchpad_slider};
use std::{
    error::Error,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut path = PathBuf::from("/etc/magicbookartd.toml");
    let mut check = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-c" | "--config" => path = iter.next().ok_or("-c requires a file path")?.into(),
            "--check-config" => check = true,
            "-h" | "--help" => {
                println!(
                    "magicbookartd daemon [-c FILE] [--check-config]\nDefault configuration: /etc/magicbookartd.toml\nRuns in foreground; use systemd for background operation."
                );
                return Ok(());
            }
            _ => return Err(format!("unknown argument: {arg}").into()),
        }
    }
    let contents =
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let config: config::Config =
        toml::from_str(&contents).map_err(|e| format!("{}: {e}", path.display()))?;
    if check {
        println!("Configuration valid: {}", path.display());
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&stop))?;
    }
    // Feature modules own their resources; the daemon owns configuration and lifecycle.
    let worker = if config.touchpad_slider.enabled {
        let stop = Arc::clone(&stop);
        Some(
            thread::Builder::new()
                .name("touchpad_slider".into())
                .spawn(move || touchpad_slider::run(config.touchpad_slider, &stop))?,
        )
    } else {
        eprintln!("touchpad_slider: disabled");
        None
    };
    while !stop.load(Ordering::Relaxed) {
        if worker.as_ref().is_some_and(|w| w.is_finished()) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    stop.store(true, Ordering::Relaxed);
    if let Some(worker) = worker {
        worker
            .join()
            .map_err(|_| "touchpad_slider thread panicked")??;
    }
    Ok(())
}
