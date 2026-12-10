extends Node

const RAI_PAL_HOST := "127.0.0.1"

const EXTENSION_RESOURCE := "everyone_library.gdextension"
const NATIVE_CLASS := "EveryoneClient"

const MARKER_SIZE_2D_REMOTE := 24.0
const MARKER_COLOR := Color(1.0, 1.0, 1.0)

const ENGINE_RIGHT := Vector3(1.0, 0.0, 0.0)
const ENGINE_FORWARD := Vector3(0.0, 0.0, -1.0)
const ENGINE_UP := Vector3(0.0, 1.0, 0.0)

const ORIGIN_CHECK_INTERVAL := 3.0
const OBJECT_CHECK_INTERVAL := 1.0

const SEARCH_LOCAL_PLAYER := 0
const SEARCH_MAIN_CAMERA := 1
const SEARCH_ORIGIN := 2

# Reserved component value: resolve to the same camera used for rendering.
const MAIN_CAMERA_QUERY := "<MainCamera>"

# Reserved component value: the object tagged "Player" (this engine's groups).
const PLAYER_QUERY := "<Player>"

enum EventKind {
	PLAYER_JOIN = 0,
	PLAYER_UPDATE = 1,
	NOTE = 2,
	COLLECTIBLE_NEARBY = 3,
	CONNECTED = 5,
	DISCONNECTED = 6,
	SCENE_DUMP = 7,
	INSPECT = 9,
	SEARCH_OBJECTS = 10,
	LIST_OBJECTS = 11,
}

var _client: Object = null
var _remote_cubes := {}
var _remote_players := {}
var _collectibles := {}
var _notes := []
var _units_per_meter := 1.0
var _local_pets: Array = []
var _camera_node: Node = null
var _local_player_node: Node = null
var _search_check_time := 0.0
var _is_2d := false
var _primary_material: StandardMaterial3D
var _secondary_material: StandardMaterial3D
var _origin_manager: OriginManager
var _origin_check_time := ORIGIN_CHECK_INTERVAL
var _last_scene := 0
var _inspect_budget := 0
var _log_file: FileAccess = null
var _log_path := ""
var _process_count := 0

func _ready() -> void:
	process_priority = 1000
	process_mode = Node.PROCESS_MODE_ALWAYS
	_log_path = OS.get_user_data_dir().path_join("everyone-godot.log")
	_open_log()
	_log("EveryoneClient: _ready start")
	if not _load_extension():
		_log("EveryoneClient: extension load failed")
		return
	_start_client()
	_log("EveryoneClient: _ready complete")

func _open_log() -> void:
	if _log_path == "":
		return
	if FileAccess.file_exists(_log_path):
		_log_file = FileAccess.open(_log_path, FileAccess.READ_WRITE)
	else:
		_log_file = FileAccess.open(_log_path, FileAccess.WRITE)
	if _log_file != null:
		_log_file.seek_end()

func _log(message) -> void:
	var line := "%s %s" % [Time.get_datetime_string_from_system(true), str(message)]
	print(line)
	if _log_file != null:
		_log_file.store_line(line)
		_log_file.flush()

func _log_error(message) -> void:
	_log("ERROR: " + str(message))
	push_error(str(message))

func _exit_tree() -> void:
	if _client:
		_client.stop()
		_client = null

func _extension_path() -> String:
	return get_script().resource_path.get_base_dir().path_join(EXTENSION_RESOURCE)

func _load_extension() -> bool:
	var extension_path := _extension_path()
	_log("EveryoneClient: extension path=" + extension_path)
	if not GDExtensionManager.is_extension_loaded(extension_path):
		var status := GDExtensionManager.load_extension(extension_path)
		_log("EveryoneClient: extension load status=" + str(status))
		if status != OK:
			_log_error("EveryoneClient: failed to load " + extension_path)
			return false
	if not ClassDB.class_exists(NATIVE_CLASS):
		_log_error("EveryoneClient: native class " + NATIVE_CLASS + " not registered")
		return false
	return true

func _start_client() -> void:
	_log("EveryoneClient: _start_client")
	var instance = ClassDB.instantiate(NATIVE_CLASS)
	if instance == null:
		_log_error("EveryoneClient: failed to instantiate " + NATIVE_CLASS)
		return
	_client = instance

	var log_path := OS.get_user_data_dir().path_join("everyone-library.log")
	_client.start(RAI_PAL_HOST, log_path)
	_log("EveryoneClient: native start returned, log=" + log_path)
	# Godot resolves the auto preset through the active camera (first person).
	_client.set_camera_mode(true)
	_client.set_engine_space(1.0, ENGINE_RIGHT, ENGINE_FORWARD, ENGINE_UP)
	_units_per_meter = _client.units_per_meter()
	_log("EveryoneClient: units_per_meter=" + str(_units_per_meter))

	_primary_material = StandardMaterial3D.new()
	_primary_material.albedo_color = Color.WHITE
	_primary_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	_primary_material.cull_mode = BaseMaterial3D.CULL_DISABLED

	_secondary_material = StandardMaterial3D.new()
	_secondary_material.albedo_color = Color.BLACK
	_secondary_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	_secondary_material.cull_mode = BaseMaterial3D.CULL_DISABLED

	_origin_manager = OriginManager.new(self, _client)
	_log("EveryoneClient: _start_client complete")

func _process(delta: float) -> void:
	if _client == null:
		return

	_process_count += 1
	if _process_count == 1 or _process_count % 300 == 0:
		_log("EveryoneClient: process frame " + str(_process_count))

	_update_local_state()

	var event: Dictionary = _client.poll_event()
	while not event.is_empty():
		_handle_event(event)
		event = _client.poll_event()

	_sync_render_frame()

func _update_local_state() -> void:
	_search_check_time += get_process_delta_time()
	if _search_check_time > OBJECT_CHECK_INTERVAL or not is_instance_valid(_camera_node):
		_refresh_searches()
		_search_check_time = 0.0

	var target := _get_local_player()
	if target == null:
		return

	if _origin_manager != null:
		_origin_check_time += get_process_delta_time()
		if _origin_check_time > ORIGIN_CHECK_INTERVAL:
			_origin_manager.refresh()
			_origin_manager.check(target)
			_origin_check_time = 0.0

	_client.set_player_pose(
		_origin_manager.to_local_position(_camera_position(target)),
		_origin_manager.to_local_rotation(_camera_rotation(target)))

	var camera := _get_camera_node()
	if camera != null:
		var scale := _camera_scale(camera)
		_client.set_camera_pose(
			_origin_manager.to_local_position(_camera_position(camera)),
			_origin_manager.to_local_rotation(_camera_rotation(camera)),
			scale.x, scale.y, _camera_horizontal_fov(camera))

	var scene_hash := 0
	if get_tree().current_scene and get_tree().current_scene.scene_file_path != "":
		scene_hash = get_tree().current_scene.scene_file_path.hash()

	if scene_hash != _last_scene:
		_last_scene = scene_hash
		_clear_notes()

	var origin_id := 0 if _origin_manager == null else _origin_manager.current_id
	var signs := _scale_signs(target)

	_client.set_local_scene(scene_hash, origin_id, signs.x, signs.y, signs.z)

func _scale_signs(node: Node) -> Vector3:
	var scale := Vector3.ONE
	if node is Node3D:
		scale = (node as Node3D).global_transform.basis.get_scale()
	elif node is Node2D:
		scale = Vector3((node as Node2D).global_scale.x, (node as Node2D).global_scale.y, 1.0)
	return Vector3(1.0 if scale.x >= 0.0 else -1.0, 1.0 if scale.y >= 0.0 else -1.0, 1.0 if scale.z >= 0.0 else -1.0)

func _handle_event(event: Dictionary) -> void:
	_log("EveryoneClient: event kind=" + str(event.get("kind", -1)) + " request=" + str(event.get("request_id", 0)))
	match event["kind"]:
		EventKind.PLAYER_JOIN, EventKind.PLAYER_UPDATE:
			_handle_player_event(event)
		EventKind.NOTE:
			_handle_note_event(event)
		EventKind.SCENE_DUMP:
			_handle_scene_dump()
		EventKind.INSPECT:
			_handle_inspect(int(event.get("request_id", 0)))
		EventKind.SEARCH_OBJECTS:
			_handle_inspection_search(int(event.get("request_id", 0)))
		EventKind.LIST_OBJECTS:
			_handle_inspection_list(int(event.get("request_id", 0)))
		_:
			pass

func _handle_inspect(request_id: int) -> void:
	_log("EveryoneClient: inspect start request=" + str(request_id))
	var result := _inspect_game()
	_log("EveryoneClient: inspect built request=" + str(request_id))
	_client.submit_inspection_result(request_id, JSON.stringify(result))
	_log("EveryoneClient: inspect submitted request=" + str(request_id))

func _handle_inspection_search(request_id: int) -> void:
	_log("EveryoneClient: search start request=" + str(request_id))
	var result := _inspect_search(request_id)
	_client.submit_inspection_result(request_id, JSON.stringify(result))
	_log("EveryoneClient: search submitted request=" + str(request_id))

func _handle_inspection_list(request_id: int) -> void:
	_log("EveryoneClient: list start request=" + str(request_id))
	var result := _inspect_list(request_id)
	_client.submit_inspection_result(request_id, JSON.stringify(result))
	_log("EveryoneClient: list submitted request=" + str(request_id))

func _inspect_list(request_id: int) -> Dictionary:
	var all := []
	_collect_nodes(get_tree().root, all)
	var offset: int = max(0, _client.inspection_offset(request_id))
	var limit: int = _client.inspection_limit(request_id)
	if limit <= 0:
		limit = 200
	var end: int = min(all.size(), offset + limit)
	var objects := []
	for index in range(offset, end):
		objects.append(_inspect_summary(all[index]))
	return {
		"engine": "godot",
		"offset": offset,
		"limit": limit,
		"total": all.size(),
		"next_offset": end if end < all.size() else null,
		"objects": objects,
	}

func _inspect_game() -> Dictionary:
	_inspect_budget = 8000
	var player = _get_local_player()
	var camera = _get_camera_node()
	return {
		"engine": "godot",
		"godot_version": String(Engine.get_version_info().get("string", "")),
		"capabilities": {
			"scenes": true,
			"root_tree": true,
			"autoloads": true,
			"groups": true,
			"scripts": true,
			"transforms": true,
			"child_paths": true,
			"component_hierarchy": false,
		},
		"current_scene": "" if get_tree().current_scene == null else String(get_tree().current_scene.get_path()),
		"root": _inspect_summary(get_tree().root),
		"root_children": _inspect_child_names(get_tree().root),
		"player": null if player == null else _inspect_summary(player),
		"camera": null if camera == null else _inspect_summary(camera),
		"player_search": _inspect_queries(SEARCH_LOCAL_PLAYER),
		"camera_search": _inspect_queries(SEARCH_MAIN_CAMERA),
	}

func _inspect_queries(kind: int) -> Dictionary:
	return {"include": _search_queries(kind, true), "exclude": _search_queries(kind, false)}

func _inspect_child_names(node: Node) -> Array:
	var result := []
	for child in node.get_children():
		result.append({"name": String(child.name), "path": String(child.get_path()), "class": child.get_class()})
	return result

func _inspect_node(node: Node) -> Dictionary:
	if _inspect_budget <= 0:
		return {"name": String(node.name), "path": String(node.get_path()), "truncated": true}
	_inspect_budget -= 1
	var data := _inspect_summary(node)
	var children := []
	for child in node.get_children():
		children.append(_inspect_node(child))
	data["children"] = children
	return data

func _inspect_summary(node: Node) -> Dictionary:
	var groups := []
	for group in node.get_groups():
		groups.append(String(group))
	var script_path := ""
	var script = node.get_script()
	if script != null:
		script_path = String(script.resource_path)
	var components := [node.get_class()]
	if script_path != "":
		components.append(script_path.get_file().get_basename())
	var data := {
		"name": String(node.name),
		"path": String(node.get_path()),
		"class": node.get_class(),
		"groups": groups,
		"script": script_path,
		"components": components,
		"transform": _inspect_transform(node),
	}
	if node is CanvasItem:
		data["visible"] = (node as CanvasItem).is_visible_in_tree()
	return data

func _inspect_transform(node: Node) -> Dictionary:
	if node is Node3D:
		var node_3d := node as Node3D
		return {
			"kind": "3d",
			"position": _vector_array(node_3d.position),
			"rotation": _quat_array(node_3d.quaternion),
			"scale": _vector_array(node_3d.scale),
			"global_position": _vector_array(node_3d.global_position),
			"global_rotation": _quat_array(node_3d.global_basis.get_rotation_quaternion()),
			"global_scale": _vector_array(node_3d.global_basis.get_scale()),
		}
	if node is Node2D:
		var node_2d := node as Node2D
		return {
			"kind": "2d",
			"position": [node_2d.position.x, node_2d.position.y, 0.0],
			"rotation": [0.0, 0.0, sin(node_2d.rotation * 0.5), cos(node_2d.rotation * 0.5)],
			"scale": [node_2d.scale.x, node_2d.scale.y, 1.0],
			"global_position": [node_2d.global_position.x, node_2d.global_position.y, 0.0],
			"global_scale": [node_2d.global_scale.x, node_2d.global_scale.y, 1.0],
		}
	if node is Control:
		var control := node as Control
		return {
			"kind": "control",
			"position": _vector2_array(control.position),
			"size": _vector2_array(control.size),
			"global_position": _vector2_array(control.global_position),
		}
	return {}

func _vector_array(value: Vector3) -> Array:
	return [value.x, value.y, value.z]

func _vector2_array(value: Vector2) -> Array:
	return [value.x, value.y]

func _quat_array(value: Quaternion) -> Array:
	return [value.x, value.y, value.z, value.w]

func _inspect_search(request_id: int) -> Dictionary:
	var include := _inspection_queries(request_id, true)
	var exclude := _inspection_queries(request_id, false)
	var match_limit: int = _client.inspection_limit(request_id)
	if match_limit <= 0:
		match_limit = 200
	var matches := []
	var seen := {}
	var truncated := false
	for query in include:
		for node in _candidates(query):
			if not _node_matches(node, query) or _node_excluded(node, exclude):
				continue
			var resolved: Node = node
			var child_path: String = query["child_path"]
			var child_path_resolved := false
			var child_path_missing := child_path != ""
			if child_path != "":
				var child: Node = node.get_node_or_null(child_path)
				if child != null:
					resolved = child
					child_path_resolved = true
					child_path_missing = false
			var instance_id: int = resolved.get_instance_id()
			if seen.has(instance_id):
				continue
			seen[instance_id] = true
			var entry := _inspect_summary(resolved)
			if resolved != node:
				entry["matched_path"] = String(node.get_path())
			if child_path != "":
				entry["child_path"] = child_path
				entry["child_path_resolved"] = child_path_resolved
				entry["child_path_missing"] = child_path_missing
			matches.append(entry)
			if matches.size() >= match_limit:
				truncated = true
				break
		if truncated:
			break
	return {"engine": "godot", "matches": matches, "truncated": truncated, "limitations": []}

func _inspection_queries(request_id: int, include: bool) -> Array:
	var result := []
	var count: int = _client.inspection_query_count(request_id, include)
	for index in count:
		result.append(_client.inspection_query(request_id, include, index))
	return result

func _handle_scene_dump() -> void:
	var lines := PackedStringArray()
	_append_scene_dump(get_tree().root, 0, lines)
	var text := "\n".join(lines)
	DisplayServer.clipboard_set(text)
	var copied := DisplayServer.clipboard_get() == text
	_client.submit_scene_dump(text, copied)

func _append_scene_dump(node: Node, depth: int, lines: PackedStringArray) -> void:
	var line := "%s%s [%s]" % [_scene_indent(depth), String(node.name), node.get_class()]
	var groups := node.get_groups()
	if groups.size() > 0:
		var group_names := PackedStringArray()
		for group in groups:
			group_names.append(String(group))
		line += " groups=" + ",".join(group_names)
	var script = node.get_script()
	if script != null:
		var script_path: String = script.resource_path
		if script_path != "":
			line += " script=" + script_path.get_file().get_basename()
	if node is Node3D:
		var position_3d := (node as Node3D).global_position
		line += " pos=(%.3f,%.3f,%.3f)" % [position_3d.x, position_3d.y, position_3d.z]
	elif node is Node2D:
		var position_2d := (node as Node2D).global_position
		line += " pos=(%.3f,%.3f)" % [position_2d.x, position_2d.y]
	if node is CanvasItem and not (node as CanvasItem).is_visible_in_tree():
		line += " hidden"
	lines.append(line)
	for child in node.get_children():
		_append_scene_dump(child, depth + 1, lines)

func _scene_indent(depth: int) -> String:
	var indent := ""
	for _index in range(depth):
		indent += "  "
	return indent

func _handle_player_event(event: Dictionary) -> void:
	var player_id: int = event["player_id"]

	if player_id == -1:
		return

	if _is_2d:
		_handle_player_2d(event)
	else:
		_handle_player_3d(event)

func _handle_player_3d(event: Dictionary) -> void:
	var player_id: int = event["player_id"]
	var player = _remote_players.get(player_id)
	if player == null:
		player = RemotePlayer3D.new(self, player_id)
		var origin_parent = get_origin_transform(event["origin"])
		if origin_parent != null:
			origin_parent.add_child(player)
		else:
			add_child(player)
		_remote_players[player_id] = player

	player.set_placement(event["scale_signs"], event["origin"])

func _handle_player_2d(event: Dictionary) -> void:
	var player_id: int = event["player_id"]
	if not _remote_cubes.has(player_id):
		_spawn_remote_cube(player_id)

func _handle_note_event(event: Dictionary) -> void:
	if _is_2d:
		return
	var note = Note3D.new(self)
	var origin_parent = get_origin_transform(event["origin"])
	if origin_parent != null:
		origin_parent.add_child(note)
	else:
		add_child(note)
	note.set_note_position(event["position"], event["origin"])
	_notes.append(note)

func _clear_notes() -> void:
	for note in _notes:
		note.queue_free()
	_notes.clear()

func _sync_render_frame() -> void:
	var frame: Dictionary = _client.render_frame()
	var players: Dictionary = frame["players"]
	var present := {}

	for player_id in players:
		var player: Dictionary = players[player_id]
		present[player_id] = true
		if _remote_players.has(player_id):
			_remote_players[player_id].apply_frame(player["position"], player["rotation"], player["pets"])
		elif _remote_cubes.has(player_id):
			var position: Vector3 = player["position"]
			var rotation: Quaternion = player["rotation"]
			_remote_cubes[player_id].position = Vector2(position.x, position.y)
			_remote_cubes[player_id].rotation = rotation.get_euler().z

	var stale := []
	for player_id in _remote_players:
		if not present.has(player_id):
			stale.append(player_id)
	for player_id in _remote_cubes:
		if not present.has(player_id):
			stale.append(player_id)
	for player_id in stale:
		if _remote_players.has(player_id):
			_remote_players[player_id].queue_free()
			_remote_players.erase(player_id)
		if _remote_cubes.has(player_id):
			_remote_cubes[player_id].queue_free()
			_remote_cubes.erase(player_id)

	_sync_collectibles(frame["collectibles"])

	_set_local_pets(frame["local_pets"])

func _sync_collectibles(collectibles: Dictionary) -> void:
	var present := {}
	for collectible_id in collectibles:
		var data: Dictionary = collectibles[collectible_id]
		present[collectible_id] = true
		var node = _collectibles.get(collectible_id)
		if node == null:
			node = Collectible3D.new(self)
			var origin_parent = get_origin_transform(int(data["origin"]))
			if origin_parent != null:
				origin_parent.add_child(node)
			else:
				add_child(node)
			_collectibles[collectible_id] = node
		node.apply_frame(data["position"], int(data["origin"]))

	for collectible_id in _collectibles.keys():
		if not present.has(collectible_id):
			_collectibles[collectible_id].queue_free()
			_collectibles.erase(collectible_id)

func get_camera_node() -> Node:
	return _get_camera_node()

func get_origin_transform(origin_id: int) -> Node3D:
	if _origin_manager == null:
		return null
	return _origin_manager.get_transform(origin_id)

func build_shape(parent: Node3D, shape_id: int) -> void:
	if _client == null:
		return

	var shape_root := Node3D.new()
	shape_root.basis = Basis(ENGINE_RIGHT, ENGINE_UP, ENGINE_FORWARD).scaled(Vector3.ONE * _units_per_meter)
	parent.add_child(shape_root)

	var count: int = _client.shape_box_count(shape_id)
	for index in count:
		var box: Dictionary = _client.shape_box(shape_id, index)
		if box.is_empty():
			continue

		var instance := MeshInstance3D.new()
		var mesh := BoxMesh.new()
		mesh.size = Vector3.ONE
		instance.mesh = mesh
		instance.position = box["position"]
		instance.quaternion = box["rotation"]
		instance.scale = box["scale"]
		instance.material_override = _primary_material if int(box["material"]) == 0 else _secondary_material
		shape_root.add_child(instance)

func create_pet(pet_owner: Node3D) -> Node:
	return Pet3D.new(self, pet_owner)

func _set_local_pets(pets: Dictionary) -> void:
	if _is_2d:
		return
	var local := _get_local_player()
	if local == null or not (local is Node3D):
		return
	var count := pets.size()
	while _local_pets.size() < count:
		var pet = create_pet(local)
		add_child(pet)
		_local_pets.append(pet)
	while _local_pets.size() > count:
		var pet = _local_pets.pop_back()
		pet.queue_free()
	for index in range(count):
		var pet = _local_pets[index]
		pet.apply_transform(pets[index]["position"], pets[index]["rotation"])

func _get_local_player() -> Node:
	if is_instance_valid(_local_player_node):
		return _local_player_node
	return _get_camera_node()

func _search_queries(kind: int, include: bool) -> Array:
	var result := []
	var count: int = _client.object_search_count(kind, include)
	for index in count:
		result.append(_client.object_search_query(kind, include, index))
	return result

func _node_is_class(node: Node, type_name: String) -> bool:
	if node.is_class(type_name):
		return true
	var script = node.get_script()
	if script != null:
		var path: String = script.resource_path
		if path != "" and path.get_file().get_basename() == type_name:
			return true
	return false

func _node_matches(node: Node, query: Dictionary) -> bool:
	var component: String = query["component"]
	if component != "" and not _node_is_class(node, component):
		return false
	var tag: String = query["tag"]
	if tag != "" and not node.is_in_group(tag):
		return false
	var object_name: String = query["object_name"]
	if object_name != "" and String(node.name).to_lower() != object_name.to_lower():
		return false
	return true

func _node_excluded(node: Node, exclude: Array) -> bool:
	for query in exclude:
		var component: String = query["component"]
		if component != "" and _node_is_class(node, component):
			return true
		var tag: String = query["tag"]
		if tag != "" and node.is_in_group(tag):
			return true
		var object_name: String = query["object_name"]
		if object_name != "" and String(node.name).to_lower() == object_name.to_lower():
			return true
	return false

func _collect_nodes(node: Node, out: Array) -> void:
	out.append(node)
	for child in node.get_children():
		_collect_nodes(child, out)

func _candidates(query: Dictionary) -> Array:
	var component: String = query["component"]
	var tag: String = query["tag"]
	var object_name: String = query["object_name"]
	if component != "":
		var all := []
		_collect_nodes(get_tree().root, all)
		var result := []
		for node in all:
			if _node_is_class(node, component):
				result.append(node)
		return result
	if tag != "":
		return get_tree().get_nodes_in_group(tag)
	if object_name != "":
		var all := []
		_collect_nodes(get_tree().root, all)
		for node in all:
			if String(node.name).to_lower() == object_name.to_lower():
				return [node]
	return []

func _find_query(query: Dictionary, exclude: Array) -> Node:
	if String(query["component"]) == PLAYER_QUERY:
		var player_query := query.duplicate()
		player_query["component"] = ""
		player_query["tag"] = "Player"
		return _find_query(player_query, exclude)
	if String(query["component"]) == MAIN_CAMERA_QUERY:
		var camera := _get_camera_node()
		if camera == null or _node_excluded(camera, exclude):
			return null
		var camera_child_path: String = query["child_path"]
		if camera_child_path != "":
			var camera_child: Node = camera.get_node_or_null(camera_child_path)
			if camera_child != null:
				return camera_child
		return camera
	for node in _candidates(query):
		if not _node_matches(node, query) or _node_excluded(node, exclude):
			continue
		var child_path: String = query["child_path"]
		if child_path != "":
			var child: Node = node.get_node_or_null(child_path)
			if child != null:
				return child
		return node
	return null

func _find_configured(kind: int) -> Node:
	var include := _search_queries(kind, true)
	if include.is_empty():
		return null
	var exclude := _search_queries(kind, false)
	for query in include:
		var found := _find_query(query, exclude)
		if found != null:
			return found
	return null

func _find_objects(kind: int) -> Array:
	var result := []
	var include := _search_queries(kind, true)
	if include.is_empty():
		return result
	var exclude := _search_queries(kind, false)
	for query in include:
		for node in _candidates(query):
			if _node_matches(node, query) and not _node_excluded(node, exclude):
				result.append(node)
	return result

func _active_camera() -> Node:
	var cam_3d := get_viewport().get_camera_3d()
	if cam_3d:
		return cam_3d
	return get_viewport().get_camera_2d()

# z=0 for 2D nodes.
func _camera_position(node: Node) -> Vector3:
	if node is Node2D:
		var p := (node as Node2D).global_position
		return Vector3(p.x, p.y, 0.0)
	return (node as Node3D).global_position

# 2D rotates around Z.
func _camera_rotation(node: Node) -> Quaternion:
	if node is Node2D:
		return Quaternion(Vector3.BACK, (node as Node2D).global_rotation)
	return (node as Node3D).global_basis.get_rotation_quaternion()

func _camera_scale(camera: Node) -> Vector2:
	if not camera is Camera3D:
		return Vector2.ZERO
	var cam := camera as Camera3D
	var basis := cam.global_transform.basis
	var center := cam.global_position - basis.z
	var center_point := cam.unproject_position(center)
	var right_point := cam.unproject_position(center + basis.x)
	var up_point := cam.unproject_position(center + basis.y)
	var scale := Vector2(right_point.x - center_point.x, center_point.y - up_point.y)
	if scale.x <= 0.0 or scale.y <= 0.0:
		return Vector2.ZERO
	return scale

func _camera_horizontal_fov(camera: Node) -> float:
	if not camera is Camera3D:
		return 0.0
	var cam := camera as Camera3D
	if cam.projection == Camera3D.PROJECTION_ORTHOGONAL:
		return 0.0
	var fov := deg_to_rad(cam.fov)
	if cam.keep_aspect == Camera3D.KEEP_WIDTH:
		return fov
	return 2.0 * atan(tan(fov * 0.5) * _viewport_aspect())

func _viewport_aspect() -> float:
	var size := get_viewport().get_visible_rect().size
	if size.y <= 0.0:
		return 1.0
	return size.x / size.y

func _search_result_valid(kind: int, node: Node, exclude: Array) -> bool:
	if node == null or not is_instance_valid(node):
		return false
	for query in _search_queries(kind, true):
		if _query_matches_result(query, node, exclude):
			return true
	return false

func _query_matches_result(query: Dictionary, node: Node, exclude: Array) -> bool:
	var component: String = query["component"]
	if component == MAIN_CAMERA_QUERY:
		var camera := _get_camera_node()
		if camera == null or _node_excluded(camera, exclude):
			return false
		if camera == node:
			return true
		var camera_child_path: String = query["child_path"]
		return camera_child_path != "" and camera.get_node_or_null(camera_child_path) == node
	var matching_query := query
	if component == PLAYER_QUERY:
		matching_query = query.duplicate()
		matching_query["component"] = ""
		matching_query["tag"] = "Player"
	if _node_matches(node, matching_query) and not _node_excluded(node, exclude):
		return true
	var child_path: String = matching_query["child_path"]
	if child_path == "":
		return false
	var ancestor := node.get_parent()
	while ancestor != null:
		if _node_matches(ancestor, matching_query) and not _node_excluded(ancestor, exclude) \
				and ancestor.get_node_or_null(child_path) == node:
			return true
		ancestor = ancestor.get_parent()
	return false

func _refresh_searches() -> void:
	# The camera is resolved first so a LocalPlayer query using MAIN_CAMERA_QUERY
	# sees the same camera the renderer uses.
	var camera := _camera_node
	if not _search_result_valid(SEARCH_MAIN_CAMERA, camera, _search_queries(SEARCH_MAIN_CAMERA, false)):
		camera = _find_configured(SEARCH_MAIN_CAMERA)
		if camera == null:
			camera = _active_camera()
	_camera_node = camera
	_is_2d = _camera_node is Camera2D
	if not _search_result_valid(SEARCH_LOCAL_PLAYER, _local_player_node, _search_queries(SEARCH_LOCAL_PLAYER, false)):
		_local_player_node = _find_configured(SEARCH_LOCAL_PLAYER)

func _get_camera_node() -> Node:
	if is_instance_valid(_camera_node):
		return _camera_node
	return _active_camera()

func _spawn_remote_cube(player_id: int) -> void:
	_refresh_searches()
	var cube := _make_2d_marker(MARKER_SIZE_2D_REMOTE)
	add_child(cube)

	_remote_cubes[player_id] = cube

func _make_2d_marker(size: float) -> Node:
	var half := size / 2.0
	var poly := Polygon2D.new()
	poly.polygon = PackedVector2Array([
		Vector2(-half, -half), Vector2(half, -half),
		Vector2(half, half), Vector2(-half, half),
	])
	poly.color = MARKER_COLOR
	poly.z_index = 100
	return poly


class RemotePlayer3D:
	extends Node3D

	const HIDE_DISTANCE := 0.3
	const SHAPE_PLAYER := 0

	var ctx: Node
	var player_id: int
	var origin := 0
	var scale_wrapper: Node3D
	var model: Node3D
	var _pets: Array = []

	func _init(context: Node, id: int) -> void:
		ctx = context
		player_id = id

	func _ready() -> void:
		name = "RemotePlayer_%d" % player_id

		scale_wrapper = Node3D.new()
		scale_wrapper.name = "ScaleWrapper"
		add_child(scale_wrapper)

		model = Node3D.new()
		model.name = "Model"
		scale_wrapper.add_child(model)
		ctx.build_shape(model, SHAPE_PLAYER)

	func set_placement(scale_signs: Vector3, origin_id: int) -> void:
		if origin_id != origin:
			origin = origin_id
			var parent: Node3D = ctx.get_origin_transform(origin_id)
			if parent != null and get_parent() != parent:
				if get_parent() != null:
					get_parent().remove_child(self)
				parent.add_child(self)

		if scale_wrapper != null:
			scale_wrapper.scale = scale_signs

	func apply_frame(new_position: Vector3, new_rotation: Quaternion, pet_frames: Dictionary) -> void:
		position = new_position
		quaternion = new_rotation
		_apply_pets(pet_frames)

	func _apply_pets(pet_frames: Dictionary) -> void:
		var count := pet_frames.size()
		while _pets.size() < count:
			var pet = ctx.create_pet(self)
			ctx.add_child(pet)
			_pets.append(pet)
		while _pets.size() > count:
			var pet = _pets.pop_back()
			pet.queue_free()
		for index in range(count):
			var pet = _pets[index]
			pet.apply_transform(pet_frames[index]["position"], pet_frames[index]["rotation"])

	func _process(_delta: float) -> void:
		_update_visibility()

	func _update_visibility() -> void:
		var camera: Node = ctx.get_camera_node()
		if camera == null or model == null or not (camera is Node3D):
			return
		var distance := (camera as Node3D).global_position.distance_to(global_position)
		model.visible = distance >= HIDE_DISTANCE * ctx._units_per_meter


class Pet3D:
	extends Node3D

	const SHAPE_PET := 1
	const HIDE_DISTANCE := 0.3

	var ctx: Node
	var owner_node: Node3D
	var model: Node3D

	func _init(context: Node, pet_owner: Node3D) -> void:
		ctx = context
		owner_node = pet_owner

	func _ready() -> void:
		name = "Pet"
		model = Node3D.new()
		model.name = "PetModel"
		add_child(model)
		ctx.build_shape(model, SHAPE_PET)
		global_position = owner_node.global_position

	func apply_transform(new_position: Vector3, new_rotation: Quaternion) -> void:
		global_position = new_position
		global_basis = Basis(new_rotation)

	func _process(_delta: float) -> void:
		if not is_instance_valid(owner_node):
			queue_free()
			return

		_update_visibility()

	func _update_visibility() -> void:
		var camera: Node = ctx.get_camera_node()
		if camera == null or model == null or not (camera is Node3D):
			return
		var distance := (camera as Node3D).global_position.distance_to(global_position)
		model.visible = distance >= HIDE_DISTANCE * ctx._units_per_meter


class Note3D:
	extends Node3D

	const SHAPE_NOTE_DOT := 3
	const HIDE_DISTANCE := 0.1

	var ctx: Node
	var note_position := Vector3.ZERO
	var note_origin := 0
	var dot: Node3D

	func _init(context: Node) -> void:
		ctx = context

	func _ready() -> void:
		name = "EveryoneNote"

		dot = Node3D.new()
		dot.name = "NoteDot"
		add_child(dot)
		ctx.build_shape(dot, SHAPE_NOTE_DOT)

		_apply_position()

	func set_note_position(new_position: Vector3, origin_id: int) -> void:
		note_position = new_position
		note_origin = origin_id
		if is_inside_tree():
			_apply_position()

	func _apply_position() -> void:
		var parent: Node3D = ctx.get_origin_transform(note_origin)
		if parent != null and get_parent() != parent:
			if get_parent() != null:
				get_parent().remove_child(self)
			parent.add_child(self)
		position = note_position

	func _process(_delta: float) -> void:
		var camera: Node = ctx.get_camera_node()
		if camera == null or dot == null or not (camera is Node3D):
			return
		var distance := (camera as Node3D).global_position.distance_to(global_position)
		dot.visible = distance >= HIDE_DISTANCE * ctx._units_per_meter


class Collectible3D:
	extends Node3D

	const SHAPE_COLLECTIBLE := 2
	const HIDE_DISTANCE := 0.3

	var ctx: Node
	var origin := 0
	var model: Node3D

	func _init(context: Node) -> void:
		ctx = context

	func _ready() -> void:
		name = "EveryoneCollectible"
		model = Node3D.new()
		model.name = "Model"
		add_child(model)
		ctx.build_shape(model, SHAPE_COLLECTIBLE)

	func apply_frame(new_position: Vector3, origin_id: int) -> void:
		if origin_id != origin:
			origin = origin_id
			var parent: Node3D = ctx.get_origin_transform(origin_id)
			if parent != null and get_parent() != parent:
				if get_parent() != null:
					get_parent().remove_child(self)
				parent.add_child(self)

		position = new_position

	func _process(delta: float) -> void:
		if model != null:
			model.rotate_y(deg_to_rad(50.0) * delta)
			model.rotate_object_local(Vector3.RIGHT, deg_to_rad(30.0) * delta)

		var camera: Node = ctx.get_camera_node()
		if camera == null or model == null or not (camera is Node3D):
			return
		var distance := (camera as Node3D).global_position.distance_to(global_position)
		model.visible = distance >= HIDE_DISTANCE * ctx._units_per_meter


class OriginManager:
	const SEARCH_ORIGIN := 2

	var ctx: Node
	var client: Object
	var origins := {}
	var current_id := 0
	var current: Node3D = null
	var uses_origins := false

	func _init(context: Node, native_client: Object) -> void:
		ctx = context
		client = native_client

	func refresh() -> void:
		origins.clear()
		client.clear_origins()
		var found := []
		if client.object_search_count(SEARCH_ORIGIN, true) > 0:
			found = ctx._find_objects(SEARCH_ORIGIN)
		for node in found:
			if node is Node3D:
				var origin_id: int = client.origin_id(String(node.get_path()))
				origins[origin_id] = node
				client.set_origin_transform(origin_id, node.global_position, node.global_basis.get_rotation_quaternion())
		uses_origins = origins.size() > 0
		if not origins.has(current_id):
			current = null
			current_id = 0

	func check(local_player: Node) -> void:
		if not uses_origins or not (local_player is Node3D):
			current = null
			current_id = 0
			return

		var player_position := (local_player as Node3D).global_position
		var closest_id := 0
		var closest_distance := 0.0
		var found := false

		for origin_id in origins:
			var origin: Node3D = origins[origin_id]
			var distance := origin.global_position.distance_to(player_position)
			if not found or distance < closest_distance:
				closest_id = origin_id
				closest_distance = distance
				found = true

		if found:
			current_id = closest_id
			current = origins[closest_id]

	func to_local_position(position: Vector3) -> Vector3:
		if current == null:
			return position
		return current.global_transform.affine_inverse() * position

	func to_local_rotation(rotation: Quaternion) -> Quaternion:
		if current == null:
			return rotation
		return (current.global_basis.inverse() * Basis(rotation)).get_rotation_quaternion()

	func get_transform(origin_id: int) -> Node3D:
		return origins.get(origin_id)
