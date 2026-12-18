use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use godot::classes::Node;
use godot::prelude::*;
use tokio::runtime::Runtime;
use uuid::Uuid;

use crate::central::BleCentral;
use crate::events::BleEvent;

#[derive(GodotClass)]
#[class(base=Node)]
pub struct StarlingBleCentralManager {
    base: Base<Node>,
    central: BleCentral,
    rx: Receiver<BleEvent>,
    _tx: Sender<BleEvent>,
}

#[godot_api]
impl INode for StarlingBleCentralManager {
    fn init(base: Base<Node>) -> Self {
        let runtime = Arc::new(Runtime::new().expect("failed to create tokio runtime"));
        let (tx, rx) = mpsc::channel();
        let central = BleCentral::new(runtime, tx.clone());

        Self {
            base,
            central,
            rx,
            _tx: tx,
        }
    }

    fn process(&mut self, _delta: f64) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                BleEvent::DeviceDiscovered { id, name, rssi } => {
                    self.base_mut().emit_signal(
                        "device_discovered",
                        &[
                            id.to_variant(),
                            name.to_variant(),
                            i32::from(rssi).to_variant(),
                        ],
                    );
                }
                BleEvent::Connected { id } => {
                    self.base_mut().emit_signal("connected", &[id.to_variant()]);
                }
                BleEvent::Disconnected { id } => {
                    self.base_mut()
                        .emit_signal("disconnected", &[id.to_variant()]);
                }
                BleEvent::Notification {
                    device_id,
                    char_uuid,
                    data,
                } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "notification_received",
                        &[
                            device_id.to_variant(),
                            char_uuid.to_variant(),
                            bytes.to_variant(),
                        ],
                    );
                }
                BleEvent::ReadCompleted {
                    device_id,
                    char_uuid,
                    data,
                } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "read_completed",
                        &[
                            device_id.to_variant(),
                            char_uuid.to_variant(),
                            bytes.to_variant(),
                        ],
                    );
                }
                BleEvent::Error { message } => {
                    self.base_mut()
                        .emit_signal("ble_error", &[message.to_variant()]);
                }
                _ => {}
            }
        }
    }
}

#[godot_api]
impl StarlingBleCentralManager {
    #[signal]
    fn device_discovered(id: GString, name: GString, rssi: i32);
    #[signal]
    fn connected(id: GString);
    #[signal]
    fn disconnected(id: GString);
    #[signal]
    fn notification_received(device_id: GString, char_uuid: GString, data: PackedByteArray);
    #[signal]
    fn read_completed(device_id: GString, char_uuid: GString, data: PackedByteArray);
    #[signal]
    fn ble_error(message: GString);

    #[func]
    fn start_scan(&self) {
        self.central.start_scan();
    }

    #[func]
    fn stop_scan(&self) {
        self.central.stop_scan();
    }

    #[func]
    fn connect_device(&self, device_id: GString) {
        self.central.connect(device_id.to_string());
    }

    #[func]
    fn disconnect_device(&self, device_id: GString) {
        self.central.disconnect(device_id.to_string());
    }

    #[func]
    fn read_characteristic(&self, device_id: GString, char_uuid: GString) {
        if let Ok(uuid) = Uuid::parse_str(&char_uuid.to_string()) {
            self.central
                .read_characteristic(device_id.to_string(), uuid);
        }
    }

    #[func]
    fn write_characteristic(
        &self,
        device_id: GString,
        char_uuid: GString,
        data: PackedByteArray,
        with_response: bool,
    ) {
        if let Ok(uuid) = Uuid::parse_str(&char_uuid.to_string()) {
            self.central.write_characteristic(
                device_id.to_string(),
                uuid,
                data.to_vec(),
                with_response,
            );
        }
    }

    #[func]
    fn subscribe(&self, device_id: GString, char_uuid: GString) {
        if let Ok(uuid) = Uuid::parse_str(&char_uuid.to_string()) {
            self.central.subscribe(device_id.to_string(), uuid);
        }
    }
}
