use uuid::Uuid;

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