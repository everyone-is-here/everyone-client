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
  local dll_path = scripts_dir .. "\\everyone_lua.dll"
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

local config_ok, config_result = pcall(everyone.load_settings, scripts_dir)
if not config_ok then
  log("FAILED to load config from %s: %s", scripts_dir,
      tostring(config_result))
elseif config_result ~= 0 then
  log("config load from %s returned %s", scripts_dir,
      tostring(config_result))
end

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

local state = {
  controller = nil,
  camera_manager = nil,
  world = nil,
  statics = nil,
  statics_checked = false,
  level = nil,
  scene = nil,
  scene_sent = false,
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

local function update_player(pc)
  local pawn = pc.Pawn
  if not pawn or not pawn:IsValid() then
    return
  end

  local location = pawn:K2_GetActorLocation()
  local rotation = pawn:K2_GetActorRotation()
  local quat = quaternion(rotation)
  everyone.set_player_pose(location.X, location.Y, location.Z, quat.x, quat.y,
                           quat.z, quat.w)

  local scale = pawn:GetActorScale3D()
  local scale_signs = {
    scale.Y < 0 and -1 or 1,
    scale.Z < 0 and -1 or 1,
    scale.X < 0 and -1 or 1,
  }

  local world = pc:GetWorld()
  if not world or not world:IsValid() then
    return
  end

  if world ~= state.world then
    state.world = world
    state.level = nil
    state.scene = nil
    state.scene_sent = false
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
    everyone.set_local_scene(state.scene, 0, scale_signs[1] > 0,
                             scale_signs[2] > 0, scale_signs[3] > 0)
    state.scene_sent = true
  end
end

local function update_camera(pc)
  local camera = camera_manager()
  if not camera then
    return
  end

  local location = camera:GetCameraLocation()
  local rotation = camera:GetCameraRotation()
  local quat = quaternion(rotation)
  local fov = math.rad(camera:GetFOVAngle())
  everyone.set_camera(location.X, location.Y, location.Z, quat.x, quat.y,
                      quat.z, quat.w, 0, 0, fov)
end

local function tick()
  local pc = controller()
  if not pc then
    return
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
