extends VBoxContainer

const SERVICE_UUID = "12345678-1234-5678-1234-56789abcdef0"
const CHAR_UUID    = "12345678-1234-5678-1234-56789abcdef1"

@export var ble: StarlingBleCentralManager
@export var test_output: CodeEdit

@export var target_name_filter: String = "StarlingBLEPeripheralTest"

var connected_device_id: String = ""


func test() -> void:
	ble.ble_error.connect(func(msg: String): _append_to_test_output("[BLE ERROR]" + msg))
	
	ble.device_discovered.connect(_on_device_discovered)
	ble.connected.connect(_on_connected)
	ble.disconnected.connect(_on_disconnected)
	ble.read_completed.connect(_on_read_completed)
	ble.notification_received.connect(_on_notification_received)
	
	ble.start_scan()
	_append_to_test_output("starting scan...")


func _on_device_discovered(id: String, dev_name: String, rssi: int) -> void:
	if dev_name == "":
		return
	
	_append_to_test_output("discovered %s (id %s, rssi %d)" % [dev_name, id, rssi])
	
	if target_name_filter != "" and dev_name.contains(target_name_filter) and connected_device_id == "":
		_append_to_test_output("found matching device. connecting to %s..." % dev_name)
		ble.stop_scan()
		ble.connect_device(id)


func _on_connected(id: String) -> void:
	connected_device_id = id
	_append_to_test_output("connected to %s" % id)
	
	await get_tree().create_timer(1.0).timeout
	ble.subscribe(id, CHAR_UUID)
	ble.read_characteristic(id, CHAR_UUID)
	ble.write_characteristic(id, CHAR_UUID, "hello from Starling BLE Manager Demo".to_utf8_buffer(), true)


func _on_disconnected(id: String) -> void:
	_append_to_test_output("disconnected from %s" % id)
	if id == connected_device_id:
		connected_device_id = ""


func _on_read_completed(device_id: String, char_uuid: String, data: PackedByteArray) -> void:
	_append_to_test_output("read completed on %s (%s): %s" % [device_id, char_uuid, data.get_string_from_utf8()])


func _on_notification_received(device_id, char_uuid: String, data: PackedByteArray) -> void:
	_append_to_test_output("notification from %s (%s): %s" % [device_id, char_uuid, data.get_string_from_utf8()])


func _append_to_test_output(message: String) -> void:
	if test_output.text.is_empty():
		test_output.text = message
		return
	
	var last_line: int = test_output.get_line_count() - 1
	var existing_text: String = test_output.get_line(last_line)
	test_output.set_line(last_line, message)
	test_output.insert_line_at(last_line, existing_text)
