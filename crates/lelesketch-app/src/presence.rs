//! Minimal non-blocking Discord Rich Presence indicating that `lelesketch` is open.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};

const DISCORD_APP_ID: &str = "1579549148821200998";

/// Background Discord IPC handle that keeps Rich Presence active while the app is open.
pub(crate) struct DiscordPresence {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl DiscordPresence {
    pub(crate) fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = thread::Builder::new()
            .name("discord-rpc".to_owned())
            .spawn(move || run_presence_loop(&stop_flag))
            .ok();

        Self { stop, handle }
    }
}

impl Drop for DiscordPresence {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_presence_loop(stop: &AtomicBool) {
    let started_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    while !stop.load(Ordering::Relaxed) {
        let mut client = DiscordIpcClient::new(DISCORD_APP_ID);
        if client.connect().is_ok() {
            let payload = activity::Activity::new()
                .details("Sketching & Animating")
                .timestamps(activity::Timestamps::new().start(started_at));

            if client.set_activity(payload).is_ok() {
                // Keep presence alive until app exits or IPC disconnects.
                while !stop.load(Ordering::Relaxed) {
                    if !sleep_interruptible(stop, Duration::from_secs(30)) {
                        break;
                    }
                    let refresh = activity::Activity::new()
                        .details("Sketching & Animating")
                        .timestamps(activity::Timestamps::new().start(started_at));
                    if client.set_activity(refresh).is_err() {
                        break;
                    }
                }
            }
            let _ = client.close();
        }

        if !sleep_interruptible(stop, Duration::from_secs(15)) {
            break;
        }
    }
}

fn sleep_interruptible(stop: &AtomicBool, total: Duration) -> bool {
    let step = Duration::from_millis(250);
    let mut elapsed = Duration::ZERO;
    while elapsed < total {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let chunk = step.min(total - elapsed);
        thread::sleep(chunk);
        elapsed += chunk;
    }
    !stop.load(Ordering::Relaxed)
}
