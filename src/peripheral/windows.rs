use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use futures::future::pending;
use tokio::runtime::Runtime;
use uuid::Uuid;
use windows::core::GUID;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicProperties, GattLocalCharacteristic, GattLocalCharacteristicParameters,
    GattProtectionLevel, GattReadRequest, GattServiceProvider,
    GattServiceProviderAdvertisingParameters, GattWriteRequestedEventArgs,
    GattReadRequestedEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

use crate::events::BleEvent;
use crate::peripheral::{BlePeripheral, ServiceDef};

fn to_guid(u: Uuid) -> GUID {
    GUID::from_u128(u.as_u128())
}

fn from_guid(g: GUID) -> Uuid {
    Uuid::from_u128(g.to_u128())
}

pub struct WindowsPeripheral {
    _runtime: Arc<Runtime>,
    tx: Sender<BleEvent>,
    providers: Mutex<Vec<GattServiceProvider>>,
    characteristics: Mutex<HashMap<Uuid, GattLocalCharacteristic>>,
    pending_reads: Arc<Mutex<HashMap<u64, GattReadRequest>>>,
    next_request_id: Arc<AtomicU64>,
}

impl WindowsPeripheral {
    pub fn new(runtime: Arc<Runtime>, tx: Sender<BleEvent>) -> Self {
        Self {
            _runtime: runtime,
            tx,
            providers: Mutex::new(Vec::new()),
            characteristics: Mutex::new(HashMap::new()),
            pending_reads: Arc::new(Mutex::new(HashMap::new())),
            next_request_id: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl BlePeripheral for WindowsPeripheral {
    fn add_service(&self, service: ServiceDef) -> Result<(), String> {
        let result = GattServiceProvider::CreateAsync(to_guid(service.uuid))
            .map_err(|e| format!("create async failed: {e}"))?
            .join()
            .map_err(|e| format!("create async wait failed: {e}"))?;

        let provider = result
            .ServiceProvider()
            .map_err(|e| format!("service provider failed: {e}"))?;
        let local_service = provider
            .Service()
            .map_err(|e| format!("service failed: {e}"))?;

        for ch_def in service.characteristics {
            let mut props = GattCharacteristicProperties::None;
            if ch_def.readable {
                props |= GattCharacteristicProperties::Read;
            }
            if ch_def.writable {
                props |= GattCharacteristicProperties::Write
                    | GattCharacteristicProperties::WriteWithoutResponse;
            }
            if ch_def.notifiable {
                props |= GattCharacteristicProperties::Notify;
            }

            let params = GattLocalCharacteristicParameters::new()
                .map_err(|e| format!("params new failed: {e}"))?;
            params
                .SetCharacteristicProperties(props)
                .map_err(|e| format!("set properties failed: {e}"))?;
            params
                .SetReadProtectionLevel(GattProtectionLevel::Plain)
                .map_err(|e| format!("set read protection level failed: {e}"))?;
            params
                .SetWriteProtectionLevel(GattProtectionLevel::Plain)
                .map_err(|e| format!("set write protection level failed: {e}"))?;

            let ch_result = local_service
                .CreateCharacteristicAsync(to_guid(ch_def.uuid), &params)
                .map_err(|e| format!("create characteristic failed: {e}"))?
                .join()
                .map_err(|e| format!("create characteristic wait failed: {e}"))?;

            let local_ch = ch_result
                .Characteristic()
                .map_err(|e| format!("characteristic failed: {e}"))?;

            let tx_read = self.tx.clone();
            let pending_reads = self.pending_reads.clone();
            let next_id = self.next_request_id.clone();
            let ch_uuid = ch_def.uuid;

            local_ch
                .ReadRequested(&TypedEventHandler::<
                    GattLocalCharacteristic,
                    GattReadRequestedEventArgs,
                >::new(move |_sender, args| {
                    if let Some(args) = args.as_ref() {
                        let deferral = args.GetDeferral()?;
                        if let Ok(req) = args.GetRequestAsync()?.join() {
                            let id = next_id.fetch_add(1, Ordering::Relaxed);
                            let central_id = args
                                .Session()
                                .and_then(|s| s.DeviceId())
                                .and_then(|d| d.Id())
                                .map(|s| s.to_string_lossy())
                                .unwrap_or_default();

                            if let Ok(mut map) = pending_reads.lock() {
                                map.insert(id,req);
                            }

                            let _ = tx_read.send(BleEvent::ReadRequested {
                                central_id,
                                char_uuid: ch_uuid.to_string(),
                                request_id: id,
                            });
                        }
                        deferral.Complete()?;
                    }
                    Ok(())
                }))
                .map_err(|e| format!("read requested hook failed: {e}"))?;
            
            let tx_write = self.tx.clone();
            local_ch
                .WriteRequested(&TypedEventHandler::<
                    GattLocalCharacteristic,
                    GattWriteRequestedEventArgs,
                >::new(move |_sender, args| {
                    if let Some(args) = args.as_ref() {
                        let deferral = args.GetDeferral()?;
                        if let Ok(req) = args.GetRequestAsync()?.join() {
                            let central_id = args
                                .Session()
                                .and_then(|s| s.DeviceId())
                                .and_then(|d| d.Id())
                                .map(|s| s.to_string_lossy())
                                .unwrap_or_default();

                            let buf = req.Value()?;
                            let reader = DataReader::FromBuffer(&buf)?;
                            let len = reader.UnconsumedBufferLength()? as usize;
                            let mut data = vec![0u8; len];
                            reader.ReadBytes(&mut data)?;

                            let _ = tx_write.send(BleEvent::WriteRequested {
                                central_id,
                                char_uuid: ch_uuid.to_string(),
                                data,
                            });

                            if req.Option()? == windows::Devices::Bluetooth::GenericAttributeProfile::GattWriteOption::WriteWithResponse {
                                req.Respond()?;
                            }
                        }
                        deferral.Complete()?;
                    }
                    Ok(())
                }))
                .map_err(|e| format!("write requested hook failed: {e}"))?;

            let tx_sub = self.tx.clone();
            local_ch
                .SubscribedClientsChanged(&TypedEventHandler::<
                    GattLocalCharacteristic,
                    windows::core::IInspectable,
                >::new(move |sender, _| {
                    if let Some(ch) = sender.as_ref() {
                        let count = ch.SubscribedClients()?.Size().unwrap_or(0);
                        let uuid = ch.Uuid().map(from_guid).unwrap_or(ch_uuid);
                        let _ = tx_sub.send(BleEvent::SubscriptionChanged {
                            central_id: String::new(),
                            char_uuid: uuid.to_string(),
                            subscribed: count > 0,
                        });
                    }
                    Ok(())
                }))
                .map_err(|e| format!("subscribed clients changed hook failed: {e}"))?;
            
            self.characteristics
                .lock()
                .map_err(|_| "mutex poisoned")?
                .insert(ch_def.uuid, local_ch);
        }

        self.providers
            .lock()
            .map_err(|_| "mutex poisoned")?
            .push(provider);

        Ok(())
    }

    fn start_advertising(&self, local_name: &str, service_uuids: &[Uuid]) -> Result<(), String> {
        let params = GattServiceProviderAdvertisingParameters::new()
            .map_err(|e| format!("params new failed: {e}"))?;
        params
            .SetIsDiscoverable(true)
            .map_err(|e| format!("could not set to discoverable: {e}"))?;
        params
            .SetIsConnectable(true)
            .map_err(|e| format!("could not set to connectable: {e}"))?;

        let providers = self.providers.lock().map_err(|_| "mutex poisoned")?;
        for provider in providers.iter() {
            provider
                .StartAdvertisingWithParameters(&params)
                .map_err(|e| format!("could not start advertising: {e}"))?;
        }

        let _ = self.tx.send(BleEvent::AdvertisingStarted);
        Ok(())
    }

    fn stop_advertising(&self) -> Result<(), String> {
        let providers = self.providers.lock().map_err(|_| "mutex poisoned")?;
        for provider in providers.iter() {
            let _ = provider.StopAdvertising();
        }
        Ok(())
    }

    fn notify(&self, char_uuid: Uuid, data: &[u8]) -> Result<(), String> {
        let chars = self.characteristics.lock().map_err(|_| "mutex poisoned")?;
        let local_ch = chars
            .get(&char_uuid)
            .ok_or_else(|| format!("characteristic {char_uuid} not found"))?;

        let writer = DataWriter::new().map_err(|e| format!("datawriter new failed: {e}"))?;
        writer
            .WriteBytes(data)
            .map_err(|e| format!("write bytes failed: {e}"))?;
        let buf = writer
            .DetachBuffer()
            .map_err(|e| format!("detach buffer failed: {e}"))?;

        let _ = local_ch
            .NotifyValueAsync(&buf)
            .map_err(|e| format!("notify value failed: {e}"))?;

        Ok(())
    }

    fn respond_to_read(&self, request_id: u64, data: &[u8]) -> Result<(), String> {
        let req = self
            .pending_reads
            .lock()
            .map_err(|_| "mutex poisoned")?
            .remove(&request_id)
            .ok_or_else(|| format!("read request {request_id} not found"))?;

        let writer = DataWriter::new().map_err(|e| format!("datawriter new failed: {e}"))?;
        writer
            .WriteBytes(data)
            .map_err(|e| format!("write bytes failed: {e}"))?;
        let buf = writer
            .DetachBuffer()
            .map_err(|e| format!("detach buffer failed: {e}"))?;
        
        req.RespondWithValue(&buf)
            .map_err(|e| format!("respond with value failed: {e}"))?;
        Ok(())
    }
}