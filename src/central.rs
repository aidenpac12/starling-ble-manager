use std::sync::mpsc::Sender;
use std::sync::Arc;

use btleplug::api::{Central, CentralEvent, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use futures::stream::StreamExt;
use tokio::runtime::Runtime;

use crate::events::BleEvent;

pub struct BleCentral {
    runtime: Arc<Runtime>,
    tx: Sender<BleEvent>,
}

impl BleCentral {
    pub fn new(runtime: Arc<Runtime>, tx: Sender<BleEvent>) -> Self {
        Self { runtime, tx }
    }

    pub fn start_scan(&self) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let Ok(manager) = Manager::new().await else {
                let _ = tx.send(BleEvent::Error {
                    message: "failed to initialize btleplug manager".into(),
                });
                return;
            };
            let Ok(adapters) = manager.adapters().await else {
                return;
            };
            let Some(adapter) = adapters.into_iter().next() else {
                let _ = tx.send(BleEvent::Error {
                    message: "no bluetooth adapter found".into(),
                });
                return;
            };
            if let Ok(mut events) = adapter.events().await {
                let _ = adapter.start_scan(ScanFilter::default()).await;
                while let Some(event) = events.next().await {
                    if let CentralEvent::DeviceDiscovered(id) = event {
                        if let Ok(p) = adapter.peripheral(&id).await {
                            let props = p.properties().await.ok().flatten();
                            let name = props
                                .as_ref()
                                .and_then(|pr| pr.local_name.clone())
                                .unwrap_or_default();
                            let rssi = props.as_ref().and_then(|pr| pr.rssi).unwrap_or(0);
                            let _ = tx.send(BleEvent::DeviceDiscovered {
                                id: id.to_string(),
                                name,
                                rssi,
                            });
                        }
                    }
                }
            }
        });
    }

    pub fn stop_scan(&self) {
        todo!()
    }
}