use std::sync::mpsc::Sender;
use std::sync::Arc;
use tokio::runtime::Runtime;
use uuid::Uuid;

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
    fn add_service(&self, service: ServiceDef) -> Result<(), String>;
    fn start_advertising(&self, local_name: &str, service_uuids: &[Uuid]) -> Result<(), String>;
    fn stop_advertising(&self) -> Result<(), String>;
    fn notify(&self, char_uuid: Uuid, data: &[u8]) -> Result<(), String>;
    fn respond_to_read(&self, request_id: u64, data: &[u8]) -> Result<(), String>;
}

struct StubPeripheral;

impl BlePeripheral for StubPeripheral {
    fn add_service(&self, _service: ServiceDef) -> Result<(), String> {
        Err("peripheral mode not implemented for this OS".into())
    }

    fn start_advertising(&self, _local_name: &str, _service_uuids: &[Uuid]) -> Result<(), String> {
        Err("peripheral mode not implemented for this OS".into())
    }

    fn stop_advertising(&self) -> Result<(), String> {
        Ok(())
    }

    fn notify(&self, _char_uuid: Uuid, _data: &[u8]) -> Result<(), String> {
        Err("peripheral mode not implemented for this OS".into())
    }

    fn respond_to_read(&self, _request_id: u64, _data: &[u8]) -> Result<(), String> {
        Err("peripheral mode not implemented for this OS".into())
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