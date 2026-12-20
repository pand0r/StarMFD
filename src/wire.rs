//! What the desktop app and the web client (iPad) send each other over the WebSocket.

use crate::proto::v1::{TelemetryStreamResponse, TriggerableAction};

/// Connection status of the desktop app to the game, as `Update::status`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web client treats every unknown code as disconnected
pub const DISCONNECTED: u32 = 0;
pub const CONNECTING: u32 = 1;
pub const CONNECTED: u32 = 2;
pub const STALE: u32 = 3;
pub const UNAUTHENTICATED: u32 = 4;

/// Desktop → web client: everything the MFD shows, sent with every new frame.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Update {
    #[prost(message, optional, tag = "1")]
    pub frame: Option<TelemetryStreamResponse>,
    /// shortcut: the allowlist (~2 KB) rides along with every frame; send it on change if bandwidth matters.
    #[prost(message, repeated, tag = "2")]
    pub actions: Vec<TriggerableAction>,
    #[prost(uint32, tag = "3")]
    pub status: u32,
    /// Last connection error, for `DISCONNECTED`.
    #[prost(string, tag = "4")]
    pub error: String,
    #[prost(bool, tag = "5")]
    pub died: bool,
    #[prost(bool, tag = "6")]
    pub demo: bool,
    /// Index into `Scenario::ALL`.
    #[prost(uint32, tag = "7")]
    pub scenario: u32,
    #[prost(string, tag = "8")]
    pub manufacturer: String,
    /// Outcome of an action this client triggered.
    #[prost(string, optional, tag = "9")]
    pub result: Option<String>,
    /// The player is down and not dead yet; counted on the desktop from every frame.
    #[prost(bool, tag = "10")]
    pub downed: bool,
}

/// Web client → desktop.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Command {
    #[prost(string, optional, tag = "1")]
    pub action: Option<String>,
    #[prost(uint32, optional, tag = "2")]
    pub hold_ms: Option<u32>,
    #[prost(bool, optional, tag = "3")]
    pub demo: Option<bool>,
    /// Index into `Scenario::ALL`.
    #[prost(uint32, optional, tag = "4")]
    pub scenario: Option<u32>,
    #[prost(string, optional, tag = "5")]
    pub manufacturer: Option<String>,
}
