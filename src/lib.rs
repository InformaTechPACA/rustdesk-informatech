#[cfg(any(test, not(target_os = "linux")))]
mod audio_resampler;
mod keyboard;
/// cbindgen:ignore
pub mod platform;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use platform::{
    clip_cursor, get_cursor, get_cursor_data, get_cursor_pos, get_focused_display,
    set_cursor_pos, start_os_service,
};
/// InformaTech (A12): the service rotates its permanent password after each session. Compiled everywhere (its
/// decisions are tested on any host); everything that touches Windows in it is `cfg(windows)`.
pub mod informatech_rotation;
/// InformaTech (S-076 C): the service logs every authorized incoming connection for the client's Hub. Compiled
/// everywhere (its file format is tested on any host); it only runs in the Windows service.
mod informatech_journal;
/// InformaTech (C1): what a login and an open connection get from the server's `/v1/acces/valide` answer. Pure
/// decisions, compiled and tested on any host.
mod informatech_acces;
/// InformaTech (C1 P4): « Couper l'accès » from the engine's own stop window: the service cuts the access on this PC
/// (new password, connections closed, the access forgotten), then tells the server. Compiled everywhere (its rules
/// are tested on any host); it only runs in the Windows service.
mod informatech_coupure;
/// InformaTech (S-098b): the service publishes whether the technician can copy from this PC's clipboard, for the
/// client's Hub pill. Compiled everywhere (its rule is tested on any host); it only writes in the Windows service.
mod informatech_presse_papiers;
/// InformaTech (C1, R6, R20): the request window only in a `--cm` the service started, in the active session; its
/// pipe checked before anything is read. Compiled everywhere (its checks are tested on any host).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod informatech_cm;
#[cfg(not(any(target_os = "ios")))]
/// cbindgen:ignore
mod server;
#[cfg(not(any(target_os = "ios")))]
pub use self::server::*;
mod client;
mod lan;
#[cfg(not(any(target_os = "ios")))]
mod rendezvous_mediator;
#[cfg(not(any(target_os = "ios")))]
pub use self::rendezvous_mediator::*;
/// cbindgen:ignore
pub mod common;
#[cfg(not(any(target_os = "ios")))]
pub mod ipc;
#[cfg(not(any(
    target_os = "android",
    target_os = "ios",
    feature = "flutter"
)))]
pub mod ui;
mod version;
pub use version::*;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
mod bridge_generated;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
pub mod flutter;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
pub mod flutter_ffi;
use common::*;
mod auth_2fa;
#[cfg(not(target_os = "ios"))]
mod clipboard;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod core_main;
mod custom_server;
mod lang;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod port_forward;
mod port_forward_mux;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod tray;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod whiteboard;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod updater;

mod ui_cm_interface;
mod ui_interface;
mod ui_session_interface;

mod hbbs_http;

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub mod clipboard_file;

pub mod privacy_mode;

#[cfg(windows)]
pub mod virtual_display_manager;

mod kcp_stream;
