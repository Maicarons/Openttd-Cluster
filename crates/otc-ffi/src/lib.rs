//! C ABI for linking into OpenTTD.

use otc_constants::OTC_NETWORK_REVISION;
#[cfg(feature = "native-jgrpp")]
use otc_engine::SimulationBackend;
use otc_engine::{EngineConfig, OtcEngine};
use otc_game_server::{GameEvent, GameEventKind};
use parking_lot::Mutex;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::OnceLock;

static ENGINE: Mutex<Option<OtcEngine>> = Mutex::new(None);
static VERSION: OnceLock<CString> = OnceLock::new();
static LAST_PROM: Mutex<Option<CString>> = Mutex::new(None);
static CLUSTER_SEED: Mutex<Option<String>> = Mutex::new(None);

/// Set the cluster seed address (e.g. "127.0.0.1:7900") before calling
/// `otc_server_init_ex` with cluster enabled. Pass null to clear.
#[no_mangle]
pub extern "C" fn otc_server_set_cluster_seed(seed: *const c_char) {
    if seed.is_null() {
        *CLUSTER_SEED.lock() = None;
    } else {
        let s = unsafe { CStr::from_ptr(seed) }
            .to_string_lossy()
            .into_owned();
        *CLUSTER_SEED.lock() = if s.is_empty() { None } else { Some(s) };
    }
}

// ---------------------------------------------------------------------------
// Event callback registration — called by C++ to receive join/leave events
// ---------------------------------------------------------------------------

/// Callback type for client join: (client_id, name, company).
type OnClientJoinFn = extern "C" fn(u32, *const c_char, u8);
/// Callback type for client leave: (client_id).
type OnClientLeaveFn = extern "C" fn(u32);

#[derive(Clone)]
struct PollCallbacks {
    on_client_join: Option<OnClientJoinFn>,
    on_client_leave: Option<OnClientLeaveFn>,
}

static CALLBACKS: Mutex<Option<PollCallbacks>> = Mutex::new(None);

#[no_mangle]
pub extern "C" fn otc_server_set_callbacks(
    on_client_join: Option<OnClientJoinFn>,
    on_client_leave: Option<OnClientLeaveFn>,
) {
    *CALLBACKS.lock() = Some(PollCallbacks {
        on_client_join,
        on_client_leave,
    });
}

fn version_cstr() -> &'static CStr {
    VERSION
        .get_or_init(|| CString::new(OTC_NETWORK_REVISION).unwrap())
        .as_c_str()
}

#[no_mangle]
pub extern "C" fn otc_init_logging(level: *const c_char) {
    let lvl = unsafe {
        if level.is_null() {
            "info".to_string()
        } else {
            CStr::from_ptr(level).to_string_lossy().into_owned()
        }
    };
    let _ = tracing_subscriber::fmt().with_env_filter(lvl).try_init();
}

#[no_mangle]
pub extern "C" fn otc_server_init(
    game_port: u16,
    admin_port: u16,
    server_name: *const c_char,
    mock_join: u8,
) -> i32 {
    let name = unsafe {
        if server_name.is_null() {
            "OpenTTD Cluster".into()
        } else {
            CStr::from_ptr(server_name).to_string_lossy().into_owned()
        }
    };
    let mut cfg = EngineConfig::default();
    cfg.game_port = game_port;
    cfg.admin_port = admin_port;
    cfg.server_name = name;
    cfg.mock_join = mock_join != 0;
    cfg.metrics_port = None;
    cfg.auto_frame_hz = None;
    #[cfg(feature = "native-jgrpp")]
    {
        cfg.simulation_backend = SimulationBackend::NativeJgrpp;
    }
    match OtcEngine::start(cfg) {
        Ok(eng) => {
            *ENGINE.lock() = Some(eng);
            0
        }
        Err(e) => {
            tracing::error!(error = %e, "otc_server_init failed");
            -1
        }
    }
}

/// Extended init: metrics_port=0 disables; snapshot_dir may be null.
#[no_mangle]
pub extern "C" fn otc_server_init_ex(
    game_port: u16,
    admin_port: u16,
    server_name: *const c_char,
    mock_join: u8,
    metrics_port: u16,
    enable_cluster: u8,
    cluster_port: u16,
    snapshot_dir: *const c_char,
) -> i32 {
    let name = unsafe {
        if server_name.is_null() {
            "OpenTTD Cluster".into()
        } else {
            CStr::from_ptr(server_name).to_string_lossy().into_owned()
        }
    };
    let mut cfg = EngineConfig::default();
    cfg.game_port = game_port;
    cfg.admin_port = admin_port;
    cfg.server_name = name;
    cfg.mock_join = mock_join != 0;
    cfg.metrics_port = if metrics_port == 0 {
        None
    } else {
        Some(metrics_port)
    };
    cfg.enable_cluster = enable_cluster != 0;
    cfg.cluster_port = cluster_port;
    cfg.auto_frame_hz = None;
    cfg.cluster_seed = CLUSTER_SEED.lock().clone();

    // Optional bind address override (e.g. "127.0.0.2" for same-machine
    // multi-node testing). Defaults to "0.0.0.0" when unset.
    if let Ok(addr) = std::env::var("OTC_BIND_ADDR") {
        if !addr.is_empty() {
            cfg.bind_addr = addr;
        }
    }
    // Optional web console port override (default 9180). Set to 0 to disable.
    if let Ok(wp) = std::env::var("OTC_WEB_PORT") {
        match wp.parse::<u16>() {
            Ok(0) => cfg.web_port = None,
            Ok(p) => cfg.web_port = Some(p),
            Err(_) => {}
        }
    }

    #[cfg(feature = "native-jgrpp")]
    {
        cfg.simulation_backend = SimulationBackend::NativeJgrpp;
    }
    if !snapshot_dir.is_null() {
        let p = unsafe { CStr::from_ptr(snapshot_dir) }
            .to_string_lossy()
            .into_owned();
        if !p.is_empty() {
            cfg.snapshot_dir = Some(std::path::PathBuf::from(p));
        }
    }
    match OtcEngine::start(cfg) {
        Ok(eng) => {
            *ENGINE.lock() = Some(eng);
            0
        }
        Err(e) => {
            tracing::error!(error = %e, "otc_server_init_ex failed");
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn otc_server_on_frame() -> u32 {
    ENGINE.lock().as_ref().map(|e| e.on_frame()).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn otc_server_poll() {
    let cbs = CALLBACKS.lock().clone();
    let Some(cbs) = cbs else {
        // No callbacks registered — just drain and discard events.
        if let Some(eng) = ENGINE.lock().as_ref() {
            let _ = eng.drain_events();
        }
        return;
    };

    let events: Vec<GameEvent> = ENGINE
        .lock()
        .as_ref()
        .map(|e| e.drain_events())
        .unwrap_or_default();

    for ev in &events {
        match ev.kind {
            GameEventKind::ClientJoined | GameEventKind::ClientKicked => {
                if let Some(cb) = cbs.on_client_join {
                    let name = CString::new(ev.name.as_deref().unwrap_or("")).unwrap_or_default();
                    cb(ev.client_id, name.as_ptr(), ev.company.unwrap_or(255));
                }
            }
            GameEventKind::ClientLeft | GameEventKind::ClientBanned => {
                if let Some(cb) = cbs.on_client_leave {
                    cb(ev.client_id);
                }
            }
            GameEventKind::ChatBroadcast => {
                // Logged via metrics; no C++ callback needed.
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Admin action FFI — broadcast / kick / ban
// ---------------------------------------------------------------------------

/// Broadcast a chat message to all connected game clients.
/// Returns the number of clients the message was delivered to.
#[no_mangle]
pub extern "C" fn otc_server_broadcast(message: *const c_char) -> u32 {
    let msg = if message.is_null() {
        return 0;
    } else {
        unsafe { CStr::from_ptr(message) }
            .to_string_lossy()
            .into_owned()
    };
    ENGINE
        .lock()
        .as_ref()
        .map(|e| e.broadcast_chat(&msg) as u32)
        .unwrap_or(0)
}

/// Kick a client by ID. Returns 1 if found, 0 if not.
#[no_mangle]
pub extern "C" fn otc_server_kick(client_id: u32) -> i32 {
    ENGINE
        .lock()
        .as_ref()
        .map(|e| if e.kick_client(client_id) { 1 } else { 0 })
        .unwrap_or(-1)
}

/// Ban a client by ID. Returns 1 if found, 0 if not.
#[no_mangle]
pub extern "C" fn otc_server_ban(client_id: u32) -> i32 {
    ENGINE
        .lock()
        .as_ref()
        .map(|e| if e.ban_client(client_id) { 1 } else { 0 })
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn otc_server_active_clients() -> u32 {
    ENGINE
        .lock()
        .as_ref()
        .map(|e| e.active_clients())
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn otc_server_frame() -> u32 {
    ENGINE.lock().as_ref().map(|e| e.frame()).unwrap_or(0)
}

/// Returns pointer valid until next metrics call or shutdown. Do not free.
#[no_mangle]
pub extern "C" fn otc_server_metrics_prometheus() -> *const c_char {
    let text = ENGINE
        .lock()
        .as_ref()
        .map(|e| e.prometheus_text())
        .unwrap_or_else(|| String::from("# no engine\n"));
    match CString::new(text) {
        Ok(c) => {
            let ptr = c.as_ptr();
            *LAST_PROM.lock() = Some(c);
            ptr
        }
        Err(_) => std::ptr::null(),
    }
}

#[no_mangle]
pub extern "C" fn otc_server_snapshot_now() -> i32 {
    match ENGINE.lock().as_ref() {
        Some(e) => match e.take_snapshot_now(Some("ffi".into())) {
            Ok(Some(_)) => 0,
            Ok(None) => 1, // no store configured
            Err(_) => -1,
        },
        None => -2,
    }
}

#[no_mangle]
pub extern "C" fn otc_server_shutdown() {
    if let Some(eng) = ENGINE.lock().take() {
        eng.shutdown();
    }
}

#[no_mangle]
pub extern "C" fn otc_version() -> *const c_char {
    version_cstr().as_ptr()
}
