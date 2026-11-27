use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::signal;
use tokio::sync::{mpsc, watch};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use daylight_core::{
    Database, EngineConfig, EngineEvent, KWinWaylandProvider, StorageRepository, TrackingEngine,
    TrackingProvider,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "daylight_core=info".into()),
        )
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .init();

    let args: Vec<String> = std::env::args().collect();
    let engine_mode = args.iter().any(|a| a == "--engine");
    let persist = args.iter().any(|a| a == "--persist");
    let db_path = args
        .windows(2)
        .find(|w| w[0] == "--db")
        .map(|w| std::path::PathBuf::from(&w[1]));
    let idle_secs = args
        .windows(2)
        .find(|w| w[0] == "--idle")
        .and_then(|w| w[1].parse::<u64>().ok())
        .unwrap_or(60);

    if engine_mode {
        run_engine_diag(idle_secs, persist, db_path).await
    } else {
        run_raw_diag().await
    }
}

async fn run_engine_diag(
    idle_secs: u64,
    persist: bool,
    db_path: Option<std::path::PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("============================================================");
    println!("  DAYLIGHT v0.1 - Tracking Engine Live Diagnostic (--engine)");
    println!("============================================================");
    println!(" Desktop Target : KDE Plasma 6.8.3 (Wayland)");
    println!(
        " Idle Threshold : {} seconds (ext_idle_notifier_v1)",
        idle_secs
    );
    println!(" Lifecycle      : ScreenSaver Lock + systemd PrepareForSleep");
    println!(
        " Persistence    : {}",
        if persist {
            "SQLite enabled"
        } else {
            "In-memory only"
        }
    );
    println!("------------------------------------------------------------\n");

    let storage = if persist {
        let db = match db_path {
            Some(ref p) => Database::open(p)?,
            None => Database::open_default()?,
        };
        println!(" [OK] SQLite database opened at {:?}", db.path());
        Some(StorageRepository::new(db))
    } else {
        None
    };

    let provider = KWinWaylandProvider::new();
    let (event_tx, mut event_rx) = mpsc::channel(64);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let engine_handle = tokio::spawn(async move {
        TrackingEngine::run_with_storage(
            provider,
            EngineConfig {
                idle_threshold_seconds: idle_secs,
            },
            storage,
            event_tx,
            shutdown_rx,
        )
        .await
    });

    #[cfg(unix)]
    let mut sigterm = signal::unix::signal(signal::unix::SignalKind::terminate())
        .expect("Failed to register SIGTERM handler");

    tokio::select! {
        _ = signal::ctrl_c() => {
            println!("\nReceived Ctrl+C. Finalizing active session...");
        }
        _ = async {
            #[cfg(unix)]
            { sigterm.recv().await; }
            #[cfg(not(unix))]
            { std::future::pending::<()>().await; }
        } => {
            println!("\nReceived SIGTERM. Finalizing active session...");
        }
        _ = async {
            while let Some(ev) = event_rx.recv().await {
                match ev {
                    EngineEvent::SessionStarted { app_identifier, display_name, window_title } => {
                        println!("[START]  {} ({}) — \"{}\"", display_name, app_identifier, window_title);
                    }
                    EngineEvent::SessionCompleted(s) => {
                        println!(
                            "[DONE]   {} ({}) | active={}s | intervals={} | idle_periods={} | status={:?}",
                            s.display_name,
                            s.app_identifier,
                            s.duration_seconds,
                            s.active_intervals.len(),
                            s.idle_intervals.len(),
                            s.status
                        );
                    }
                    EngineEvent::SystemStateChanged(state) => {
                        println!("[STATE]  System state -> {:?}", state);
                    }
                    EngineEvent::IdleRecorded(idle) => {
                        println!("[IDLE]   Reason={:?} | duration={}s", idle.reason, idle.duration_seconds);
                    }
                    EngineEvent::TrackingPaused => {
                        println!("[STATE]  Tracking paused");
                    }
                    EngineEvent::TrackingResumed => {
                        println!("[STATE]  Tracking resumed");
                    }
                    EngineEvent::IntervalCompleted(_) => {}
                }
            }
        } => {}
    }

    let _ = shutdown_tx.send(true);
    if let Ok(Ok(_)) = engine_handle.await {
        // Drain any remaining finalization events
        while let Ok(ev) = event_rx.try_recv() {
            if let EngineEvent::SessionCompleted(s) = ev {
                println!(
                    "[DONE]   {} ({}) | active={}s | status={:?}",
                    s.display_name, s.app_identifier, s.duration_seconds, s.status
                );
            }
        }
    }

    println!("Engine diagnostic finished cleanly.");
    Ok(())
}

async fn run_raw_diag() -> Result<(), Box<dyn std::error::Error>> {
    println!("============================================================");
    println!("  DAYLIGHT v0.1 - Active Window Tracking Diagnostic Tool   ");
    println!("============================================================");
    println!(" Desktop Target : KDE Plasma 6.8.3 (Wayland)");
    println!(" Provider       : KWin Script Compositor Integration");
    println!(" DBus Endpoint  : org.daylight.Tracker (/org/daylight/Tracker)");
    println!(" Status         : Initializing...");
    println!("------------------------------------------------------------\n");

    let mut provider = KWinWaylandProvider::new();
    let mut rx = match provider.start().await {
        Ok(receiver) => {
            println!(" [OK] Connected to KWin Scripting engine.");
            println!(" [OK] Tracking script registered and active in compositor.");
            println!(" [OK] Listening for active window focus changes...");
            println!("\nSwitch between applications to verify tracking.\nPress Ctrl+C to exit.\n");
            println!(
                "{:<12} | {:<25} | {:<8} | {:<50}",
                "TIME", "APPLICATION ID", "PID", "WINDOW TITLE"
            );
            println!("{:-<12}-+-{:-<25}-+-{:-<8}-+-{:-<50}", "", "", "", "");
            receiver
        }
        Err(err) => {
            eprintln!("\n [FAIL] Failed to start KWin Wayland provider: {}", err);
            eprintln!(" Please ensure you are running on KDE Plasma Wayland.");
            return Err(err.into());
        }
    };

    let event_count = Arc::new(AtomicUsize::new(0));
    let count_clone = event_count.clone();

    #[cfg(unix)]
    let mut sigterm = signal::unix::signal(signal::unix::SignalKind::terminate())
        .expect("Failed to register SIGTERM handler");

    tokio::select! {
        _ = signal::ctrl_c() => {
            println!("\n\nReceived termination signal (Ctrl+C). Cleaning up...");
        }
        _ = async {
            #[cfg(unix)]
            {
                sigterm.recv().await;
            }
            #[cfg(not(unix))]
            {
                std::future::pending::<()>().await;
            }
        } => {
            println!("\n\nReceived termination signal (SIGTERM). Cleaning up...");
        }
        _ = async {
            while let Some(event) = rx.recv().await {
                let n = count_clone.fetch_add(1, Ordering::SeqCst) + 1;
                let time_str = event.timestamp.format("%H:%M:%S%.3f").to_string();
                let pid_str = event.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".to_string());

                let title = if event.window_title.chars().count() > 48 {
                    let truncated: String = event.window_title.chars().take(45).collect();
                    format!("{}...", truncated)
                } else {
                    event.window_title.clone()
                };

                println!("{:<12} | {:<25} | {:<8} | {:<50} (Event #{})",
                    time_str,
                    event.app_id,
                    pid_str,
                    title,
                    n
                );
            }
        } => {}
    }

    println!("\nUnloading KWin tracking script from compositor...");
    if let Err(e) = provider.stop().await {
        eprintln!("Warning during provider stop: {}", e);
    } else {
        println!(" [OK] Script unloaded successfully.");
    }

    let total = event_count.load(Ordering::SeqCst);
    println!("Total window change events captured: {}", total);
    println!("Diagnostic finished.");

    Ok(())
}
