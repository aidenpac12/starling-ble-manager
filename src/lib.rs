use godot::prelude::*;

mod central_manager;
mod central;
mod error;
mod events;
mod peripheral;
mod peripheral_manager;

struct StarlingBleManagerExt;

#[gdextension]
unsafe impl ExtensionLibrary for StarlingBleManagerExt {}