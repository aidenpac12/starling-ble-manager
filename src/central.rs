use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use btleplug::api::{
    Central, CentralEvent, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::stream::StreamExt;
use tokio::runtime::Runtime;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::error::{BleError, BleResult};
use crate::events::BleEvent;

pub struct BleCentral {
    runtime: Arc<Runtime>,
    tx: Sender<BleEvent>,
    adapter: Arc<Mutex<Option<Adapter>>>,
    peripherals: Arc<Mutex<HashMap<String, Peripheral>>>,
}

impl BleCentral {
    pub fn new(runtime: Arc<Runtime>, tx: Sender<BleEvent>) -> Self {
        Self {
            runtime,
            tx,
            adapter: Arc::new(Mutex::new(None)),
            peripherals: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn get_or_init_adapter(adapter_slot: &Arc<Mutex<Option<Adapter>>>) -> BleResult<Adapter> {
        let mut guard = adapter_slot.lock().await;
        if let Some(ref adapter) = *guard {
            return Ok(adapter.clone());
        }

        let manager = Manager::new().await?;
        let adapters = manager.adapters().await?;
        let adapter = adapters.into_iter().next().ok_or(BleError::AdapterNotFound)?;
        *guard = Some(adapter.clone());
        Ok(adapter)
    }

    async fn find_characteristic(peripheral: &Peripheral, char_uuid: Uuid) -> BleResult<Characteristic> {
        let chars = peripheral.characteristics();
        chars
            .into_iter()
            .find(|c| c.uuid == char_uuid)
            .ok_or_else(|| BleError::CharacteristicNotFound(char_uuid.to_string()))
    }

    pub fn start_scan(&self) {
        let tx = self.tx.clone();
        let adapter_slot = self.adapter.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move{
            let adapter = match Self::get_or_init_adapter(&adapter_slot).await {
                Ok(a) => a,
                Err(e) => {
                    let _ = tx.send(BleEvent::Error {
                        message: e.to_string(),
                    });
                    return;
                }
            };

            let mut events = match adapter.events().await {
                Ok(ev) => ev,
                Err(e) => {
                    let _ = tx.send(BleEvent::Error {
                        message: e.to_string(),
                    });
                    return;
                }
            };

            if let Err(e) = adapter.start_scan(ScanFilter::default()).await {
                let _ = tx.send(BleEvent::Error {
                    message: e.to_string(),
                });
                return;
            }

            while let Some(event) = events.next().await {
                match event {
                    CentralEvent::DeviceDiscovered(id) => {
                        if let Ok(p) = adapter.peripheral(&id).await {
                            let id_str = id.to_string();
                            let props = p.properties().await.ok().flatten();
                            let name = props
                                .as_ref()
                                .and_then(|pr| pr.local_name.clone())
                                .unwrap_or_default();
                            let rssi = props.as_ref().and_then(|pr| pr.rssi).unwrap_or(0);

                            peripherals.lock().await.insert(id_str.clone(), p);
                            let _ = tx.send(BleEvent::DeviceDiscovered {
                                id: id_str,
                                name,
                                rssi
                            });
                        }
                    }
                    CentralEvent::DeviceConnected(id) => {
                        let _ = tx.send(BleEvent::Connected { id: id.to_string() });
                    }
                    CentralEvent::DeviceDisconnected(id) => {
                        let _ = tx.send(BleEvent::Disconnected { id: id.to_string() });
                    }
                    _ => {}
                }
            }
        });
    }

    pub fn stop_scan(&self) {
        let tx = self.tx.clone();
        let adapter_slot = self.adapter.clone();

        self.runtime.spawn(async move {
            if let Some(ref adapter) = *adapter_slot.lock().await {
                if let Err(e) = adapter.stop_scan().await {
                    let _ = tx.send(BleEvent::Error {
                        message: e.to_string()
                    });
                }
            }
        });
    }

    pub fn connect(&self, device_id: String) {
        let tx = self.tx.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move {
            let peripheral = match peripherals.lock().await.get(&device_id).cloned() {
                Some(p) => p,
                None => {
                    let _ = tx.send(BleEvent::Error{
                        message: format!("device not found: {device_id}"),
                    });
                    return;
                }
            };

            if let Err(e) = peripheral.connect().await {
                let _ = tx.send(BleEvent::Error {
                    message: format!("connect failed: {e}"),
                });
                return;
            }

            if let Err(e) = peripheral.discover_services().await {
                let _ = tx.send(BleEvent::Error {
                    message: format!("service discovery failed: {e}"),
                });
            }
        });
    }

    pub fn disconnect(&self, device_id: String) {
        let tx = self.tx.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move {
            if let Some(p) = peripherals.lock().await.get(&device_id).cloned() {
                if let Err(e) = p.disconnect().await {
                    let _ = tx.send(BleEvent::Error {
                        message: format!("disconnect failed: {e}"),
                    });
                }
            }
        });
    }

    pub fn read_characteristic(&self, device_id: String, char_uuid: Uuid) {
        let tx = self.tx.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move {
            let Some(p) = peripherals.lock().await.get(&device_id).cloned() else {
                let _ = tx.send(BleEvent::Error { message: format!("device not found: {device_id}") });
                return;
            };

            match Self::find_characteristic(&p, char_uuid).await {
                Ok(ch) => match p.read(&ch).await {
                    Ok(data) => {
                        let _ = tx.send(BleEvent::ReadCompleted {
                            device_id,
                            char_uuid: char_uuid.to_string(),
                            data,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(BleEvent::Error {
                            message: format!("read failed: {e}"),
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(BleEvent::Error {
                        message: e.to_string(),
                    });
                }
            };
        });
    }

    pub fn write_characteristic(
        &self,
        device_id: String,
        char_uuid: Uuid,
        data: Vec<u8>,
        with_response: bool,
    ) {
        let tx = self.tx.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move {
            let Some(p) = peripherals.lock().await.get(&device_id).cloned() else {
                let _ = tx.send(BleEvent::Error {
                    message: format!("device not found: {device_id}"),
                });
                return;
            };

            let write_type = if with_response {
                WriteType::WithResponse
            } else {
                WriteType::WithoutResponse
            };

            match Self::find_characteristic(&p, char_uuid).await {
                Ok(ch) => {
                    if let Err(e) = p.write(&ch, &data, write_type).await {
                        let _ = tx.send(BleEvent::Error {
                            message: format!("write failed: {e}"),
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(BleEvent::Error {
                        message: e.to_string(),
                    });
                }
            }
        });
    }

    pub fn subscribe(&self, device_id: String, char_uuid: Uuid) {
        let tx = self.tx.clone();
        let peripherals = self.peripherals.clone();

        self.runtime.spawn(async move {
            let Some(p) = peripherals.lock().await.get(&device_id).cloned() else {
                let _ = tx.send(BleEvent::Error {
                    message: format!("device not found: {device_id}"),
                });
                return;
            };

            let ch = match Self::find_characteristic(&p, char_uuid).await {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(BleEvent::Error { message: e.to_string() });
                    return;
                }
            };

            if let Err(e) = p.subscribe(&ch).await {
                let _ = tx.send(BleEvent::Error { message: format!("subscribe failed: {e}") });
                return;
            }

            let mut stream = match p.notifications().await {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(BleEvent::Error {
                        message: format!("notification stream failed: {e}"),
                    });
                    return;
                }
            };

            while let Some(notif) = stream.next().await {
                let _ = tx.send(BleEvent::Notification {
                    device_id: device_id.clone(),
                    char_uuid: notif.uuid.to_string(),
                    data: notif.value,
                });
            }
        });
    }
}