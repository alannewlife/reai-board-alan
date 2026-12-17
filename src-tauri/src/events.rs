//! What the Rust side sends to the window. Shapes mirror `src/device/types.ts`
//! on the frontend: `type` is the tag, and fields are camelCase like the
//! TypeScript they are read into.

use serde::{Deserialize, Serialize};

use crate::rules::Action;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct KeyBindingPayload {
    #[serde(rename = "keyClass")]
    pub key_class: u8,
    #[serde(rename = "keyValue")]
    pub key_value: u16,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfoPayload {
    /// "usb" or "ble".
    pub connection: &'static str,
    pub firmware_version: String,
    pub battery: u8,
    pub charging: bool,
    pub chip_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MicStatus {
    /// The driver is in, but no board audio is flowing.
    Idle,
    Streaming,
    /// Another app holds the board's microphone lease.
    Busy,
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MicState {
    pub installed: bool,
    pub status: MicStatus,
}

/// What Alan does about a keyboard that is not connected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchState {
    /// Nothing is known to look for over Bluetooth: only a USB cable brings it.
    #[default]
    UsbOnly,
    /// Looking over Bluetooth for the keyboard written down. After a minute
    /// without a connection the keyboard goes to sleep and stops advertising;
    /// pressing any of its keys wakes it.
    Bluetooth,
    /// The keyboard is bound to another computer and refuses this one. A USB
    /// cable binds it here again.
    BoundElsewhere,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum BridgeEvent {
    Connection {
        connection: Option<&'static str>,
        device_info: Option<DeviceInfoPayload>,
    },
    Bindings {
        bindings: Vec<KeyBindingPayload>,
    },
    Key {
        index: u8,
        pressed: bool,
    },
    /// Where the dial is, as the SDK names it; `None` until the keyboard has
    /// said (`dial.rs`).
    Mode {
        mode: Option<String>,
    },
    Mic {
        mic: MicState,
    },
    /// `holders` is empty once the other apps are gone.
    Conflict {
        holders: Vec<String>,
    },
    /// Told whenever what Alan does about a keyboard that is not connected changes.
    Search {
        search: SearchState,
    },
    /// Something worth knowing that is not a problem, e.g. another keyboard
    /// app opened after Alan.
    Selection { active: bool },
    Notice {
        message: String,
    },
    /// Alan pressed keys on this Mac for a rule; `error` says why it could not.
    Executed {
        action: Action,
        error: Option<String>,
    },
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads these into TypeScript objects: every field has to have
    /// the name it has there, or the window silently shows nothing.
    #[test]
    fn fields_are_camel_case_like_the_typescript() {
        let event = BridgeEvent::Connection {
            connection: Some("usb"),
            device_info: Some(DeviceInfoPayload {
                connection: "usb",
                firmware_version: "1.75".to_string(),
                battery: 97,
                charging: false,
                chip_id: "1C06EA2A".to_string(),
            }),
        };
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(
            json,
            r#"{"type":"connection","connection":"usb","deviceInfo":{"connection":"usb","firmwareVersion":"1.75","battery":97,"charging":false,"chipId":"1C06EA2A"}}"#
        );

        let event = BridgeEvent::Executed { action: Action::Shortcut { mods: 0x100, usage: 0x3a }, error: None };
        assert_eq!(serde_json::to_string(&event).unwrap(), r#"{"type":"executed","action":{"kind":"shortcut","mods":256,"usage":58},"error":null}"#);

        let event = BridgeEvent::Search { search: SearchState::Bluetooth };
        assert_eq!(serde_json::to_string(&event).unwrap(), r#"{"type":"search","search":"bluetooth"}"#);
        assert_eq!(
            serde_json::to_string(&SearchState::BoundElsewhere).unwrap(),
            r#""bound_elsewhere""#
        );

        let event = BridgeEvent::Mode { mode: Some("YOLO".to_string()) };
        assert_eq!(serde_json::to_string(&event).unwrap(), r#"{"type":"mode","mode":"YOLO"}"#);
        let event = BridgeEvent::Mode { mode: None };
        assert_eq!(serde_json::to_string(&event).unwrap(), r#"{"type":"mode","mode":null}"#);
    }
}
