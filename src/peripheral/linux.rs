use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use bluer::adv::{Advertisement, AdvertisementHandle};
use bluer::gatt::local::{
    Application, ApplicationHandle, Characteristic, CharacteristicNotify,
    CharacteristicNotifyMethod, CharacteristicNotifier, CharacteristicRead,
    CharacteristicWrite, CharacteristicWriteMethod, Service,
};
use futures::FutureExt;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::error::{BleError, BleResult};
use crate::events::BleEvent;
use crate::peripheral::{BlePeripheral, ServiceDef};

pub struct LinuxPeripheral {
    runtime: Arc<Runtime>,
    tx: Sender<BleEvent>,
    services: Mutex<Vec<ServiceDef>>,
    app_handle: Mutex<Option<ApplicationHandle>>,
    adv_handle: Mutex<Option<AdvertisementHandle>>,
    notifiers: Arc<Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<CharacteristicNotifier>>>>>,
    pending_reads: Arc<Mutex<HashMap<u64, oneshot::Sender<Vec<u8>>>>>,
    next_request_id: Arc<AtomicU64>,
}

impl LinuxPeripheral {
    pub fn new(runtime: Arc<Runtime>, tx: Sender<BleEvent>) -> Self {
        Self {
            runtime,
            tx,
            services: Mutex::new(Vec::new()),
            app_handle: Mutex::new(None),
            adv_handle: Mutex::new(None),
            notifiers: Arc::new(Mutex::new(HashMap::new())),
            pending_reads: Arc::new(Mutex::new(HashMap::new())),
            next_request_id: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl BlePeripheral for LinuxPeripheral {
    fn add_service(&self, service: ServiceDef) -> BleResult<()> {
        self.services.lock()?.push(service);
        Ok(())
    }

    fn start_advertising(&self, local_name: &str, service_uuids: &[Uuid]) -> BleResult<()> {
        let local_name = local_name.to_string();
        let service_uuids = service_uuids.to_vec();
        let services = self.services.lock()?.clone();
        let tx = self.tx.clone();
        let notifiers = self.notifiers.clone();
        let pending_reads = self.pending_reads.clone();
        let next_id = self.next_request_id.clone();

        let (app_handle, adv_handle) = self.runtime.block_on(async move {
            let session = bluer::Session::new()
                .await
                .map_err(|e| BleError::Platform(format!("bluez session failed: {e}")))?;
            let adapter = session
                .default_adapter()
                .await
                .map_err(|e| BleError::Platform(format!("bluez adapter failed: {e}")))?;
            adapter
                .set_powered(true)
                .await
                .map_err(|e| BleError::Platform(format!("failed to power adapter: {e}")))?;

            let mut bluer_services = Vec::new();
            for svc in services {
                let mut bluer_chars = Vec::new();
                for ch in svc.characteristics {
                    let ch_uuid = ch.uuid;

                    let read = if ch.readable {
                        let tx_r = tx.clone();
                        let pending_r = pending_reads.clone();
                        let id_gen = next_id.clone();
                        Some(CharacteristicRead {
                            read: true,
                            fun: Box::new(move |req| {
                                let tx_r = tx_r.clone();
                                let pending_r = pending_r.clone();
                                let id_gen = id_gen.clone();
                                let central_id = req.device_address.to_string();

                                async move {
                                    let id = id_gen.fetch_add(1, Ordering::Relaxed);
                                    let (resp_tx, resp_rx) = oneshot::channel();
                                    if let Ok(mut map) = pending_r.lock() {
                                        map.insert(id, resp_tx);
                                    }
                                    let _ = tx_r.send(BleEvent::ReadRequested {
                                        central_id,
                                        char_uuid: ch_uuid.to_string(),
                                        request_id: id,
                                    });
                                    resp_rx
                                        .await
                                        .map_err(|_| bluer::gatt::local::ReqError::Failed)
                                }
                                .boxed()
                            }),
                            ..Default::default()
                        })
                    } else {
                        None
                    };

                    let write = if ch.writable {
                        let tx_w = tx.clone();
                        Some(CharacteristicWrite {
                            write: true,
                            write_without_response: true,
                            method: CharacteristicWriteMethod::Fun(Box::new(move |data, req| {
                                let tx_w = tx_w.clone();
                                let central_id = req.device_address.to_string();
                                async move {
                                    let _ = tx_w.send(BleEvent::WriteRequested {
                                        central_id,
                                        char_uuid: ch_uuid.to_string(),
                                        data,
                                    });
                                    Ok(())
                                }
                                .boxed()
                            })),
                            ..Default::default()
                        })
                    } else {
                        None
                    };

                    let notify = if ch.notifiable {
                        let tx_n = tx.clone();
                        let notifiers_n = notifiers.clone();
                        Some(CharacteristicNotify {
                            notify: true,
                            method: CharacteristicNotifyMethod::Fun(Box::new(move |notifier| {
                                let tx_n = tx_n.clone();
                                let notifiers_n = notifiers_n.clone();
                                async move {
                                    if let Ok(mut map) = notifiers_n.lock() {
                                        map.insert(
                                            ch_uuid,
                                            Arc::new(tokio::sync::Mutex::new(notifier)),
                                        );
                                    }
                                    let _ = tx_n.send(BleEvent::SubscriptionChanged {
                                        central_id: String::new(),
                                        char_uuid: ch_uuid.to_string(),
                                        subscribed: true
                                    });
                                }
                                .boxed()
                            })),
                            ..Default::default()
                        })
                    } else {
                        None
                    };

                    bluer_chars.push(Characteristic {
                        uuid: ch_uuid,
                        read,
                        write,
                        notify,
                        ..Default::default()
                    });
                }

                bluer_services.push(Service {
                    uuid: svc.uuid,
                    primary: true,
                    characteristics: bluer_chars,
                    ..Default::default()
                });
            }

            let app = Application {
                services: bluer_services,
                ..Default::default()
            };
            let app_handle = adapter
                .serve_gatt_application(app)
                .await
                .map_err(|e| BleError::Platform(format!("failed to server GATT application: {e}")))?;

            let adv = Advertisement {
                advertisement_type: bluer::adv::Type::Peripheral,
                service_uuids: service_uuids.into_iter().collect(),
                local_name: Some(local_name),
                discoverable: Some(true),
                ..Default::default()
            };
            let adv_handle = adapter
                .advertise(adv)
                .await
                .map_err(|e| BleError::Platform(format!("advertise failed: {e}")))?;

            Ok::<_, BleError>((app_handle, adv_handle))
        })?;

        *self.app_handle.lock()? = Some(app_handle);
        *self.adv_handle.lock()? = Some(adv_handle);
        let _ = self.tx.send(BleEvent::AdvertisingStarted);
        Ok(())
    }

    fn stop_advertising(&self) -> BleResult<()> {
        *self.adv_handle.lock()? = None;
        *self.app_handle.lock()? = None;
        self.notifiers.lock()?.clear();
        Ok(())
    }

    fn notify(&self, char_uuid: Uuid, data: &[u8]) -> BleResult<()> {
        let data = data.to_vec();
        if let Some(notifier) = self.notifiers.lock()?.get(&char_uuid).cloned() {
            self.runtime.spawn(async move {
                let _ = notifier.lock().await.notify(data).await;
            });
        }
        Ok(())
    }

    fn respond_to_read(&self, request_id: u64, data: &[u8]) -> BleResult<()> {
        let resp_tx = self
            .pending_reads
            .lock()?
            .remove(&request_id)
            .ok_or(BleError::RequestNotFound(request_id))?;

        resp_tx
            .send(data.to_vec())
            .map_err(|_| BleError::Platform("read requester dropped before response".into()))?;
        Ok(())
    }
}