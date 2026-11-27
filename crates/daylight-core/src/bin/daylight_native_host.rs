use std::io::{self, Write};
use std::os::unix::net::UnixStream;

use daylight_core::browser::socket::default_browser_socket_path;
use daylight_core::browser::{
    read_native_message, write_native_message, BrowserEvent, NativeResponse,
};

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    let sock_path = default_browser_socket_path();
    let mut stream: Option<UnixStream> = UnixStream::connect(&sock_path).ok();

    while let Ok(Some(raw_bytes)) = read_native_message(&mut reader) {
        let parsed: Result<BrowserEvent, _> = serde_json::from_slice(&raw_bytes);
        let response = match parsed {
            Ok(event) => {
                if stream.is_none() {
                    stream = UnixStream::connect(&sock_path).ok();
                }

                let mut daemon_connected = false;
                if let Some(ref mut s) = stream {
                    let line = match serde_json::to_string(&event) {
                        Ok(json) => format!("{}\n", json),
                        Err(_) => continue,
                    };
                    if s.write_all(line.as_bytes()).is_ok() && s.flush().is_ok() {
                        daemon_connected = true;
                    } else {
                        // Daemon may have restarted; drop stale stream and retry once
                        stream = UnixStream::connect(&sock_path).ok();
                        if let Some(ref mut retry) = stream {
                            if retry.write_all(line.as_bytes()).is_ok() && retry.flush().is_ok() {
                                daemon_connected = true;
                            }
                        }
                    }
                }

                NativeResponse {
                    ok: true,
                    daemon_connected,
                    message: if daemon_connected {
                        None
                    } else {
                        Some("daylightd is not running".to_string())
                    },
                }
            }
            Err(e) => NativeResponse {
                ok: false,
                daemon_connected: stream.is_some(),
                message: Some(format!("Invalid browser event: {}", e)),
            },
        };

        if let Ok(resp_bytes) = serde_json::to_vec(&response) {
            if write_native_message(&mut writer, &resp_bytes).is_err() {
                break;
            }
        }
    }
}
