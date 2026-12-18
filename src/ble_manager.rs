use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use godot::classes::Node;
use godot::prelude::*;
use tokio::runtime::Runtime;
use uuid::Uuid;

use crate::central::{BleCentral};
use crate::events::BleEvent;
use crate::peripheral::{create_peripheral, BlePeripheral, CharDef, ServiceDef};

#[derive(GodotClass)]
#[class(base=Node)]
pub struct StarlingBleManager {
    base: Base<Node>,
    runtime: Arc<Runtime>,
    central: BleCentral,
    peripheral: Box<dyn BlePeripheral>,
    rx: Receiver<BleEvent>,
    _tx: Sender<BleEvent>,
}

#[godot_api]
impl INode for StarlingBleManager {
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
                BleEvent::ReadCompleted { device_id, char_uuid, data } => {
                    let bytes = PackedByteArray::from(data.as_slice());
                    self.base_mut().emit_signal(
                        "read_completed",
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
                        &[central_id.to_variant(), char_uuid.to_variant(), bytes.to_variant()],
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
impl StarlingBleManager {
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
            self.central.read_characteristic(device_id.to_string(), uuid);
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
            self.central
                .write_characteristic(device_id.to_string(), uuid, data.to_vec(), with_response);
        }
    }

    #[func]
    fn subscribe(&self, device_id: GString, char_uuid: GString) {
        if let Ok(uuid) = Uuid::parse_str(&char_uuid.to_string()) {
            self.central.subscribe(device_id.to_string(), uuid);
        }
    }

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
        if let Err(e) = self.peripheral.start_advertising(&local_name.to_string(), &uuids) {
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
        let _ = self.peripheral.respond_to_read(request_id as u64, data.as_slice());
    }
}