extends Node
# Tabesh cheats for Brotato (Godot 3). Loaded by the override.cfg Tabesh puts
# next to the game; removed again by the Cheats switch in Tabesh.
#
# state.json, beside this script, says what is switched on. Tabesh writes it,
# and so do the hotkeys below. status.json tells Tabesh the game is listening.
# Everything of the game is looked up by name and checked first, so a game
# update can at worst stop a cheat from working.

const INFINITE := 999999
const HOTKEYS := {KEY_F1: "god", KEY_F2: "materials", KEY_F4: "one_hit", KEY_F5: "magnet", KEY_F6: "freeze_timer"}
const HOTKEY_ACTIONS := {KEY_F3: ["gold", 1000], KEY_F7: ["end_wave", 0], KEY_F8: ["level", 1]}
const NAMES := {
	"god": "God mode",
	"materials": "Infinite materials",
	"one_hit": "One hit kills",
	"magnet": "Magnet",
	"freeze_timer": "Frozen wave timer",
}

var _dir := ""
var _text := ""
var _state := {}
var _done := 0.0
var _poll := 0.0
var _beat := 0.0
var _label: Label
var _label_time := 0.0

# What is currently changed in the game, to put back.
var _was_god := false
var _was_fast := false
var _was_frozen := false
var _was_time_scaled := false
var _gold_seen := []
var _scene_id := 0
var _ending_scene := 0


func _ready() -> void:
	pause_mode = Node.PAUSE_MODE_PROCESS
	_dir = get_script().resource_path.get_base_dir()
	var layer := CanvasLayer.new()
	layer.layer = 127
	add_child(layer)
	_label = Label.new()
	_label.rect_position = Vector2(24, 24)
	_label.rect_scale = Vector2(2, 2)
	_label.add_color_override("font_color", Color(1.0, 0.85, 0.2))
	_label.add_color_override("font_color_shadow", Color(0, 0, 0))
	_label.visible = false
	layer.add_child(_label)
	_read(true)
	if _on("enabled"):
		_say("Tabesh cheats ready  (F1-F8)")
	_write_status()


func _process(delta: float) -> void:
	_poll += delta / max(Engine.time_scale, 0.01)
	if _poll >= 0.25:
		_poll = 0.0
		_read(false)
	_beat += delta / max(Engine.time_scale, 0.01)
	if _beat >= 1.0:
		_beat = 0.0
		_write_status()
	if _label.visible:
		_label_time -= delta / max(Engine.time_scale, 0.01)
		_label.visible = _label_time > 0.0
	_apply()


func _physics_process(_delta: float) -> void:
	_apply()


func _input(event) -> void:
	if not (event is InputEventKey) or not event.pressed or event.echo or not _on("enabled"):
		return
	if HOTKEYS.has(event.scancode):
		var key: String = HOTKEYS[event.scancode]
		_state[key] = not _on(key)
		_say("%s: %s" % [NAMES[key], "ON" if _on(key) else "OFF"])
		_write_state()
	elif HOTKEY_ACTIONS.has(event.scancode):
		var action: Array = HOTKEY_ACTIONS[event.scancode]
		_run(action[0], action[1])


# ---------------- state ----------------


func _on(key: String) -> bool:
	return _state.get(key, false) == true


func _number(key: String) -> float:
	var value = _state.get(key, 1.0)
	return float(value) if typeof(value) in [TYPE_INT, TYPE_REAL] else 1.0


func _read(first: bool) -> void:
	var path := _dir.plus_file("state.json")
	var file := File.new()
	if not file.file_exists(path):
		# Switched off in Tabesh: put the game back as it was.
		_state = {}
		_text = ""
		return
	if file.open(path, File.READ) != OK:
		return
	var text := file.get_as_text()
	file.close()
	if text == _text:
		return
	var parsed := JSON.parse(text)
	if parsed.error != OK or typeof(parsed.result) != TYPE_DICTIONARY:
		return
	var before := _state
	_text = text
	_state = parsed.result
	var actions = _state.get("actions", [])
	if typeof(actions) != TYPE_ARRAY:
		actions = []
	for action in actions:
		if typeof(action) != TYPE_DICTIONARY:
			continue
		var seq := float(action.get("seq", 0))
		if seq <= _done:
			continue
		_done = seq
		# Buttons pressed before the game started are not replayed.
		if not first and _on("enabled"):
			_run(str(action.get("id", "")), int(action.get("value", 0)))
	if not first:
		for key in NAMES:
			if (before.get(key, false) == true) != _on(key):
				_say("%s: %s" % [NAMES[key], "ON" if _on(key) else "OFF"])


func _write_state() -> void:
	var copy := _state.duplicate()
	copy["actions"] = []
	_text = to_json(copy)
	_store("state.json", _text)


func _write_status() -> void:
	_store(
		"status.json",
		to_json(
			{
				"time": OS.get_unix_time(),
				"in_run": _in_run(),
				"in_wave": _wave() != null,
			}
		)
	)


func _store(name: String, text: String) -> void:
	var file := File.new()
	if file.open(_dir.plus_file(name), File.WRITE) == OK:
		file.store_string(text)
		file.close()


# ---------------- the game ----------------


func _run_data() -> Node:
	return get_node_or_null("/root/RunData")


func _wave() -> Node:
	var scene := get_tree().current_scene
	if scene != null and "_players" in scene and "_wave_timer" in scene:
		return scene
	return null


func _in_run() -> bool:
	if _wave() != null:
		return true
	var scene := get_tree().current_scene
	return scene != null and scene.filename.begins_with("res://ui/menus/shop/")


func _player_count() -> int:
	var run := _run_data()
	if run == null or not run.has_method("get_player_count"):
		return 0
	return run.get_player_count()


func _players() -> Array:
	var wave := _wave()
	var alive := []
	if wave == null:
		return alive
	for player in wave._players:
		if not is_instance_valid(player) or ("dead" in player and player.dead):
			continue
		if "cleaning_up" in player and player.cleaning_up:
			continue
		alive.append(player)
	return alive


func _enemies() -> Array:
	var wave := _wave()
	var found := []
	if wave == null or not ("_entity_spawner" in wave) or wave._entity_spawner == null:
		return found
	var spawner = wave._entity_spawner
	for list in ["enemies", "bosses"]:
		if list in spawner:
			for enemy in spawner.get(list):
				if is_instance_valid(enemy) and not ("dead" in enemy and enemy.dead):
					found.append(enemy)
	return found


func _apply() -> void:
	var enabled := _on("enabled")
	_apply_god(enabled and _on("god"))
	_apply_speed(_number("speed") if enabled else 1.0)
	_apply_timer(enabled and _on("freeze_timer"))
	_apply_time_scale(_number("game_speed") if enabled else 1.0)
	_apply_materials(enabled)
	if enabled and _on("magnet"):
		_apply_magnet()
	if enabled and _on("one_hit"):
		for enemy in _enemies():
			if "current_stats" in enemy and enemy.current_stats.health > 1:
				enemy.current_stats.health = 1


func _apply_god(on: bool) -> void:
	if not on and not _was_god:
		return
	_was_god = on
	var run := _run_data()
	if run != null and "invulnerable" in run:
		run.invulnerable = on
	for player in _players():
		if not on:
			if player.has_method("enable_hurtbox"):
				player.enable_hurtbox()
			continue
		if player.has_method("disable_hurtbox"):
			player.disable_hurtbox()
		if "current_stats" in player and player.current_stats.health < player.max_stats.health:
			player.current_stats.health = player.max_stats.health
			player.emit_signal(
				"health_updated", player, player.current_stats.health, player.max_stats.health
			)


func _apply_speed(factor: float) -> void:
	if factor == 1.0 and not _was_fast:
		return
	_was_fast = factor != 1.0
	for player in _players():
		if "current_stats" in player:
			player.current_stats.speed = int(player.max_stats.speed * factor)


func _apply_timer(on: bool) -> void:
	var wave := _wave()
	if wave == null:
		_was_frozen = false
		return
	# A wave told to end must be allowed to run out.
	if wave.get_instance_id() == _ending_scene:
		on = false
	if on or _was_frozen:
		wave._wave_timer.paused = on
		_was_frozen = on


func _apply_time_scale(factor: float) -> void:
	factor = clamp(factor, 0.25, 4.0)
	if factor != 1.0 and _wave() != null and not get_tree().paused:
		Engine.time_scale = factor
		_was_time_scaled = true
	elif _was_time_scaled:
		Engine.time_scale = 1.0
		_was_time_scaled = false


func _apply_materials(enabled: bool) -> void:
	var run := _run_data()
	var scene := get_tree().current_scene
	var id := scene.get_instance_id() if scene != null else 0
	if id != _scene_id:
		_scene_id = id
		_gold_seen = []
	if run == null or not enabled or not _in_run() or not run.has_method("add_gold"):
		_gold_seen = []
		return
	var infinite := _on("materials")
	var factor := int(clamp(_number("multiplier"), 1.0, 100.0))
	var seen := []
	for i in _player_count():
		var gold: int = run.get_player_gold(i)
		if infinite:
			if gold < INFINITE:
				run.add_gold(INFINITE - gold, i)
		elif factor > 1 and _wave() != null and i < _gold_seen.size() and gold > _gold_seen[i]:
			run.add_gold((gold - _gold_seen[i]) * (factor - 1), i)
		seen.append(run.get_player_gold(i))
	_gold_seen = seen


# Pulls materials and fruit on the ground to a player.
func _apply_magnet() -> void:
	var wave := _wave()
	var players := _players()
	if wave == null or players.empty():
		return
	for list in ["_active_golds", "_consumables"]:
		if not (list in wave):
			continue
		for item in wave.get(list):
			if not is_instance_valid(item) or item.attracted_by != null:
				continue
			if item.has_method("has_damage_effect") and item.has_damage_effect():
				continue
			item.attracted_by = players[0]
			item.set_physics_process(true)


func _legendary(list_name: String) -> Array:
	var found := []
	var items := get_node_or_null("/root/ItemService")
	if items == null or not (list_name in items):
		return found
	for item in items.get(list_name):
		if item.tier == 3:
			found.append(item)
	return found


func _give_items(run: Node, count: int) -> void:
	if not run.has_method("add_item") or not run.has_method("get_remaining_max_nb_item"):
		return
	var pool := _legendary("items")
	for i in _player_count():
		for _n in count:
			# Some items may only be held so many times.
			var open := []
			for item in pool:
				if run.get_remaining_max_nb_item(item, i) > 0:
					open.append(item)
			if open.empty():
				break
			run.add_item(open[randi() % open.size()], i)
	_say("+%d legendary items" % count)


func _give_weapon(run: Node) -> void:
	if not run.has_method("add_weapon") or not run.has_method("has_weapon_slot_available"):
		return
	var added := 0
	for i in _player_count():
		var open := []
		for weapon in _legendary("weapons"):
			if run.has_weapon_slot_available(weapon, i):
				open.append(weapon)
		if not open.empty():
			run.add_weapon(open[randi() % open.size()], i)
			added += 1
	_say("Legendary weapon added" if added > 0 else "No free weapon slot")


func _add_weapon_slot(run: Node, count: int) -> void:
	if not run.has_method("get_player_effects"):
		return
	var key = _stat_key("weapon_slot")
	for i in _player_count():
		var effects: Dictionary = run.get_player_effects(i)
		if effects.has(key):
			effects[key] += count
			_say("+%d weapon slot" % count)


# ---------------- one-off actions ----------------


func _stat_key(name: String):
	var keys := get_node_or_null("/root/Keys")
	if keys != null and keys.has_method("generate_hash"):
		return keys.generate_hash(name)
	return name


func _run(id: String, value: int) -> void:
	var run := _run_data()
	if run == null or not _in_run():
		_say("Start a run first")
		return
	var wave := _wave()
	if id == "gold":
		for i in _player_count():
			run.add_gold(value, i)
		# Not to be multiplied as if picked up.
		_gold_seen = []
		_say("+%d materials" % value)
	elif id == "items":
		_give_items(run, int(clamp(value, 1, 20)))
	elif id == "weapon":
		_give_weapon(run)
	elif id == "slot":
		_add_weapon_slot(run, int(clamp(value, 1, 6)))
	elif id.begins_with("stat_"):
		if not run.has_method("add_stat"):
			return
		for i in _player_count():
			run.add_stat(_stat_key(id), value, i)
		_say("%s +%d" % [id.substr(5).capitalize(), value])
	elif wave == null:
		_say("Only during a wave")
	elif id == "level":
		if not run.has_method("level_up"):
			return
		for i in _player_count():
			for _n in value:
				run.level_up(i)
		_say("+%d level, choose upgrades after the wave" % value)
	elif id == "kill_all":
		for enemy in _enemies():
			if enemy.has_method("die"):
				enemy.die()
		_say("Enemies killed")
	elif id == "end_wave":
		_ending_scene = wave.get_instance_id()
		wave._wave_timer.paused = false
		wave._wave_timer.start(0.1)
		_say("Wave ended")


func _say(text: String) -> void:
	print("[Tabesh] " + text)
	_label.text = text
	_label.visible = true
	_label_time = 2.5
