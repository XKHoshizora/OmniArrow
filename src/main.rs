#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod activity;
mod app;
mod config;
mod connect_code;
mod console;
mod desktop;
mod display;
mod instance;
mod layout;
mod link;
mod native;
mod preview;
mod router;
mod update;

use anyhow::{Context, Result, bail};
use std::path::PathBuf;

fn main() -> Result<()> {
    #[cfg(windows)]
    if let Some(result) = native::input_component() {
        // No profile, async runtime, network, updater, console or tray.
        // Do not print the arguments or the contents of an IPC error.
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    main_app()
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main_app() -> Result<()> {
    #[cfg(any(windows, target_os = "macos"))]
    let cli = std::env::args_os().skip(1).any(|a| {
        matches!(
            a.to_str(),
            Some("--no-open" | "-h" | "--help" | "-V" | "--version")
        )
    });
    #[cfg(windows)]
    if cli {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: explicit CLI calls may inherit an existing terminal. Never create one.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let result = launch().await;
    #[cfg(any(windows, target_os = "macos"))]
    if !cli && let Err(e) = &result {
        desktop::alert(&format!("{e:#}"));
    }
    result
}

async fn launch() -> Result<()> {
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--windows-setup")) {
        // The installer frontend never opens an input backend or a device profile.
        let action = desktop::setup::run()?;
        std::process::exit(action);
    }
    let mut dir = None;
    #[cfg(windows)]
    let mut login = false;
    #[cfg(not(windows))]
    let login = false;
    let mut interactive = true;
    let mut stats = false;
    let mut compare_links = false;
    let mut previous = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--no-open") => interactive = false,
            #[cfg(windows)]
            Some("--on-login") => login = true,
            Some("--session-stats") => stats = true,
            Some("--compare-links") => compare_links = true,
            Some("--after-update") => {
                previous = Some(args.next().context("missing update reference")?);
            }
            Some("--config-dir") => {
                dir = Some(PathBuf::from(
                    args.next().context("missing configuration path")?,
                ))
            }
            Some("-V" | "--version") => {
                println!("Omni Arrow {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("-h" | "--help") => {
                println!("omniarrow [--no-open] [--config-dir PATH] [--version]");
                println!("omniarrow --config-dir PATH --session-stats [--compare-links]");
                return Ok(());
            }
            #[cfg(target_os = "macos")]
            Some(s) if s.starts_with("-psn_") => {}
            _ => bail!("unknown option, use --help"),
        }
    }
    if compare_links && !stats {
        bail!("--compare-links requires --session-stats")
    }
    if stats && (!interactive || dir.is_none()) {
        bail!("--session-stats requires the native UI and --config-dir PATH")
    }
    let dir = match dir {
        Some(d) => d,
        None => config::default_dir()?,
    };
    i18n::initialize(&dir);
    let Some(owner) = (if let Some(previous) = previous {
        anyhow::ensure!(interactive && !stats, "invalid update launch");
        Some(update::resume(&dir, &previous)?)
    } else {
        instance::Instance::acquire(&dir, interactive)?
    }) else {
        return Ok(());
    };
    let app = app::App::new(dir.join("device-v2.json"))?;
    #[cfg(windows)]
    if interactive {
        desktop::setup::sync_version();
    }
    if stats {
        app.measure_link
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if compare_links {
            app.compare_links(true);
        }
        let test = std::sync::Arc::downgrade(&app);
        tokio::spawn(async move {
            use std::io::Write;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let Some(app) = test.upgrade() else { break };
                if writeln!(std::io::stdout(), "{}", app.session_stats()).is_err() {
                    app.end_comparison();
                    break;
                }
                if compare_links {
                    app.compare_links(false);
                }
            }
        });
    }
    if interactive {
        return desktop::run(app, owner, dir.join("window-v1.json"), login);
    }
    // Only the explicit headless mode owns a loopback console.
    let _owner = owner;
    let server = console::Console::bind(app).await?;
    println!(
        "Omni Arrow {}   |   Local console (keep this link private)\n{}\n\nF11  Pin keyboard     F12  Return home\nCtrl+C to stop sharing and exit.",
        env!("CARGO_PKG_VERSION"),
        server.url
    );
    server.run().await
}
