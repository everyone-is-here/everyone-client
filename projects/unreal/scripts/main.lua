local PREFIX = "[everyone-ue] "

local function log(message, ...)
  if select("#", ...) > 0 then
    message = string.format(message, ...)
  end
  print(PREFIX .. tostring(message))
end

local source = debug.getinfo(1, "S").source or ""
local script_path = source:gsub("^@", "")
local scripts_dir = script_path:match("^(.*)[/\\][^/\\]+$") or "."
local mod_dir = scripts_dir:match("^(.*)[/\\][^/\\]+$") or scripts_dir
local log_path = mod_dir .. "\\everyone-library.log"

local function load_native_module()
  local ok, module = pcall(require, "everyone_lua")
  if ok then
    return module
  end

  log("require(everyone_lua) failed: %s", tostring(module))
  local dll_path = scripts_dir .. "\\native\\win-x64\\everyone_lua.dll"
  log("trying package.loadlib(%s)", dll_path)
  local loader, error_message =
    package.loadlib(dll_path, "luaopen_everyone_lua")
  if not loader then
    log("FAILED to load native module: %s", tostring(error_message))
    return nil
  end

  local loaded_ok, loaded = pcall(loader)
  if not loaded_ok then
    log("FAILED luaopen_everyone_lua: %s", tostring(loaded))
    return nil
  end
  return loaded
end

local everyone = load_native_module()
if not everyone then
  return
end

local ping_ok, message, version, number_size, integer_size, handle, exports_ok =
  pcall(everyone.ping)
if not ping_ok then
  log("FAILED native ping: %s", tostring(message))
  return
end
log(
  "native module ready: %s; shim=%s lua=%s number=%s integer=%s handle=%s exports=%s",
  tostring(message), tostring(everyone.version), tostring(version),
  tostring(number_size), tostring(integer_size), tostring(handle),
  tostring(exports_ok))

local start_ok, start_error = pcall(everyone.start, "127.0.0.1", log_path)
if not start_ok then
  log("FAILED native start: %s", tostring(start_error))
  return
end

local config_ok, config_error = pcall(function()
  everyone.set_engine_space(100, 0, 1, 0, 1, 0, 0, 0, 0, 1)
  everyone.set_overlay_rendering(1)
end)
if not config_ok then
  log("FAILED native configuration: %s", tostring(config_error))
  return
end

local helpers_ok, UEHelpers = pcall(require, "UEHelpers")
if not helpers_ok then
  log("UEHelpers unavailable: %s", tostring(UEHelpers))
  UEHelpers = nil
end

local ORIGIN_CHECK_INTERVAL = 3.0
local OBJECT_CHECK_INTERVAL = 1.0

local SEARCH_LOCAL_PLAYER = 0
local SEARCH_MAIN_CAMERA = 1
local SEARCH_ORIGIN = 2

-- Reserved component value: resolve to the same object used for rendering the
-- main camera (configured MainCamera actor, else the PlayerCameraManager).
local MAIN_CAMERA_QUERY = "<MainCamera>"

-- Reserved component value: use the engine's default player object (the pawn).
local PLAYER_QUERY = "<Player>"

local state = {
  controller = nil,
  camera_manager = nil,
  world = nil,
  statics = nil,
  statics_checked = false,
  level = nil,
  scene = nil,
  scene_sent = false,
  origins = {},
  current_origin = 0,
  actors = {},
  actors_time = -OBJECT_CHECK_INTERVAL,
  searched = false,
  search_check_time = 0,
  origin_check_time = -ORIGIN_CHECK_INTERVAL,
  local_player = nil,
  main_camera = nil,
  player_anchor = nil,
  auto_mode = nil,
  search_configured = nil,
  errors = {},
}

local function log_once(key, message, ...)
  if state.errors[key] then
    return
  end
  state.errors[key] = true
  log(message, ...)
end

local function controller()
  if state.controller and state.controller:IsValid() then
    return state.controller
  end

  state.controller = FindFirstOf("PlayerController")
  if state.controller and state.controller:IsValid() then
    log("controller: %s", state.controller:GetFullName())
    return state.controller
  end

  state.controller = nil
  return nil
end

local function camera_manager()
  if state.camera_manager and state.camera_manager:IsValid() then
    return state.camera_manager
  end

  state.camera_manager = FindFirstOf("PlayerCameraManager")
  if state.camera_manager and state.camera_manager:IsValid() then
    return state.camera_manager
  end

  state.camera_manager = nil
  return nil
end

local function quaternion(rotation)
  local pitch = math.rad(rotation.Pitch) * 0.5
  local yaw = math.rad(rotation.Yaw) * 0.5
  local roll = math.rad(rotation.Roll) * 0.5
  local sp, cp = math.sin(pitch), math.cos(pitch)
  local sy, cy = math.sin(yaw), math.cos(yaw)
  local sr, cr = math.sin(roll), math.cos(roll)

  return {
    x = cr * sp * sy - sr * cp * cy,
    y = -cr * sp * cy - sr * cp * sy,
    z = cr * cp * sy - sr * sp * cy,
    w = cr * cp * cy + sr * sp * sy,
  }
end

local function quat_multiply(a, b)
  return {
    x = a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
    y = a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
    z = a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
    w = a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
  }
end

local function quat_inverse(q)
  return { x = -q.x, y = -q.y, z = -q.z, w = q.w }
end

local function rotate(q, v)
  local uvx = q.y * v.z - q.z * v.y
  local uvy = q.z * v.x - q.x * v.z
  local uvz = q.x * v.y - q.y * v.x
  local uuvx = q.y * uvz - q.z * uvy
  local uuvy = q.z * uvx - q.x * uvz
  local uuvz = q.x * uvy - q.y * uvx
  return {
    x = v.x + 2.0 * (q.w * uvx + uuvx),
    y = v.y + 2.0 * (q.w * uvy + uuvy),
    z = v.z + 2.0 * (q.w * uvz + uuvz),
  }
end

local function closest_origin(position)
  local closest_id = 0
  local closest_distance = nil
  for origin_id, origin in pairs(state.origins) do
    local dx = origin.position.X - position.X
    local dy = origin.position.Y - position.Y
    local dz = origin.position.Z - position.Z
    local distance = dx * dx + dy * dy + dz * dz
    if closest_distance == nil or distance < closest_distance then
      closest_id = origin_id
      closest_distance = distance
    end
  end
  return closest_id
end

local function to_origin_space(position, rotation)
  local origin = state.origins[state.current_origin]
  if not origin then
    return { x = position.X, y = position.Y, z = position.Z }, rotation
  end
  local inverse = quat_inverse(origin.rotation)
  local local_position = rotate(inverse, {
    x = position.X - origin.position.X,
    y = position.Y - origin.position.Y,
    z = position.Z - origin.position.Z,
  })
  return local_position, quat_multiply(inverse, rotation)
end

local function object_queries(kind, include)
  local result = {}
  local flag = include and 1 or 0
  local count = everyone.object_search_count(kind, flag)
  for index = 0, count - 1 do
    local query = everyone.object_search_query(kind, flag, index)
    if query then
      result[#result + 1] = query
    end
  end
  return result
end

local function class_name_of(actor)
  local class_ok, actor_class = pcall(function()
    return actor:GetClass()
  end)
  if not class_ok or not actor_class then
    return ""
  end
  local name_ok, name = pcall(function()
    return actor_class:GetName()
  end)
  if not name_ok or not name then
    return ""
  end
  if type(name) ~= "string" then
    name = name:ToString()
  end
  return name
end

local function object_name_of(actor)
  local ok, name = pcall(function()
    return actor:GetName()
  end)
  if not ok or not name then
    return ""
  end
  if type(name) ~= "string" then
    name = name:ToString()
  end
  return name
end

local function text_of(value)
  if type(value) == "string" then
    return value
  end
  if value == nil then
    return ""
  end
  local ok, text = pcall(function()
    return value:ToString()
  end)
  if ok and text ~= nil then
    return type(text) == "string" and text or tostring(text)
  end
  return tostring(value)
end

local function actor_tags(actor)
  local result = {}
  local ok, tags = pcall(function()
    return actor.Tags
  end)
  if not ok or not tags then
    return result
  end
  local count_ok, count = pcall(function()
    return tags:GetArrayNum()
  end)
  if not count_ok or not count then
    return result
  end
  for index = 1, count do
    local tag_ok, tag = pcall(function()
      return tags[index]
    end)
    if tag_ok and tag ~= nil then
      local text = text_of(tag)
      if text ~= "" then
        result[#result + 1] = text
      end
    end
  end
  return result
end

local function actor_has_tag(actor, tag)
  -- ActorHasTag expects an FName and crashes with a plain Lua string on some
  -- UE4SS builds, so compare against the actor's tag list instead.
  for _, actor_tag in ipairs(actor_tags(actor)) do
    if actor_tag == tag then
      return true
    end
  end
  return false
end

local function actor_is_class(actor, component)
  if class_name_of(actor) == component then
    return true
  end
  local ok, result = pcall(function()
    return actor:IsA(component)
  end)
  return ok and result == true
end

local function actor_matches(actor, query)
  if query.component ~= "" and not actor_is_class(actor, query.component) then
    return false
  end
  if query.tag ~= "" and not actor_has_tag(actor, query.tag) then
    return false
  end
  if query.object_name ~= ""
      and object_name_of(actor):lower() ~= query.object_name:lower() then
    return false
  end
  return true
end

local function actor_excluded(actor, exclude)
  for _, query in ipairs(exclude) do
    if query.component ~= "" and actor_is_class(actor, query.component) then
      return true
    end
    if query.tag ~= "" and actor_has_tag(actor, query.tag) then
      return true
    end
    if query.object_name ~= ""
        and object_name_of(actor):lower() == query.object_name:lower() then
      return true
    end
  end
  return false
end

local refresh_actors

local function search_objects(kind)
  local result = {}
  local include = object_queries(kind, true)
  if #include == 0 then
    return result
  end
  local now = os.clock()
  if now - state.actors_time >= OBJECT_CHECK_INTERVAL then
    refresh_actors()
  end
  local exclude = object_queries(kind, false)
  for _, query in ipairs(include) do
    for _, actor in ipairs(state.actors) do
      if actor:IsValid() and actor_matches(actor, query)
          and not actor_excluded(actor, exclude) then
        result[#result + 1] = actor
      end
    end
  end
  return result
end

local function actor_matches_kind(actor, kind)
  if not actor or not actor:IsValid() then
    return false
  end
  local include = object_queries(kind, true)
  local exclude = object_queries(kind, false)
  for _, query in ipairs(include) do
    if actor_matches(actor, query) and not actor_excluded(actor, exclude) then
      return true
    end
  end
  return false
end

local function search_one(kind, previous)
  if actor_matches_kind(previous, kind) then
    return previous
  end
  local objects = search_objects(kind)
  return objects[1]
end

function refresh_actors()
  if type(FindAllOf) ~= "function" then
    log_once("actors", "FindAllOf unavailable; object search disabled")
    return
  end
  local ok, actors = pcall(FindAllOf, "Actor")
  if not ok or not actors then
    log_once("actors", "failed to list actors: %s", tostring(actors))
    return
  end
  state.actors = actors
  state.actors_time = os.clock()
end

local function local_player_special(kind)
  for _, query in ipairs(object_queries(kind, true)) do
    if query.component == MAIN_CAMERA_QUERY then
      return "camera"
    end
    if query.component == PLAYER_QUERY then
      return "player"
    end
  end
  return nil
end

local function configured_camera_actor()
  local configured = state.main_camera
  if not configured or not configured:IsValid() then
    return nil
  end
  -- Only actors that actually expose a camera can be the MainCamera config.
  local ok = pcall(function()
    return configured:GetCameraLocation()
  end)
  if ok then
    return configured
  end
  return nil
end

local function main_camera_object()
  return configured_camera_actor() or camera_manager()
end

-- Returns true for a first person camera, false for third person, nil when the
-- game gives us no clear signal.
local function is_first_person_camera(pc)
  local pawn = pc and pc.Pawn
  local manager = camera_manager()
  if not pawn or not pawn:IsValid() or not manager then
    return nil
  end
  local ok, camera_location, pawn_location = pcall(function()
    return manager:GetCameraLocation(), pawn:K2_GetActorLocation()
  end)
  if not ok or not camera_location or not pawn_location then
    return nil
  end
  local dx = camera_location.X - pawn_location.X
  local dy = camera_location.Y - pawn_location.Y
  local dz = camera_location.Z - pawn_location.Z
  local horizontal = math.sqrt(dx * dx + dy * dy)
  -- Unreal world units are centimetres (engine space is set to 100 per meter).
  -- First person cameras sit on the pawn; third person cameras trail behind it.
  if horizontal < 60 and dz > -50 and dz < 200 then
    return true
  end
  if horizontal >= 120 then
    return false
  end
  return nil
end

local function camera_mode_name()
  local first_person = is_first_person_camera(controller())
  if first_person == true then
    return "first person"
  end
  if first_person == false then
    return "third person"
  end
  return "unknown"
end

local function report_camera_mode(first_person)
  local code = -1
  local mode = "unknown"
  if first_person == true then
    code = 1
    mode = "first person"
  elseif first_person == false then
    code = 0
    mode = "third person"
  end
  if state.auto_mode ~= mode then
    state.auto_mode = mode
    log("auto player detection: %s", mode)
    local ok, error_message = pcall(everyone.set_camera_mode, code)
    if not ok then
      log_once("camera_mode", "set_camera_mode failed: %s",
               tostring(error_message))
    end
  end
  return first_person
end

local function refresh_searches()
  state.main_camera = search_one(SEARCH_MAIN_CAMERA, state.main_camera)
  local first_person = report_camera_mode(is_first_person_camera(controller()))
  local special = local_player_special(SEARCH_LOCAL_PLAYER)
  if special == "camera" then
    -- Same object update_camera renders from, so the player pose and the
    -- rendered camera can never disagree.
    state.local_player = main_camera_object()
  elseif special == "player" then
    -- Leaving it unset makes update_player fall back to the player pawn.
    state.local_player = nil
  elseif #object_queries(SEARCH_LOCAL_PLAYER, true) > 0 then
    state.local_player = search_one(SEARCH_LOCAL_PLAYER, state.local_player)
  elseif first_person == true then
    -- Auto preset, first person: anchor the player on the rendered camera.
    state.local_player = main_camera_object()
  else
    -- Auto preset, third person (or unknown): fall back to the player pawn.
    state.local_player = nil
  end

  local anchor = "pawn"
  if state.local_player and state.local_player:IsValid() then
    anchor = class_name_of(state.local_player)
  end
  if state.player_anchor ~= anchor then
    state.player_anchor = anchor
    log("player anchor: %s", anchor)
  end
end

local function actor_full_name(actor)
  local ok, name = pcall(function()
    return actor:GetFullName()
  end)
  if not ok or not name then
    return ""
  end
  return text_of(name)
end

local function actor_location(actor)
  local ok, location = pcall(function()
    return actor:K2_GetActorLocation()
  end)
  if not ok or not location then
    return nil
  end
  return { x = location.X, y = location.Y, z = location.Z }
end

local function actor_rotation(actor)
  local ok, rotation = pcall(function()
    return actor:K2_GetActorRotation()
  end)
  if not ok or not rotation then
    return nil
  end
  return { pitch = rotation.Pitch, yaw = rotation.Yaw, roll = rotation.Roll }
end

local function actor_summary(actor)
  if actor == nil or not actor:IsValid() then
    return nil
  end
  local class_name = class_name_of(actor)
  local tags = actor_tags(actor)
  return {
    name = object_name_of(actor),
    path = actor_full_name(actor),
    class = class_name,
    tags = tags,
    groups = tags,
    components = { class_name },
    location = actor_location(actor),
    rotation = actor_rotation(actor),
  }
end

local function json_escape(value)
  local text = tostring(value)
  text = text:gsub("\\", "\\\\")
  text = text:gsub('"', '\\"')
  text = text:gsub("\n", "\\n")
  text = text:gsub("\r", "\\r")
  text = text:gsub("\t", "\\t")
  text = text:gsub("[%z\1-\31]", function(character)
    return string.format("\\u%04x", string.byte(character))
  end)
  return '"' .. text .. '"'
end

local function is_array(value)
  local count = 0
  for key in pairs(value) do
    if type(key) ~= "number" then
      return false
    end
    count = count + 1
  end
  return count == #value
end

local function json_encode(value)
  local kind = type(value)
  if value == nil then
    return "null"
  elseif kind == "boolean" then
    return value and "true" or "false"
  elseif kind == "number" then
    if value ~= value or value == math.huge or value == -math.huge then
      return "null"
 end
    return tostring(value)
  elseif kind == "string" then
    return json_escape(value)
  elseif kind == "table" then
    local parts = {}
    if is_array(value) then
      for _, entry in ipairs(value) do
        parts[#parts + 1] = json_encode(entry)
      end
      return "[" .. table.concat(parts, ",") .. "]"
    end
    for key, entry in pairs(value) do
      if type(key) == "string" then
        parts[#parts + 1] = json_escape(key) .. ":" .. json_encode(entry)
      end
    end
    return "{" .. table.concat(parts, ",") .. "}"
  end
  return "null"
end

local function inspection_queries(request_id, include)
  local result = {}
  local flag = include and 1 or 0
  local count = everyone.inspection_query_count(request_id, flag)
  for index = 0, count - 1 do
    local query = everyone.inspection_query(request_id, flag, index)
    if query then
      result[#result + 1] = query
    end
  end
  return result
end

local function inspect_game()
  refresh_actors()
  refresh_searches()
  local actors = {}
  local count = #state.actors
  local limit = math.min(count, 2000)
  for index = 1, limit do
    local summary = actor_summary(state.actors[index])
    if summary ~= nil then
      actors[#actors + 1] = summary
    end
  end
  return {
    engine = "unreal",
    capabilities = {
      scenes = false,
      actors = true,
      actor_classes = true,
      actor_tags = true,
      actor_transforms = true,
      component_hierarchy = false,
      child_paths = false,
    },
    actor_count = count,
    actors_truncated = count > limit,
    actors = actors,
    player = actor_summary(state.local_player),
    camera = actor_summary(state.main_camera),
    camera_mode = camera_mode_name(),
    player_search = {
      include = object_queries(SEARCH_LOCAL_PLAYER, true),
      exclude = object_queries(SEARCH_LOCAL_PLAYER, false),
    },
    camera_search = {
      include = object_queries(SEARCH_MAIN_CAMERA, true),
      exclude = object_queries(SEARCH_MAIN_CAMERA, false),
    },
    limitations = {
      "Unreal exposes actor-level inspection only; component hierarchies are unavailable.",
      "ChildPath is ignored by the Unreal search, so use actor-level configs.",
    },
  }
end

local function inspect_search(request_id)
  refresh_actors()
  local include = inspection_queries(request_id, true)
  local exclude = inspection_queries(request_id, false)
  local match_limit = everyone.inspection_limit(request_id)
  if match_limit <= 0 then
    match_limit = 200
  end
  local matches = {}
  local seen = {}
  local truncated = false
  for _, query in ipairs(include) do
    for _, actor in ipairs(state.actors) do
      if actor:IsValid() and actor_matches(actor, query)
          and not actor_excluded(actor, exclude) then
        local path = actor_full_name(actor)
        if not seen[path] then
          seen[path] = true
          local summary = actor_summary(actor)
          if query.child_path ~= "" then
            summary.child_path = query.child_path
            summary.child_path_ignored = true
          end
          matches[#matches + 1] = summary
          if #matches >= match_limit then
            truncated = true
            break
          end
        end
      end
      if truncated then
        break
      end
    end
  end
  return {
    engine = "unreal",
    matches = matches,
    truncated = truncated,
    limitations = {
      "Unreal search is actor-level only. ChildPath is ignored.",
      "Component hierarchy inspection is unavailable; component queries match actor classes.",
    },
  }
end

local function refresh_origins()
  everyone.clear_origins()
  state.origins = {}
  state.current_origin = 0

  if #object_queries(SEARCH_ORIGIN, true) == 0 then
    return
  end

  local found = search_objects(SEARCH_ORIGIN)

  for _, actor in ipairs(found) do
    local path_ok, path = pcall(function()
      return actor:GetFullName()
    end)
    if path_ok and path then
      if type(path) ~= "string" then
        path = path:ToString()
      end
      local origin_id = everyone.origin_id(path)
      local location = actor:K2_GetActorLocation()
      local rotation = quaternion(actor:K2_GetActorRotation())
      everyone.set_origin_transform(origin_id, location.X, location.Y,
                                    location.Z, rotation.x, rotation.y,
                                    rotation.z, rotation.w)
      state.origins[origin_id] = {
        position = location,
        rotation = rotation,
      }
    end
  end
end

local function fnv1a(text)
  local hash = 2166136261
  for index = 1, #text do
    hash = hash ~ text:byte(index)
    hash = (hash * 16777619) & 0xFFFFFFFF
  end
  if hash >= 0x80000000 then
    hash = hash - 0x100000000
  end
  return hash
end

local function gameplay_statics()
  if state.statics_checked then
    return state.statics
  end
  state.statics_checked = true

  if UEHelpers and UEHelpers.GetGameplayStatics then
    local ok, statics = pcall(UEHelpers.GetGameplayStatics)
    if ok and statics and statics:IsValid() then
      state.statics = statics
    end
  end

  return state.statics
end

local function level_name(world)
  local statics = gameplay_statics()
  if statics then
    local ok, name = pcall(function()
      return statics:GetCurrentLevelName(world, true)
    end)
    if ok and name then
      if type(name) ~= "string" then
        name = name:ToString()
      end
      if type(name) == "string" and #name > 0 then
        return name
      end
    end
  end

  local ok, name = pcall(function()
    return world:GetFullName()
  end)
  if ok and name then
    if type(name) ~= "string" then
      name = name:ToString()
    end
    return name
  end

  return nil
end

local function player_pose(player_actor)
  -- The PlayerCameraManager has no meaningful actor transform, so a camera
  -- preset uses its view transform instead.
  if class_name_of(player_actor) == "PlayerCameraManager" then
    local location = player_actor:GetCameraLocation()
    local rotation = player_actor:GetCameraRotation()
    return location, quaternion(rotation), { 1, 1, 1 }
  end
  local location = player_actor:K2_GetActorLocation()
  local rotation = player_actor:K2_GetActorRotation()
  local scale = player_actor:GetActorScale3D()
  local scale_signs = {
    scale.Y < 0 and -1 or 1,
    scale.Z < 0 and -1 or 1,
    scale.X < 0 and -1 or 1,
  }
  return location, quaternion(rotation), scale_signs
end

local function update_player(pc)
  local pawn = pc.Pawn
  if not pawn or not pawn:IsValid() then
    return
  end

  local player_actor = state.local_player
  if not player_actor or not player_actor:IsValid() then
    player_actor = pawn
  end

  local location, quat, scale_signs = player_pose(player_actor)
  state.current_origin = closest_origin(location)
  local local_position, local_rotation = to_origin_space(location, quat)
  everyone.set_player_pose(local_position.x, local_position.y,
                           local_position.z, local_rotation.x,
                           local_rotation.y, local_rotation.z,
                           local_rotation.w)

  local world = pc:GetWorld()
  if not world or not world:IsValid() then
    return
  end

  if world ~= state.world then
    state.world = world
    state.level = nil
    state.scene = nil
    state.scene_sent = false
    state.origin_check_time = -ORIGIN_CHECK_INTERVAL
  end

  if state.level == nil then
    local name = level_name(world)
    if name then
      state.level = name
      state.scene = fnv1a(name)
      log("level %s -> scene %d", name, state.scene)
    end
  end

  if state.scene then
    everyone.set_local_scene(state.scene, state.current_origin,
                             scale_signs[1], scale_signs[2], scale_signs[3])
    state.scene_sent = true
  end
end

local function update_camera(pc)
  local camera = main_camera_object()
  if not camera then
    return
  end

  local location = camera:GetCameraLocation()
  local rotation = camera:GetCameraRotation()
  local quat = quaternion(rotation)
  local local_position, local_rotation = to_origin_space(location, quat)
  local fov = math.rad(camera:GetFOVAngle())
  everyone.set_camera(local_position.x, local_position.y, local_position.z,
                      local_rotation.x, local_rotation.y, local_rotation.z,
                      local_rotation.w, 0, 0, fov)
end

local function inspect_list(request_id)
  refresh_actors()
  local offset = math.max(0, everyone.inspection_offset(request_id))
  local limit = everyone.inspection_limit(request_id)
  if limit <= 0 then
    limit = 200
  end
  local total = #state.actors
  local last = math.min(total, offset + limit)
  local objects = {}
  for index = offset + 1, last do
    local summary = actor_summary(state.actors[index])
    if summary ~= nil then
      objects[#objects + 1] = summary
    end
  end
  return {
    engine = "unreal",
    offset = offset,
    limit = limit,
    total = total,
    next_offset = last < total and last or nil,
    objects = objects,
  }
end

local function dump_actors()
  if type(FindAllOf) ~= "function" then
    log("scene dump unavailable: FindAllOf is missing")
    return
  end

  local ok, actors = pcall(FindAllOf, "Actor")
  if not ok or not actors then
    log("scene dump failed: %s", tostring(actors))
    return
  end

  local lines = {}
  for _, actor in ipairs(actors) do
    if actor:IsValid() then
      local line = string.format("%s [%s]", object_name_of(actor),
                                 class_name_of(actor))
      local tags = actor_tags(actor)
      if #tags > 0 then
        line = line .. " tags=" .. table.concat(tags, ",")
      end
      lines[#lines + 1] = line
    end
  end

  table.sort(lines)
  local copied = everyone.submit_scene_dump(table.concat(lines, "\n"))
  log("dumped %d actors (copied=%s)", #lines, tostring(copied))
end

local function poll_events()
  while true do
    local kind, request_id = everyone.poll_event()
    if kind == nil then
      return
    end
    if kind == 7 then
      local ok, error_message = pcall(dump_actors)
      if not ok then
        log("scene dump error: %s", tostring(error_message))
      end
    elseif kind == 9 then
      local ok, result = pcall(inspect_game)
      if ok then
        everyone.submit_inspection_result(request_id or 0, json_encode(result))
      else
        log("inspect error: %s", tostring(result))
        everyone.submit_inspection_result(request_id or 0, json_encode({
          error = tostring(result),
          engine = "unreal",
        }))
      end
    elseif kind == 10 then
      local ok, result = pcall(inspect_search, request_id or 0)
      if ok then
        everyone.submit_inspection_result(request_id or 0, json_encode(result))
      else
        log("object search error: %s", tostring(result))
        everyone.submit_inspection_result(request_id or 0, json_encode({
          error = tostring(result),
          matches = {},
          limitations = { "Unreal search failed." },
        }))
      end
    elseif kind == 11 then
      local ok, result = pcall(inspect_list, request_id or 0)
      if ok then
        everyone.submit_inspection_result(request_id or 0, json_encode(result))
      else
        log("object list error: %s", tostring(result))
        everyone.submit_inspection_result(request_id or 0, json_encode({
          error = tostring(result),
          objects = {},
        }))
      end
    end
  end
end

local function tick()
  poll_events()

  local pc = controller()
  if not pc then
    return
  end

  local now = os.clock()
  -- Re-evaluate the config every interval so switching configs at runtime takes
  -- effect without restarting the game.
  if not state.searched or now - state.search_check_time > OBJECT_CHECK_INTERVAL then
    state.search_check_time = now
    state.searched = true
    state.search_configured = #object_queries(SEARCH_LOCAL_PLAYER, true) > 0
        or #object_queries(SEARCH_MAIN_CAMERA, true) > 0
        or #object_queries(SEARCH_ORIGIN, true) > 0

    -- Runs without a config too: the auto preset picks its player anchor from
    -- the detected camera mode.
    local search_ok, search_error = pcall(refresh_searches)
    if not search_ok then
      log_once("search", "object search failed: %s", tostring(search_error))
    end
  end

  -- Runs even without a config so stale origins are cleared when switching away.
  if now - state.origin_check_time > ORIGIN_CHECK_INTERVAL then
    state.origin_check_time = now
    local origins_ok, origins_error = pcall(refresh_origins)
    if not origins_ok then
      log_once("origins", "origin refresh failed: %s",
               tostring(origins_error))
    end
  end

  local player_ok, player_error = pcall(update_player, pc)
  if not player_ok then
    log_once("player", "player update failed: %s", tostring(player_error))
  end

  local camera_ok, camera_error = pcall(update_camera, pc)
  if not camera_ok then
    log_once("camera", "camera update failed: %s", tostring(camera_error))
  end
end

local loop_ok, loop_handle
local per_frame = false
if EngineTickAvailable and LoopInGameThreadAfterFrames then
  loop_ok, loop_handle = pcall(LoopInGameThreadAfterFrames, 1, tick)
  per_frame = loop_ok
end
if not loop_ok and LoopInGameThreadWithDelay then
  loop_ok, loop_handle = pcall(LoopInGameThreadWithDelay, 16, tick)
end
if not loop_ok then
  log("FAILED to start tick loop: %s", tostring(loop_handle))
  return
end
log("tick loop started with handle %s (%s)", tostring(loop_handle),
    per_frame and "per frame" or "16 ms timer")

ModRef.OnUnload = function()
  log("unloading; leaving the native library running for hot reload")
end
