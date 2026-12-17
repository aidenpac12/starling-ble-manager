use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use godot::classes::Node;
use godot::prelude::*;
use tokio::runtime::Runtime;
use uuid::Uuid;

use crate::central::BleCentral;
use crate::central::BleEvent;
use crate::events::BleEvent;
use crate::peripheral::{create_peripheral, BlePeripheral, CharDef, ServiceDef};

#[derive(GodotClass)]
#[class(base=Node)]
pub struct BleManager {
    base: Base<Node>,
    runtime: Arc<Runtime>,
    central: BleCentral,
    peripheral: Box<dyn BlePeripheral>,
    rx: Receiver<BleEvent>,
    _tx: Sender<BleEvent>,
}

#[godot_api]
impl INode for BleManager {
    fn init(base: Base<Node>) -> Self {
        let runtime = Arc::new(
            Runtime::new().expect("failed to create tokio runtime"),
        );
        let (tx, rx) = mpsc::channel();

        let central = BleCentral::new(runtime.clone(), tx.clone());
        let peripheral = create_peripheral(runtime.clone(), tx.clone());

        Self {
            base,
            runtime,
            central,
            peripheral,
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
                        &[id.to_variant(), name.to_variant(), rssi.to_variant()],
                    );
                }
                BleEvent::Connected { id } => {
                    self.base_mut().emit_signal("connected", &[id.to_variant()]);
                }
                BleEvent::Disconnected { id } => {
                    self.base_mut().emit_signal("disconnected", &[id.to_variant()]);
                }
                BleEvent::Notification { device_id, char_uuid, data } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "notification_received",
                        &[device_id.to_variant(), char_uuid.to_variant(), bytes.to_variant()],
                    );
                }

                BleEvent::AdvertisingStarted => {
                    self.base_mut().emit_signal("advertising_started", &[]);
                }
                BleEvent::WriteRequested { central_id, char_uuid, data } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "write_requested",
                        &[central_id.to_variant(), char_uuid.to_variant(), data.to_variant()],
                    );
                }
                BleEvent::ReadRequested { central_id, char_uuid, request_id } => {
                    self.base_mut().emit_signal(
                        "read_requested",
                        &[
                            central_id.to_variant(),
                            char_uuid.to_variant(),
                            (request_id as i64).to_variant(),
                        ],
                    );
                }
                BleEvent::SubscriptionChanged { central_id, char_uuid, subscribed } => {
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
                    self.base_mut().emit_signal("ble_error", &[message.to_variant()]);
                }
            }
        }
    }
}

#[godot_api]
impl BleManager {
    
}