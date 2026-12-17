use godot::prelude::*;

mod ble_manager;
mod central;
mod events;
mod peripheral;

struct StarlingBleManager;

#[gdextension]
unsafe impl ExtensionLibrary for StarlingBleManager {}