use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use godot::classes::Node;
use godot::prelude::*;
use tokio::runtime::Runtime;
use uuid::Uuid;

use crate::events::BleEvent;
use crate::peripheral::{create_peripheral, BlePeripheral, CharDef, ServiceDef};

#[derive(GodotClass)]
#[class(base=Node)]
pub struct StarlingBlePeripheralManager {
    base: Base<Node>,
    peripheral: Box<dyn BlePeripheral>,
    rx: Receiver<BleEvent>,
    _tx: Sender<BleEvent>,
}

#[godot_api]
impl INode for StarlingBlePeripheralManager {
    fn init(base: Base<Node>) -> Self {
        let runtime = Arc::new(Runtime::new().expect("failed to create tokio runtime"));
        let (tx, rx) = mpsc::channel();
        let peripheral = create_peripheral(runtime, tx.clone());

        Self {
            base,
            peripheral,
            rx,
            _tx: tx,
        }
    }

    fn process(&mut self, _delta: f64) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                BleEvent::AdvertisingStarted => {
                    self.base_mut().emit_signal("advertising_started", &[]);
                }
                BleEvent::WriteRequested {
                    central_id,
                    char_uuid,
                    data,
                } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "write_requested",
                        &[
                            central_id.to_variant(),
                            char_uuid.to_variant(),
                            bytes.to_variant(),
                        ],
                    );
                }
                BleEvent::ReadRequested {
                    central_id,
                    char_uuid,
                    request_id,
                } => {
                    self.base_mut().emit_signal(
                        "read_requested",
                        &[
                            central_id.to_variant(),
                            char_uuid.to_variant(),
                            (request_id as i64).to_variant(),
                        ],
                    );
                }
                BleEvent::SubscriptionChanged {
                    central_id,
                    char_uuid,
                    subscribed,
                } => {
                    self.base_mut().emit_signal(
                        "subscription_changed",
                        &[
                            central_id.to_variant(),
                            char_uuid.to_variant(),
                            subscribed.to_variant(),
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
impl StarlingBlePeripheralManager {
    #[signal]
    fn advertising_started();
    #[signal]
    fn write_requested(central_id: GString, char_uuid: GString, data: PackedByteArray);
    #[signal]
    fn read_requested(central_id: GString, char_uuid: GString, request_id: i64);
    #[signal]
    fn subscription_changed(central_id: GString, char_uuid: GString, subscribed: bool);
    #[signal]
    fn ble_error(message: GString);

    #[func]
    fn add_simple_service(&self, service_uuid: GString, char_uuid: GString) {
        let Ok(svc) = Uuid::parse_str(&service_uuid.to_string()) else {
            return;
        };
        let Ok(ch) = Uuid::parse_str(&char_uuid.to_string()) else {
            return;
        };
        let def = ServiceDef {
            uuid: svc,
            characteristics: vec![CharDef {
                uuid: ch,
                readable: true,
                writable: true,
                notifiable: true,
            }],
        };
        if let Err(e) = self.peripheral.add_service(def) {
            godot_error!("BLE add service failed: {e}");
        }
    }

    #[func]
    fn start_advertising(&self, local_name: GString, service_uuids: PackedStringArray) {
        let uuids: Vec<Uuid> = service_uuids
            .as_slice()
            .iter()
            .filter_map(|s| Uuid::parse_str(&s.to_string()).ok())
            .collect();
        if let Err(e) = self
            .peripheral
            .start_advertising(&local_name.to_string(), &uuids)
        {
            godot_error!("BLE start advertising failed: {e}");
        }
    }

    #[func]
    fn stop_advertising(&self) {
        let _ = self.peripheral.stop_advertising();
    }

    #[func]
    fn notify(&self, char_uuid: GString, data: PackedByteArray) {
        if let Ok(ch) = Uuid::parse_str(&char_uuid.to_string()) {
            let _ = self.peripheral.notify(ch, data.as_slice());
        }
    }

    #[func]
    fn respond_to_read(&self, request_id: i64, data: PackedByteArray) {
        let _ = self
            .peripheral
            .respond_to_read(request_id as u64, data.as_slice());
    }
}
