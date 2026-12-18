extends VBoxContainer

const SERVICE_UUID = "12345678-1234-5678-1234-56789abcdef0"
const CHAR_UUID    = "12345678-1234-5678-1234-56789abcdef1"

@export var ble: StarlingBlePeripheralManager
@export var test_output: CodeEdit


func test() -> void:
	ble.ble_error.connect(func(msg): _append_to_test_output(msg))

	ble.advertising_started.connect(func(): _append_to_test_output("advertising started!"))
	ble.write_requested.connect(_on_write_requested)
	ble.read_requested.connect(_on_read_requested)
	ble.subscription_changed.connect(_on_subscription_changed)
	
	ble.add_simple_service(SERVICE_UUID, CHAR_UUID)
	ble.start_advertising("StarlingBLEPeripheralTest", [SERVICE_UUID])


func _on_write_requested(central_id: String, char_uuid: String, data: PackedByteArray) -> void:
	_append_to_test_output("write from %s to %s: %s" % [central_id, char_uuid, data])
	ble.notify(char_uuid, data)


func _on_read_requested(central_id: String, char_uuid: String, request_id: int) -> void:
	_append_to_test_output("central %s requested read from %s (ID: %d)" % [central_id, char_uuid, request_id])
	ble.respond_to_read(request_id, "hello from Starling BLE Manager Demo!".to_utf8_buffer())


func _on_subscription_changed(central_id: String, char_uuid: String, subscribed: bool) -> void:
	_append_to_test_output("subscription to %s from %s changed: %s" % [
		char_uuid,
		central_id if not central_id.is_empty() else "[unknown]",
		"now subscribed" if subscribed else "no longer subscribed",
	])


func _append_to_test_output(message: String) -> void:
	if test_output.text.is_empty():
		test_output.text = message
		return
	
	var last_line: int = test_output.get_line_count() - 1
	var existing_text: String = test_output.get_line(last_line)
	test_output.set_line(last_line, message)
	test_output.insert_line_at(last_line, existing_text)
