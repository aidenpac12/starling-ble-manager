#[derive(Debug)]
pub enum BleEvent {
    DeviceDiscovered { id: String, name: String, rssi: i16 },
    Connected { id: String },
    Disconnected { id: String },
    Notification { device_id: String, char_uuid: String, data: Vec<u8> },
    ReadCompleted { device_id: String, char_uuid: String, data: Vec<u8> },

    AdvertisingStarted,
    WriteRequested { central_id: String, char_uuid: String, data: Vec<u8> },
    ReadRequested { central_id: String, char_uuid: String, request_id: u64 },
    SubscriptionChanged { central_id: String, char_uuid: String, subscribed: bool },

    Error { message: String },
}