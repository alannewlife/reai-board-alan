//! Owns the board SDK: starts it, forwards its events to the window, keeps the
//! microphone running, and stays off the keyboard while another app has it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reai_board_sdk::kernel::event::HostBindingState;
use reai_board_sdk::kernel::protocol_hid::{KeyConfig, KeyInfo, ACTIVE_KEY_COUNT};
use reai_board_sdk::virtual_mic::{VirtualMic, VirtualMicConfig};
use reai_board_sdk::{BoardConfig, BoardDevice, BoardEvent, ConnectionType};
use tauri::{AppHandle, Emitter, Manager};
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::audio::{AudioManager, MeteredSink};
use crate::ble_target;
use crate::engine::Input;
use crate::events::{
    BridgeEvent, DeviceInfoPayload, KeyBindingPayload, MicState, MicStatus, SearchState,
};
use crate::holders;
use crate::runner::Runner;
use crate::token;
use crate::tray;

/// How often the supervisor looks at the keyboard and at other keyboard apps.
const TICK: Duration = Duration::from_secs(2);
/// The SDK probes device info right after connecting; read key config after it.
const CONFIG_READ_DELAY: Duration = Duration::from_millis(1500);
const CONFIG_READ_ATTEMPTS: u32 = 3;
/// How long one error stays quiet before it may be shown again.
const ERROR_QUIET: Duration = Duration::from_secs(30);

pub struct BoardService {
    app: AppHandle,
    runtime: Handle,
    meter: Arc<MeteredSink>,
    state: Mutex<ServiceState>,
    wake: Notify,
    started: AtomicBool,
    /// Chords and the keys Alan presses itself.
    runner: Arc<Runner>,
}

#[derive(Default)]
struct ServiceState {
    running: Option<Running>,
    /// Last connection told to the window: "usb", "ble" or none.
    connected: Option<&'static str>,
    /// What the window was last told, to tell a window that loaded afresh.
    told: Told,
    /// Keyboard apps that were already open when Alan started, by pid. Alan
    /// steps aside for these and only these: whoever opened first keeps the board.
    preexisting: Option<BTreeSet<i32>>,
    /// Apps that opened after Alan and were already announced to the window.
    announced: BTreeSet<i32>,
    /// Other keyboard apps that are open; empty when Alan may use the board.
    conflict: Vec<String>,
    last_mic: Option<MicState>,
    /// Consecutive failures to start the SDK; each one doubles the next retry.
    start_failures: u32,
    /// The keyboard's Bluetooth name as written down in this run (ble_target.rs).
    ble_target: Option<String>,
    /// What Alan does about a keyboard that is not connected (events.rs).
    search: SearchState,
    /// The error the window was last told about, and when.
    last_error: Option<(String, Instant)>,
}

#[derive(Clone, Default)]
struct Told {
    device_info: Option<DeviceInfoPayload>,
    bindings: Option<Vec<KeyBindingPayload>>,
    mode: Option<String>,
}

struct Running {
    device: Arc<BoardDevice>,
    audio: Arc<AudioManager>,
    tasks: Vec<JoinHandle<()>>,
}

impl BoardService {
    pub fn new(app: AppHandle, runtime: Handle) -> Arc<Self> {
        let runner = Runner::new(app.clone(), runtime.clone());
        Arc::new(Self {
            app,
            runtime,
            runner,
            meter: Arc::new(MeteredSink::new()),
            state: Mutex::new(ServiceState::default()),
            wake: Notify::new(),
            started: AtomicBool::new(false),
        })
    }

    /// Begin (or resume) talking to the keyboard.
    pub fn start(self: &Arc<Self>) {
        if !self.started.swap(true, Ordering::SeqCst) {
            let service = Arc::clone(self);
            self.runtime.spawn(async move { service.supervise().await });
        } else {
            // The window may have loaded afresh (dev reload, webview crash) and
            // has none of what was sent before: let the current state go out again.
            let mut state = self.state.lock().unwrap();
            state.conflict.clear();
            state.last_mic = None;
            let told = state.told.clone();
            let connected = state.connected;
            let search = state.search;
            drop(state);
            self.emit(BridgeEvent::Connection {
                connection: connected,
                device_info: told.device_info,
            });
            self.emit(BridgeEvent::Search { search });
            if let Some(bindings) = &told.bindings {
                self.emit(BridgeEvent::Bindings { bindings: bindings.clone() });
            }
            if let Some(mode) = told.mode {
                self.emit(BridgeEvent::Mode { mode });
            }
        }
        self.publish_mic_now();
        self.wake.notify_one();
    }

    /// Re-check for conflicting apps right away (the dialog's "重试").
    pub fn retry_now(&self) {
        self.wake.notify_one();
    }

    pub fn runner(&self) -> &Arc<Runner> {
        &self.runner
    }

    pub fn device(&self) -> Option<Arc<BoardDevice>> {
        self.state
            .lock()
            .unwrap()
            .running
            .as_ref()
            .map(|running| Arc::clone(&running.device))
    }

    /// Stops the SDK for good (app exit).
    pub async fn shutdown(&self) {
        self.started.store(false, Ordering::SeqCst);
        self.wake.notify_one();
        self.stop_running().await;
    }

    async fn supervise(self: Arc<Self>) {
        while self.started.load(Ordering::SeqCst) {
            self.reconcile().await;
            let failures = self.state.lock().unwrap().start_failures;
            let delay = TICK.saturating_mul(1 << failures.min(4));
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(delay) => {}
            }
        }
    }

    /// One pass: stay off a keyboard that another keyboard app has — or would
    /// claim the moment it is plugged in — otherwise make sure the SDK runs.
    async fn reconcile(self: &Arc<Self>) {
        let (holders, newcomers) = self.classify(&holders::keyboard_apps());
        for name in newcomers {
            log::info!("{name} opened after Alan; Alan keeps the board");
            self.emit(BridgeEvent::Notice {
                message: format!("{name} 刚打开。本应用先开的，继续使用键盘；想换它用，请先退出本应用。"),
            });
        }
        let (running, conflicted) = {
            let state = self.state.lock().unwrap();
            (state.running.is_some(), state.conflict.clone())
        };

        if !holders.is_empty() {
            if running || holders != conflicted {
                self.stop_running().await;
                self.state.lock().unwrap().conflict = holders.clone();
                log::info!("another keyboard app is open, staying off the board: {holders:?}");
                self.emit(BridgeEvent::Conflict { holders });
            }
            return;
        }

        if !conflicted.is_empty() {
            self.state.lock().unwrap().conflict.clear();
            self.emit(BridgeEvent::Conflict {
                holders: Vec::new(),
            });
        }

        if !running {
            self.start_running().await;
        }
    }

    /// Decides what the apps open right now mean for Alan. Whoever opened
    /// first keeps the keyboard: the apps that were already open when Alan
    /// started are the ones Alan waits for; the rest only arrived later.
    /// Returns their names: (to wait for, to announce).
    fn classify(&self, apps: &[holders::KeyboardApp]) -> (Vec<String>, Vec<String>) {
        let mut state = self.state.lock().unwrap();
        let preexisting = state
            .preexisting
            .get_or_insert_with(|| apps.iter().map(|app| app.pid).collect());
        let (waiting, later) = split_apps(apps, preexisting);
        // Saying who came later only matters while Alan is the one using the board.
        let newcomers = if state.conflict.is_empty() && state.running.is_some() {
            later
                .into_iter()
                .filter(|app| state.announced.insert(app.pid))
                .map(|app| app.name.clone())
                .collect()
        } else {
            Vec::new()
        };
        (waiting, newcomers)
    }

    async fn start_running(self: &Arc<Self>) {
        let config = BoardConfig {
            // The SDK feeds the virtual microphone itself once a lease runs,
            // but never installs the driver behind the user's back.
            virtual_mic: VirtualMicConfig {
                enabled: true,
                auto_install: false,
            },
            // Proves this Mac to the keyboard over Bluetooth, and re-binds
            // the keyboard here on every USB plug (see token.rs).
            host_token: host_token(&self.app),
            ..Default::default()
        };
        let device = match BoardDevice::open(config) {
            Ok(device) => Arc::new(device),
            Err(error) => {
                log::error!("cannot open the board SDK: {error}");
                self.start_failed();
                self.emit(BridgeEvent::Error {
                    message: format!("无法启动键盘服务：{error}"),
                });
                return;
            }
        };
        // Must be set before start().
        device.set_pcm_sink(self.meter.clone());
        // The SDK only retries over Bluetooth on its own when this switch is on:
        // without it, the device name learned over USB is remembered but never
        // scanned for once the cable is pulled. Leaving it on is safe — with no
        // remembered name nothing is scanned, and that name only ever comes
        // from a real USB session's chip_id.
        device.set_auto_reconnect(true);
        // The SDK remembers the keyboard's Bluetooth name only until it stops.
        // Hand back the one written down, so with no cable it looks for the
        // keyboard at once instead of waiting for USB (see ble_target.rs).
        let remembered = remembered_ble_target(&self.app);
        match &remembered {
            Some(name) => {
                log::info!("Bluetooth: looking for the keyboard remembered as {name}");
                device.set_ble_target(Some(name));
            }
            None => {
                log::info!("Bluetooth: no keyboard is remembered yet, so none is looked for before USB has been plugged in once")
            }
        }

        let audio = AudioManager::new(Arc::clone(&device), self.runtime.clone(), self.meter.clone());
        let tasks = vec![
            self.runtime.spawn({
                let service = Arc::clone(self);
                let device = Arc::clone(&device);
                async move { service.pump(device).await }
            }),
            self.runtime.spawn({
                let service = Arc::clone(self);
                let audio = Arc::clone(&audio);
                async move { service.mic_ticker(audio).await }
            }),
        ];

        if let Err(error) = device.start().await {
            for task in tasks {
                task.abort();
            }
            log::error!("cannot start the board SDK: {error}");
            self.start_failed();
            self.emit(BridgeEvent::Error {
                message: format!("无法启动键盘服务：{error}"),
            });
            return;
        }
        log::info!("board SDK started");
        // From now on it is looking — or is not, for lack of a keyboard to look for.
        self.set_search(if remembered.is_some() {
            SearchState::Bluetooth
        } else {
            SearchState::UsbOnly
        });
        let mut state = self.state.lock().unwrap();
        state.start_failures = 0;
        state.running = Some(Running {
            device,
            audio,
            tasks,
        });
    }

    /// A failed start is retried after a growing pause, so a setup that cannot
    /// work is not announced every two seconds.
    fn start_failed(&self) {
        self.state.lock().unwrap().start_failures += 1;
    }

    /// Writes the keyboard's Bluetooth name down for the next start — once a
    /// run per name (see ble_target.rs).
    fn remember_ble_target(&self, name: String) {
        // With a name in hand the SDK looks for the keyboard over Bluetooth.
        self.set_search(SearchState::Bluetooth);
        {
            let mut state = self.state.lock().unwrap();
            if state.ble_target.as_deref() == Some(name.as_str()) {
                return;
            }
            state.ble_target = Some(name.clone());
        }
        let written = self
            .app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())
            .and_then(|dir| ble_target::save(&dir, &name).map_err(|error| error.to_string()));
        match written {
            Ok(()) => log::info!("keyboard remembered for Bluetooth: {name}"),
            Err(error) => {
                // Not written down: try again on the next chance.
                self.state.lock().unwrap().ble_target = None;
                log::warn!("cannot write down the keyboard's Bluetooth name, so the next start needs USB once: {error}");
            }
        }
    }


    /// Tells the window what Alan does about a keyboard that is not connected,
    /// each time that changes.
    fn set_search(&self, search: SearchState) {
        {
            let mut state = self.state.lock().unwrap();
            if state.search == search {
                return;
            }
            state.search = search;
        }
        self.emit(BridgeEvent::Search { search });
    }

    async fn stop_running(&self) {
        let running = self.state.lock().unwrap().running.take();
        if let Some(running) = running {
            for task in running.tasks {
                task.abort();
            }
            running.audio.stop();
            running.device.shutdown_with_offline().await;
            self.runner.reset();
            // Nothing is looked for while the SDK is off.
            self.set_search(SearchState::UsbOnly);
            self.emit(BridgeEvent::Connection {
                connection: None,
                device_info: None,
            });
            log::info!("board SDK stopped");
        }
    }

    fn running(&self) -> Option<(Arc<BoardDevice>, Arc<AudioManager>)> {
        self.state.lock().unwrap().running.as_ref().map(|running| {
            (Arc::clone(&running.device), Arc::clone(&running.audio))
        })
    }

    fn emit(&self, event: BridgeEvent) {
        // The menu bar text follows the two facts that matter while the window is hidden.
        match &event {
            BridgeEvent::Connection { connection, device_info } => {
                let mut state = self.state.lock().unwrap();
                state.connected = *connection;
                if connection.is_none() {
                    // Gone: there is nothing left to tell a window about it.
                    state.told = Told::default();
                } else if device_info.is_some() {
                    // `None` here only means the device's details are not in
                    // yet; the ones that came before are not lost over it.
                    state.told.device_info = device_info.clone();
                }
                drop(state);
                self.update_tray_status();
            }
            // The caller has already recorded `conflict` before announcing it.
            BridgeEvent::Conflict { .. } => self.update_tray_status(),
            BridgeEvent::Bindings { bindings } => self.state.lock().unwrap().told.bindings = Some(bindings.clone()),
            BridgeEvent::Mode { mode } => self.state.lock().unwrap().told.mode = Some(mode.clone()),
            _ => {}
        }
        // The SDK retries some problems every few seconds; one toast is enough.
        if let BridgeEvent::Error { message } = &event {
            let mut state = self.state.lock().unwrap();
            let recent = matches!(&state.last_error, Some((last, at)) if last == message && at.elapsed() < ERROR_QUIET);
            if recent {
                return;
            }
            state.last_error = Some((message.clone(), Instant::now()));
        }
        let _ = self.app.emit("board-event", event);
    }

    fn update_tray_status(&self) {
        let state = self.state.lock().unwrap();
        let text = if state.conflict.is_empty() {
            tray::connection_status(state.connected)
        } else {
            tray::STATUS_OTHER_APP
        };
        drop(state);
        tray::set_status(&self.app, text);
    }

    // ----- events from the SDK -------------------------------------------

    async fn pump(self: Arc<Self>, device: Arc<BoardDevice>) {
        let mut events = device.events();
        loop {
            match events.recv().await {
                Ok(Some(event)) => self.on_board_event(&device, &event).await,
                Ok(None) => break,
                Err(error) => log::debug!("board event stream lagged: {error}"),
            }
        }
    }

    async fn on_board_event(self: &Arc<Self>, device: &Arc<BoardDevice>, event: &BoardEvent) {
        match event {
            BoardEvent::Connection(connection) if connection.connected => {
                // Over USB the SDK has taken the keyboard back: it is bound here
                // again, so it answers over Bluetooth again once the cable is out.
                if connection.connection_type == Some(ConnectionType::Usb) && device.ble_target().is_some() {
                    self.set_search(SearchState::Bluetooth);
                }
                self.emit(BridgeEvent::Connection {
                    connection: connection_name(connection.connection_type),
                    device_info: None,
                });
                // Always-on microphone: start as soon as the board is up.
                if let Some((_, audio)) = self.running() {
                    audio.start();
                }
                self.schedule_config_read(Arc::clone(device));
            }
            BoardEvent::Connection(_) => {
                if let Some((_, audio)) = self.running() {
                    audio.stop();
                }
                // Whatever was held on the keyboard, its release is not coming.
                self.runner.reset();
                self.emit(BridgeEvent::Connection {
                    connection: None,
                    device_info: None,
                });
            }
            BoardEvent::DeviceInfo(info) => {
                let link = connection_name(Some(info.connection_type)).unwrap_or("usb");
                self.emit(BridgeEvent::Connection {
                    connection: Some(link),
                    device_info: Some(DeviceInfoPayload {
                        connection: link,
                        firmware_version: info.firmware_version.clone(),
                        battery: info.battery_level,
                        charging: info.battery_charging,
                        chip_id: info.chip_id.clone(),
                    }),
                });
                // Over USB the SDK has just worked the keyboard's Bluetooth name
                // out; keep it for the next start.
                if let Some(name) = device.ble_target() {
                    self.remember_ble_target(name);
                }
            }
            BoardEvent::KeyPress(key) => {
                let index = key.key_index as u8;
                // Only this board's twelve keys come through here, so the log
                // can hold every one of them: it is how a press is followed.
                log::info!("key {index} {}", if key.pressed { "down" } else { "up" });
                self.runner.feed(Input::Key { index, pressed: key.pressed });
                self.emit(BridgeEvent::Key { index, pressed: key.pressed });
            }
            BoardEvent::ModeChange(mode) => {
                // Where the dial is, in the same trail as the keys: a chord that
                // depends on it can only be read back with both.
                log::info!("dial at {}", mode.mode);
                self.runner.feed(Input::Mode(mode.mode.clone()));
                self.emit(BridgeEvent::Mode {
                    mode: mode.mode.clone(),
                });
            }
            BoardEvent::HostBinding(binding)
                if binding.state == HostBindingState::BoundToOtherHost =>
            {
                // The SDK stops looking over Bluetooth until the keyboard is
                // plugged in here; the window must not send anyone to press keys.
                self.set_search(SearchState::BoundElsewhere);
                self.emit(BridgeEvent::Error {
                    message: "键盘已绑定到另一台电脑，本应用只能用 USB 连接".to_string(),
                });
            }
            BoardEvent::Error(error) => {
                log::warn!("board error: {}", error.message);
                if let Some(message) = user_facing(&error.message) {
                    self.emit(BridgeEvent::Error { message });
                }
            }
            // The rest is housekeeping the window does not show.
            BoardEvent::ComboKey(_)
            | BoardEvent::AiVoiceKey(_)
            | BoardEvent::Reconnect(_)
            | BoardEvent::HostBinding(_) => {}
        }
    }

    /// Pushes the keyboard's key config to the window shortly after connecting.
    fn schedule_config_read(self: &Arc<Self>, device: Arc<BoardDevice>) {
        let service = Arc::clone(self);
        self.runtime.spawn(async move {
            tokio::time::sleep(CONFIG_READ_DELAY).await;
            for attempt in 1..=CONFIG_READ_ATTEMPTS {
                match device.read_key_config().await {
                    Ok(config) => {
                        service.emit(BridgeEvent::Bindings {
                            bindings: to_payloads(&config),
                        });
                        return;
                    }
                    Err(error) => {
                        log::warn!("reading key config failed (attempt {attempt}): {error}");
                        tokio::time::sleep(CONFIG_READ_DELAY).await;
                    }
                }
            }
            service.emit(BridgeEvent::Error {
                message: "读取键位失败，请拔插键盘后重试".to_string(),
            });
        });
    }

    /// The window shows whether the microphone is flowing; tell it on change.
    async fn mic_ticker(self: Arc<Self>, audio: Arc<AudioManager>) {
        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        loop {
            ticker.tick().await;
            let mic = audio.snapshot();
            let changed = {
                let mut state = self.state.lock().unwrap();
                if state.last_mic == Some(mic) {
                    false
                } else {
                    state.last_mic = Some(mic);
                    true
                }
            };
            if changed {
                self.emit(BridgeEvent::Mic { mic });
            }
        }
    }

    // ----- commands from the window ---------------------------------------

    pub async fn read_key_config(&self) -> Result<Vec<KeyBindingPayload>, String> {
        let device = self.device().ok_or("键盘未连接")?;
        let config = device.read_key_config().await.map_err(text)?;
        Ok(to_payloads(&config))
    }

    /// Re-reads the keyboard, replaces one key, writes, and checks by reading
    /// back. Untouched keys — including bindings Alan cannot create — stay.
    pub async fn write_key_binding(
        &self,
        index: usize,
        binding: KeyBindingPayload,
    ) -> Result<Vec<KeyBindingPayload>, String> {
        if index >= ACTIVE_KEY_COUNT {
            return Err(format!("按键序号超出范围: {index}"));
        }
        let device = self.device().ok_or("键盘未连接")?;
        let mut config = device.read_key_config().await.map_err(text)?;
        config.set_key(
            index,
            KeyInfo::new(
                binding.key_class,
                binding.key_value as u8,
                (binding.key_value >> 8) as u8,
            ),
        );
        config.clear_unused_keys();
        device.write_key_config(&config).await.map_err(text)?;

        let read_back = device.read_key_config().await.map_err(text)?;
        let written = &read_back.keys[index];
        if written.key_class != binding.key_class || written.key_value() != binding.key_value {
            let error = format!(
                "写入后回读不一致：键盘返回 0x{:02X} / 0x{:04X}",
                written.key_class,
                written.key_value()
            );
            log::error!("key {index}: {error}");
            return Err(error);
        }
        log::info!(
            "wrote key {index} and read it back: class 0x{:02X}, value 0x{:04X}",
            binding.key_class,
            binding.key_value
        );
        for (i, (before, after)) in config.keys.iter().zip(read_back.keys.iter()).enumerate() {
            if i != index && (before.key_class != after.key_class || before.key_value() != after.key_value()) {
                log::warn!("key {i} changed underneath us while writing key {index}");
            }
        }
        Ok(to_payloads(&read_back))
    }

    pub async fn reset_key_config(&self) -> Result<Vec<KeyBindingPayload>, String> {
        let device = self.device().ok_or("键盘未连接")?;
        device
            .write_key_config(&KeyConfig::default())
            .await
            .map_err(text)?;
        let config = device.read_key_config().await.map_err(text)?;
        let keys = to_payloads(&config);
        log::info!("wrote the factory key config and read it back: {keys:?}");
        Ok(keys)
    }

    /// Installs or removes the virtual microphone driver (asks for the admin
    /// password), then restarts the audio lease so the SDK picks it up.
    pub async fn set_mic_installed(&self, install: bool) -> Result<(), String> {
        let connected = self.running().filter(|(device, _)| device.is_connected());
        if let Some((_, audio)) = &connected {
            audio.stop();
        }
        let outcome = self
            .runtime
            .spawn_blocking(move || {
                #[cfg(target_os = "macos")]
                {
                    let result = if install {
                        VirtualMic::ensure_installed()
                    } else {
                        VirtualMic::uninstall()
                    };
                    result.map_err(text)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = install;
                    Err("系统麦克风仅支持 macOS".to_string())
                }
            })
            .await
            .map_err(text)?;
        match outcome {
            Ok(()) => {
                if let Some((_, audio)) = connected {
                    audio.restart();
                }
                self.publish_mic_now();
                Ok(())
            }
            Err(error) => {
                if let Some((_, audio)) = connected {
                    audio.start();
                }
                Err(error)
            }
        }
    }

    pub fn publish_mic_now(&self) {
        let mic = match self.running() {
            Some((_, audio)) => audio.snapshot(),
            None => MicState {
                installed: driver_installed(),
                status: MicStatus::Idle,
            },
        };
        let changed = {
            let mut state = self.state.lock().unwrap();
            if state.last_mic == Some(mic) {
                false
            } else {
                state.last_mic = Some(mic);
                true
            }
        };
        if changed {
            self.emit(BridgeEvent::Mic { mic });
        }
    }
}

/// The apps open now, split by who was there first: names of the `preexisting`
/// ones Alan waits for, and the ones that opened after Alan.
fn split_apps<'a>(
    apps: &'a [holders::KeyboardApp],
    preexisting: &BTreeSet<i32>,
) -> (Vec<String>, Vec<&'a holders::KeyboardApp>) {
    let mut waiting: Vec<String> = apps
        .iter()
        .filter(|app| preexisting.contains(&app.pid))
        .map(|app| app.name.clone())
        .collect();
    waiting.sort();
    waiting.dedup();
    let later = apps
        .iter()
        .filter(|app| !preexisting.contains(&app.pid))
        .collect();
    (waiting, later)
}

fn connection_name(connection: Option<ConnectionType>) -> Option<&'static str> {
    match connection {
        Some(ConnectionType::Usb) => Some("usb"),
        Some(ConnectionType::Ble) => Some("ble"),
        None => None,
    }
}

fn to_payloads(config: &KeyConfig) -> Vec<KeyBindingPayload> {
    config
        .keys
        .iter()
        .map(|key| KeyBindingPayload {
            key_class: key.key_class,
            key_value: key.key_value(),
        })
        .collect()
}

fn driver_installed() -> bool {
    #[cfg(target_os = "macos")]
    {
        VirtualMic::is_installed()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// The keyboard's Bluetooth admission is exclusive: the host it is bound to
/// keeps the link, everyone else is kicked ~3s into a connection. This token,
/// generated once and kept in the app data dir, is how the keyboard
/// recognizes this Mac. Without it every Bluetooth attempt ends the way the
/// firmware ends them: a silent kick the SDK can only retry forever.
fn host_token(app: &AppHandle) -> Option<[u8; 16]> {
    let dir = match app.path().app_data_dir() {
        Ok(dir) => dir,
        Err(error) => {
            log::warn!("no app data dir, Bluetooth will refuse the keyboard: {error}");
            return None;
        }
    };
    match token::load_or_create(&dir) {
        Ok(token) => {
            let hex = token::to_hex(&token);
            log::info!("host binding token ready ({}…)", &hex[..8]);
            Some(token)
        }
        Err(error) => {
            log::warn!("cannot persist host token, Bluetooth will refuse the keyboard: {error}");
            None
        }
    }
}

/// The keyboard's Bluetooth name as written down on an earlier run; `None`
/// until USB has been plugged in once (ble_target.rs).
fn remembered_ble_target(app: &AppHandle) -> Option<String> {
    let dir = app.path().app_data_dir().ok()?;
    ble_target::load(&dir)
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Board errors worth interrupting the user with. The rest stay in the log.
fn user_facing(message: &str) -> Option<String> {
    if message.starts_with("系统蓝牙占用") {
        return Some("键盘被系统蓝牙占用：请在系统的蓝牙设置里删除这台键盘后重试".to_string());
    }
    // Over USB the refusal comes back as "not permitted" from the HID layer;
    // over Bluetooth the SDK names the permission itself.
    if message.contains("输入监控未授权") || message.contains("not permitted") {
        return Some(format!("{INPUT_MONITORING_HINT}：在 系统设置 → 隐私与安全性 → 输入监控 里允许本应用"));
    }
    None
}

/// How the window tells this reason apart from other errors.
const INPUT_MONITORING_HINT: &str = "需要「输入监控」权限";

#[cfg(test)]
mod tests {
    use super::{split_apps, user_facing};
    use crate::holders::KeyboardApp;
    use std::collections::BTreeSet;

    fn app(pid: i32, name: &str) -> KeyboardApp {
        KeyboardApp {
            pid,
            name: name.to_string(),
        }
    }

    #[test]
    fn waits_only_for_what_was_open_when_alan_started() {
        let preexisting: BTreeSet<i32> = [10, 11].into_iter().collect();
        let open = [app(11, "ReAI Board"), app(10, "ReAI Board Light"), app(12, "ReAI V3")];
        let (waiting, later) = split_apps(&open, &preexisting);
        assert_eq!(waiting, ["ReAI Board", "ReAI Board Light"]);
        assert_eq!(later.iter().map(|app| app.name.as_str()).collect::<Vec<_>>(), ["ReAI V3"]);
    }

    #[test]
    fn a_refused_keyboard_says_which_permission_is_missing() {
        let usb = "USB 连接失败: 打开接口失败 (0xFFA0): hidapi error: hid_open_path: failed to open IOHIDDevice from mach entry: (0xE00002E2) (iokit/common) not permitted";
        let hint = user_facing(usb).expect("the person has to know what to do");
        assert!(hint.starts_with("需要「输入监控」权限"));
        assert!(user_facing("蓝牙读取失败：输入监控未授权").is_some());
        assert_eq!(user_facing("读取键位超时"), None);
    }

    #[test]
    fn nothing_to_wait_for_when_alan_was_first() {
        let open = [app(20, "ReAI Board Light")];
        let (waiting, later) = split_apps(&open, &BTreeSet::new());
        assert!(waiting.is_empty());
        assert_eq!(later.len(), 1);
    }

    #[test]
    fn a_relaunched_app_counts_as_later() {
        // Same name, new process: it opened after Alan, so Alan keeps the board.
        let preexisting: BTreeSet<i32> = [10].into_iter().collect();
        let open = [app(99, "ReAI Board Light")];
        let (waiting, later) = split_apps(&open, &preexisting);
        assert!(waiting.is_empty());
        assert_eq!(later.len(), 1);
    }
}
