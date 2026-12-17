use std::sync::mpsc::Sender;
use std::sync::Arc;
use tokio::runtime::Runtime;
use uuid::Uuid;

#[cfg(not(any(target_os = "windows")))]
use crate::error::BleError;

use crate::error::BleResult;
use crate::events::BleEvent;

#[cfg(target_os="windows")]
mod windows;

pub struct CharDef {
    pub uuid: Uuid,
    pub readable: bool,
    pub writable: bool,
    pub notifiable: bool,
}

pub struct ServiceDef {
    pub uuid: Uuid,
    pub characteristics: Vec<CharDef>,
}

pub trait BlePeripheral: Send + Sync {
    fn add_service(&self, service: ServiceDef) -> BleResult<()>;
    fn start_advertising(&self, local_name: &str, service_uuids: &[Uuid]) -> BleResult<()>;
    fn stop_advertising(&self) -> BleResult<()>;
    fn notify(&self, char_uuid: Uuid, data: &[u8]) -> BleResult<()>;
    fn respond_to_read(&self, request_id: u64, data: &[u8]) -> BleResult<()>;
}

#[cfg(not(any(target_os = "windows")))]
struct StubPeripheral;

#[cfg(not(any(target_os = "windows")))]
impl BlePeripheral for StubPeripheral {
    fn add_service(&self, _service: ServiceDef) -> BleResult<()> {
        Err(BleError::NotImplemented("peripheral mode"))
    }

    fn start_advertising(&self, _local_name: &str, _service_uuids: &[Uuid]) -> BleResult<()> {
        Err(BleError::NotImplemented("peripheral mode"))
    }

    fn stop_advertising(&self) -> BleResult<()> {
        Ok(())
    }

    fn notify(&self, _char_uuid: Uuid, _data: &[u8]) -> BleResult<()> {
        Err(BleError::NotImplemented("peripheral mode"))
    }

    fn respond_to_read(&self, _request_id: u64, _data: &[u8]) -> BleResult<()> {
        Err(BleError::NotImplemented("peripheral mode"))
    }
}

pub fn create_peripheral(_runtime: Arc<Runtime>, _tx: Sender<BleEvent>) -> Box<dyn BlePeripheral> {
    #[cfg(target_os="windows")]
    {
        return Box::new(windows::WindowsPeripheral::new(_runtime, _tx));
    }
    #[cfg(not(any(target_os="windows")))]
    {
        Box::new(StubPeripheral)
    }
}