use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use tokio::runtime::Runtime;
use uuid::Uuid;
use windows::core::GUID;
use windows::Devices::Bluetooth::BluetoothAdapter;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicProperties, GattLocalCharacteristic, GattLocalCharacteristicParameters,
    GattProtectionLevel, GattReadRequest, GattServiceProvider,
    GattServiceProviderAdvertisingParameters, GattWriteRequestedEventArgs,
    GattReadRequestedEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

use crate::error::{BleError, BleResult};
use crate::events::BleEvent;
use crate::peripheral::{BlePeripheral, ServiceDef};

fn to_guid(u: Uuid) -> GUID {
    GUID::from_u128(u.as_u128())
}

fn from_guid(g: GUID) -> Uuid {
    Uuid::from_u128(g.to_u128())
}

fn check_peripheral_support() -> BleResult<()> {
    let adapter = BluetoothAdapter::GetDefaultAsync()?.join()?;

    if !adapter.IsPeripheralRoleSupported()? {
        return Err(BleError::Platform(
            "bluetooth adapter does not support Peripheral mode.".to_string(),
        ));
    }

    Ok(())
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
    fn add_service(&self, service: ServiceDef) -> BleResult<()> {
        let result = GattServiceProvider::CreateAsync(to_guid(service.uuid))?.join()?;

        let provider = result.ServiceProvider()?;
        let local_service = provider.Service()?;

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

            let params = GattLocalCharacteristicParameters::new()?;
            params.SetCharacteristicProperties(props)?;
            params.SetReadProtectionLevel(GattProtectionLevel::Plain)?;
            params.SetWriteProtectionLevel(GattProtectionLevel::Plain)?;

            let ch_result = local_service
                .CreateCharacteristicAsync(to_guid(ch_def.uuid), &params)?
                .join()?;

            let local_ch = ch_result.Characteristic()?;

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
                }))?;
            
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
                }))?;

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
                }))?;
            
            self.characteristics
                .lock()?
                .insert(ch_def.uuid, local_ch);
        }

        self.providers
            .lock()?
            .push(provider);

        Ok(())
    }

    fn start_advertising(&self, _local_name: &str, _service_uuids: &[Uuid]) -> BleResult<()> {
        check_peripheral_support()?;
        
        let params = GattServiceProviderAdvertisingParameters::new()?;
        params.SetIsDiscoverable(true)?;
        params.SetIsConnectable(true)?;

        let providers = self.providers.lock()?;
        for provider in providers.iter() {
            provider
                .StartAdvertisingWithParameters(&params)?;
        }

        let _ = self.tx.send(BleEvent::AdvertisingStarted);
        Ok(())
    }

    fn stop_advertising(&self) -> BleResult<()> {
        let providers = self.providers.lock()?;
        for provider in providers.iter() {
            let _ = provider.StopAdvertising();
        }
        Ok(())
    }

    fn notify(&self, char_uuid: Uuid, data: &[u8]) -> BleResult<()> {
        let chars = self.characteristics.lock()?;
        let local_ch = chars
            .get(&char_uuid)
            .ok_or_else(|| BleError::CharacteristicNotFound(char_uuid.to_string()))?;

        let writer = DataWriter::new()?;
        writer.WriteBytes(data)?;
        let buf = writer.DetachBuffer()?;
        let _ = local_ch.NotifyValueAsync(&buf)?;

        Ok(())
    }

    fn respond_to_read(&self, request_id: u64, data: &[u8]) -> BleResult<()> {
        let req = self
            .pending_reads
            .lock()?
            .remove(&request_id)
            .ok_or(BleError::RequestNotFound(request_id))?;

        let writer = DataWriter::new()?;
        writer.WriteBytes(data)?;
        let buf = writer.DetachBuffer()?;
        
        req.RespondWithValue(&buf)?;
        Ok(())
    }
}