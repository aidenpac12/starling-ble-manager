use std::fmt;
use std::sync::PoisonError;

#[derive(Debug, Clone)]
pub enum BleError {
    AdapterNotFound,

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    NotImplemented(&'static str),

    InvalidUuid(String),
    CharacteristicNotFound(String),
    RequestNotFound(u64),
    LockPoisoned,
    Platform(String),
}

impl fmt::Display for BleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BleError::AdapterNotFound => write!(f, "no bluetooth adapter was found"),

            #[cfg(not(any(target_os = "windows", target_os = "linux")))]
            BleError::NotImplemented(feature) => write!(f, "{feature} is not implemented on this platform"),
            
            BleError::InvalidUuid(u) => write!(f, "invalid UUID: {u}"),
            BleError::CharacteristicNotFound(u) => write!(f, "characteristic not found: {u}"),
            BleError::RequestNotFound(id) => write!(f, "pending request {id} not found"),
            BleError::LockPoisoned => write!(f, "internal mutex poisoned"),
            BleError::Platform(msg) => write!(f, "platform BLE error: {msg}"),
        }
    }
}

impl std::error::Error for BleError {}

impl<T> From<PoisonError<T>> for BleError {
    fn from(_: PoisonError<T>) -> Self {
        BleError::LockPoisoned
    }
}

impl From<btleplug::Error> for BleError {
    fn from(e: btleplug::Error) -> Self {
        BleError::Platform(e.to_string())
    }
}

#[cfg(target_os = "windows")]
impl From<windows::core::Error> for BleError {
    fn from(e: windows::core::Error) -> Self {
        BleError::Platform(e.to_string())
    }
}

pub type BleResult<T> = Result<T, BleError>;