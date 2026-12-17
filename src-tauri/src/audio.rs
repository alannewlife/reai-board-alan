//! The always-on system microphone: a short-TTL lease on the board's audio,
//! renewed by heartbeat, feeding the SDK's virtual microphone driver.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reai_board_sdk::kernel::audio::{
    resolve_audio_transport, AudioRouteRequest, AudioStreamScope, AudioTransport,
};
use reai_board_sdk::sink::PcmSink;
use reai_board_sdk::AudioStreamAction;
use reai_board_sdk::BoardDevice;
use tokio::runtime::Handle;

use crate::events::{MicState, MicStatus};

/// Identifies this app's lease to the firmware ("LIGH").
const LEASE_ID: u32 = 0x4C49_4748;
const RETRY_DELAY: Duration = Duration::from_secs(5);
/// Board audio counts as flowing while a frame arrived within this window.
const FLOW_WINDOW_MS: u64 = 1500;

/// Receives every decoded PCM frame. Only used to tell whether audio flows;
/// called on the SDK's read threads, so it must never block.
pub struct MeteredSink {
    last_frame_ms: AtomicU64,
}

impl MeteredSink {
    pub fn new() -> Self {
        Self {
            last_frame_ms: AtomicU64::new(0),
        }
    }

    fn flowing(&self) -> bool {
        let last = self.last_frame_ms.load(Ordering::Relaxed);
        last != 0 && now_ms().saturating_sub(last) < FLOW_WINDOW_MS
    }
}

impl PcmSink for MeteredSink {
    fn on_pcm(&self, _samples: &[f32]) {
        self.last_frame_ms.store(now_ms(), Ordering::Relaxed);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn driver_installed() -> bool {
    #[cfg(target_os = "macos")]
    {
        reai_board_sdk::virtual_mic::VirtualMic::is_installed()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// The firmware refused the lease because someone else owns it.
fn is_busy(error: impl std::fmt::Display) -> bool {
    let text = error.to_string();
    text.contains("Busy") || text.contains("LeaseMismatch")
}

pub struct AudioManager {
    device: Arc<BoardDevice>,
    runtime: Handle,
    meter: Arc<MeteredSink>,
    /// Bumped to end the running lease task.
    session: AtomicU64,
    lease_active: AtomicBool,
    transport: Mutex<Option<AudioTransport>>,
    status: Mutex<MicStatus>,
}

impl AudioManager {
    pub fn new(
        device: Arc<BoardDevice>,
        runtime: Handle,
        meter: Arc<MeteredSink>,
    ) -> Arc<Self> {
        Arc::new(Self {
            device,
            runtime,
            meter,
            session: AtomicU64::new(0),
            lease_active: AtomicBool::new(false),
            transport: Mutex::new(None),
            status: Mutex::new(MicStatus::Idle),
        })
    }

    /// Starts (or restarts) the microphone for the current connection.
    pub fn start(self: &Arc<Self>) {
        let session = self.session.fetch_add(1, Ordering::SeqCst) + 1;
        self.lease_active.store(false, Ordering::SeqCst);
        self.set_status(MicStatus::Idle);
        let manager = Arc::clone(self);
        self.runtime.spawn(async move { manager.run(session).await });
    }

    /// Ends the lease task, releases the firmware lease and stops reading.
    pub fn stop(&self) {
        self.session.fetch_add(1, Ordering::SeqCst);
        self.lease_active.store(false, Ordering::SeqCst);
        self.device.stop_local_audio_reader();
        self.set_status(MicStatus::Idle);
        let transport = self.transport.lock().unwrap().take();
        if let (Some(transport), true) = (transport, self.device.is_connected()) {
            let device = Arc::clone(&self.device);
            self.runtime.spawn(async move {
                let _ = device
                    .control_audio_stream(
                        AudioStreamAction::Stop,
                        transport,
                        AudioStreamScope::Session,
                        LEASE_ID,
                        0,
                    )
                    .await;
            });
        }
    }

    pub fn restart(self: &Arc<Self>) {
        self.stop();
        self.start();
    }

    /// What the window shows: an idle lease turns into "streaming" while frames arrive.
    pub fn snapshot(&self) -> MicState {
        let mut status = *self.status.lock().unwrap();
        if status == MicStatus::Idle
            && self.lease_active.load(Ordering::SeqCst)
            && self.meter.flowing()
        {
            status = MicStatus::Streaming;
        }
        MicState {
            installed: driver_installed(),
            status,
        }
    }

    fn set_status(&self, status: MicStatus) {
        *self.status.lock().unwrap() = status;
    }

    fn is_current(&self, session: u64) -> bool {
        self.session.load(Ordering::SeqCst) == session
    }

    /// capability → START lease → local reader, then heartbeats until the lease
    /// is lost or the session is superseded (disconnect, restart).
    async fn run(self: Arc<Self>, session: u64) {
        loop {
            if !self.is_current(session) {
                return;
            }
            let capabilities = match self.device.query_audio_capabilities().await {
                Ok(capabilities) => capabilities,
                Err(error) => {
                    log::info!("board audio is unavailable on this firmware: {error}");
                    self.set_status(MicStatus::Unsupported);
                    return;
                }
            };
            let Some(transport) = resolve_audio_transport(
                AudioRouteRequest::BoardFirst,
                self.device.connection(),
                &capabilities,
            ) else {
                log::info!("no board audio transport for this connection");
                self.set_status(MicStatus::Unsupported);
                return;
            };
            let ttl = capabilities
                .default_ttl_ms
                .clamp(3_000, capabilities.max_ttl_ms.max(3_000));
            match self
                .device
                .start_board_audio(transport, AudioStreamScope::Session, LEASE_ID, ttl)
                .await
            {
                Ok(_) => {}
                Err(error) if is_busy(&error) => {
                    log::info!("board microphone is in use by another app: {error}");
                    self.set_status(MicStatus::Busy);
                    tokio::time::sleep(RETRY_DELAY).await;
                    continue;
                }
                Err(error) => {
                    log::info!("board audio did not start: {error}");
                    tokio::time::sleep(RETRY_DELAY).await;
                    continue;
                }
            }
            *self.transport.lock().unwrap() = Some(transport);
            self.lease_active.store(true, Ordering::SeqCst);
            self.set_status(MicStatus::Idle);
            log::info!("board audio lease started on {transport:?}");

            let heartbeat = Duration::from_millis(u64::from(ttl) * 45 / 100);
            while self.is_current(session) {
                tokio::time::sleep(heartbeat).await;
                if !self.is_current(session) {
                    return;
                }
                match self
                    .device
                    .control_audio_stream(
                        AudioStreamAction::Heartbeat,
                        transport,
                        AudioStreamScope::Session,
                        LEASE_ID,
                        ttl,
                    )
                    .await
                {
                    Ok(_) => {}
                    Err(error) => {
                        log::info!("board audio lease lost: {error}");
                        self.lease_active.store(false, Ordering::SeqCst);
                        self.device.stop_local_audio_reader();
                        self.set_status(MicStatus::Idle);
                        tokio::time::sleep(RETRY_DELAY).await;
                        break;
                    }
                }
            }
        }
    }
}
