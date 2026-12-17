extends StarlingBleManager

const SERVICE_UUID = "12345678-1234-5678-1234-56789abcdef0"
const CHAR_UUID    = "12345678-1234-5678-1234-56789abcdef1"


func test() -> void:
	device_discovered.connect(_on_device_discovered)
	ble_error.connect(func(msg): push_error("a BLE error occurred: " + msg))
	
	advertising_started.connect(func(): print("advertising started!"))
	write_requested.connect(_on_write_requested)
	read_requested.connect(_on_read_requested)
	subscription_changed.connect(func(_id, _ch, sub): print("subscribed: " + sub))
	
	start_scan()
	
	add_simple_service(SERVICE_UUID, CHAR_UUID)
	start_advertising("StarlingBLEManagerPeripheralTest", [SERVICE_UUID])


func _on_device_discovered(id: String, dev_name: String, rssi: int) -> void:
	if dev_name != "":
		print("Found %s (%s, RSSI: %d)" % [dev_name, id, rssi])


func _on_write_requested(central_id: String, char_uuid: String, data: PackedByteArray) -> void:
	print("write from %s to %s: %s" % [central_id, char_uuid, data])
	notify(char_uuid, data)


func _on_read_requested(central_id: String, char_uuid: String, request_id: int) -> void:
	print("central %s requested read from %s (ID: %d)" % [central_id, char_uuid, request_id])
	respond_to_read(request_id, "hello from Starling BLE Manager Demo!".to_utf8_buffer())
