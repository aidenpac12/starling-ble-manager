use std::sync::mpsc::Sender;
use std::sync::Arc;
use tokio::runtime::Runtime;
use uuid::Uuid;

#[cfg(not(any(target_os = "windows", target_os="linux")))]
use crate::error::BleError;

use crate::error::BleResult;
use crate::events::BleEvent;

#[cfg(target_os="windows")]
mod windows;

#[cfg(target_os="linux")]
mod linux;

#[derive(Clone)]
pub struct CharDef {
    pub uuid: Uuid,
    pub readable: bool,
    pub writable: bool,
    pub notifiable: bool,
}

#[derive(Clone)]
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

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct StubPeripheral;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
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

pub fn create_peripheral(runtime: Arc<Runtime>, tx: Sender<BleEvent>) -> Box<dyn BlePeripheral> {
    #[cfg(target_os="windows")]
    {
        return Box::new(windows::WindowsPeripheral::new(runtime, tx));
    }
    #[cfg(target_os="linux")]
    {
        return Box::new(linux::LinuxPeripheral::new(runtime, tx))
    }
    #[cfg(not(any(target_os="windows", target_os = "linux")))]
    {
        Box::new(StubPeripheral)
    }
}