use godot::prelude::*;

mod ble_manager;
mod central;
mod error;
mod events;
mod peripheral;

struct StarlingBleManager;

#[gdextension]
unsafe impl ExtensionLibrary for StarlingBleManager {}