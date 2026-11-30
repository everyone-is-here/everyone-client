#include <DynamicOutput/DynamicOutput.hpp>
#include <Mod/CppUserModBase.hpp>
#include <Unreal/AActor.hpp>
#include <Unreal/BPMacros.hpp>
#include <Unreal/FString.hpp>
#include <Unreal/Rotator.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UObjectGlobals.hpp>
#include <Unreal/UnrealCoreStructs.hpp>
#include <Unreal/UnrealVersion.hpp>
#include <Unreal/World.hpp>

#include <bit>
#include <cmath>
#include <cstdint>
#include <string>

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

using namespace RC;
using namespace RC::Unreal;

// Version injected by CMake from the VERSION file. The indirection is needed
// because the STR() macro pastes L/u onto its (unexpanded) argument.
#ifndef EVERYONE_CLIENT_VERSION
#define EVERYONE_CLIENT_VERSION "0.0.0"
#endif
#ifdef FORCE_U16
#define EVERYONE_STR_IMPL(x) u##x
#else
#define EVERYONE_STR_IMPL(x) L##x
#endif
#define EVERYONE_STR(x) EVERYONE_STR_IMPL(x)

namespace {

constexpr const char *kRaiPalHost = "127.0.0.1";
constexpr double kPi = 3.14159265358979323846;
constexpr double kDegToRad = kPi / 180.0;
// Unreal world units are centimetres; the native library works in metres.
constexpr double kWorldScale = 100.0;

auto mod_directory() -> std::wstring {
  HMODULE module = nullptr;
  if (!GetModuleHandleExW(
          GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
              GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
          reinterpret_cast<LPCWSTR>(
              reinterpret_cast<uintptr_t>(&mod_directory)),
          &module)) {
    return {};
  }

  std::wstring path(MAX_PATH, L'\0');
  while (true) {
    const DWORD length = GetModuleFileNameW(module, path.data(),
                                            static_cast<DWORD>(path.size()));
    if (length == 0) {
      return {};
    }
    if (length < path.size()) {
      path.resize(length);
      break;
    }
    path.resize(path.size() * 2);
  }

  const size_t separator = path.find_last_of(L"\\/");
  return separator == std::wstring::npos ? std::wstring()
                                         : path.substr(0, separator + 1);
}

auto to_utf8(const std::wstring &wide) -> std::string {
  if (wide.empty()) {
    return {};
  }

  const int size_needed = WideCharToMultiByte(
      CP_UTF8, 0, wide.c_str(), static_cast<int>(wide.size()), nullptr, 0,
      nullptr, nullptr);
  std::string result(static_cast<size_t>(size_needed), '\0');
  WideCharToMultiByte(CP_UTF8, 0, wide.c_str(), static_cast<int>(wide.size()),
                      result.data(), size_needed, nullptr, nullptr);
  return result;
}

auto to_wide(const char *text) -> std::wstring {
  if (text == nullptr) {
    return {};
  }

  const int wide_length = MultiByteToWideChar(CP_UTF8, 0, text, -1, nullptr, 0);
  if (wide_length <= 0) {
    return {};
  }

  std::wstring result(static_cast<size_t>(wide_length), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, text, -1, result.data(), wide_length);
  if (!result.empty() && result.back() == L'\0') {
    result.pop_back();
  }
  return result;
}

auto get_camera_location(UObject *manager, FVector &out) -> bool {
  try {
    UE_BEGIN_SCRIPT_FUNCTION_BODY(
        "/Script/Engine.PlayerCameraManager:GetCameraLocation")
    manager->ProcessEvent(Function, ParamData);
    UE_RETURN_PROPERTY_INTERNAL()
    out = *std::bit_cast<FVector *>(
        &ParamData[ReturnProperty->GetOffset_Internal()]);
    UE_FREE_PARAM_STRUCT_INTERNAL()
    return true;
  } catch (...) {
    return false;
  }
}

struct CameraAxes {
  FVector forward;
  FVector right;
  FVector up;
};

auto v_add(const FVector &a, const FVector &b) -> FVector {
  return FVector(a.X() + b.X(), a.Y() + b.Y(), a.Z() + b.Z());
}

auto v_scale(const FVector &v, double scale) -> FVector {
  return FVector(v.X() * scale, v.Y() * scale, v.Z() * scale);
}

// Unreal's FRotationMatrix rows, so the basis matches the engine's convention
// regardless of its quaternion implementation.
auto camera_axes(const FRotator &rotation) -> CameraAxes {
  const double pitch = rotation.GetPitch() * kDegToRad;
  const double yaw = rotation.GetYaw() * kDegToRad;
  const double roll = rotation.GetRoll() * kDegToRad;
  const double sp = std::sin(pitch), cp = std::cos(pitch);
  const double sy = std::sin(yaw), cy = std::cos(yaw);
  const double sr = std::sin(roll), cr = std::cos(roll);

  return CameraAxes{
      FVector(cp * cy, cp * sy, sp),
      FVector(sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp),
      FVector(-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp),
  };
}

// RE-UE4SS's bundled FRotator::Quaternion() drops the leading minus on the Y
// term, which inverts pitch. Mirrors the real UE implementation instead.
auto rotator_quaternion(const FRotator &rotation) -> FQuat {
  const double pitch = rotation.GetPitch() * kDegToRad * 0.5;
  const double yaw = rotation.GetYaw() * kDegToRad * 0.5;
  const double roll = rotation.GetRoll() * kDegToRad * 0.5;
  const double sp = std::sin(pitch), cp = std::cos(pitch);
  const double sy = std::sin(yaw), cy = std::cos(yaw);
  const double sr = std::sin(roll), cr = std::cos(roll);

  FQuat quat;
  quat.SetX(cr * sp * sy - sr * cp * cy);
  quat.SetY(-cr * sp * cy - sr * cp * sy);
  quat.SetZ(cr * cp * sy - sr * sp * cy);
  quat.SetW(cr * cp * cy + sr * sp * sy);
  return quat;
}

auto get_camera_rotation(UObject *manager, FRotator &out) -> bool {
  try {
    UE_BEGIN_SCRIPT_FUNCTION_BODY(
        "/Script/Engine.PlayerCameraManager:GetCameraRotation")
    manager->ProcessEvent(Function, ParamData);
    UE_RETURN_PROPERTY_INTERNAL()
    out = *std::bit_cast<FRotator *>(
        &ParamData[ReturnProperty->GetOffset_Internal()]);
    UE_FREE_PARAM_STRUCT_INTERNAL()
    return true;
  } catch (...) {
    return false;
  }
}

auto get_camera_fov(UObject *manager, float &out) -> bool {
  try {
    UE_BEGIN_SCRIPT_FUNCTION_BODY(
        "/Script/Engine.PlayerCameraManager:GetFOVAngle")
    manager->ProcessEvent(Function, ParamData);
    UE_RETURN_PROPERTY_INTERNAL()
    out = *std::bit_cast<float *>(
        &ParamData[ReturnProperty->GetOffset_Internal()]);
    UE_FREE_PARAM_STRUCT_INTERNAL()
    return true;
  } catch (...) {
    return false;
  }
}

// Uses the engine's own projection so FOV, aspect ratio constraints and window
// resizes are all accounted for.
auto project_to_screen(UObject *controller, const FVector &world, double &out_x,
                       double &out_y) -> bool {
  try {
    UE_BEGIN_SCRIPT_FUNCTION_BODY(
        "/Script/Engine.PlayerController:ProjectWorldLocationToScreen")
    UE_COPY_STRUCT_PROPERTY_BEGIN(WorldLocation)
    if (Version::IsBelow(5, 0)) {
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, X, float,
                                    static_cast<float>(world.X()))
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, Y, float,
                                    static_cast<float>(world.Y()))
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, Z, float,
                                    static_cast<float>(world.Z()))
    } else {
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, X, double, world.X())
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, Y, double, world.Y())
      UE_COPY_STRUCT_INNER_PROPERTY(WorldLocation, Z, double, world.Z())
    }
    bool bPlayerViewportRelative = false;
    UE_COPY_PROPERTY(bPlayerViewportRelative, bool)
    controller->ProcessEvent(Function, ParamData);

    auto *screen_property =
        Function->FindProperty(FName(STR("ScreenLocation"), FNAME_Find));
    if (screen_property == nullptr) {
      UE_FREE_PARAM_STRUCT_INTERNAL()
      return false;
    }
    auto screen_struct =
        static_cast<FStructProperty *>(screen_property)->GetStruct();
    auto *x_property = screen_struct->FindProperty(FName(STR("X"), FNAME_Find));
    auto *y_property = screen_struct->FindProperty(FName(STR("Y"), FNAME_Find));
    if (x_property == nullptr || y_property == nullptr) {
      UE_FREE_PARAM_STRUCT_INTERNAL()
      return false;
    }

    uint8_t *base = &ParamData[screen_property->GetOffset_Internal()];
    if (Version::IsBelow(5, 0)) {
      out_x = *std::bit_cast<float *>(base + x_property->GetOffset_Internal());
      out_y = *std::bit_cast<float *>(base + y_property->GetOffset_Internal());
    } else {
      out_x = *std::bit_cast<double *>(base + x_property->GetOffset_Internal());
      out_y = *std::bit_cast<double *>(base + y_property->GetOffset_Internal());
    }
    UE_FREE_PARAM_STRUCT_INTERNAL()
    return true;
  } catch (...) {
    return false;
  }
}

class EveryoneNative {
public:
  using InitFn = int32_t (*)(const char *, const char *);
  using ShutdownFn = void (*)();
  using SetPlayerPoseFn = void (*)(float, float, float, float, float, float,
                                   float);
  using SetLocalSceneFn = void (*)(int32_t, int32_t, int32_t, int32_t, int32_t);
  using SetCameraFn = void (*)(float, float, float, float, float, float, float,
                               float, float, float);
  using SetOverlayRenderingFn = void (*)(int32_t);
  using SetEngineSpaceFn = void (*)(float, float, float, float, float, float,
                                    float, float, float, float);

  static auto instance() -> EveryoneNative & {
    static EveryoneNative singleton;
    return singleton;
  }

  auto start() -> bool {
    if (m_attempted) {
      return m_started;
    }
    m_attempted = true;

    const std::wstring directory = mod_directory();
    if (directory.empty()) {
      Output::send<LogLevel::Warning>(
          STR("EveryoneClient: could not locate mod directory\n"));
      return false;
    }

    const std::wstring library_path = directory + L"everyone_library.dll";
    m_module = LoadLibraryExW(library_path.c_str(), nullptr,
                              LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                                  LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    if (m_module == nullptr) {
      Output::send<LogLevel::Warning>(
          STR("EveryoneClient: native library not loaded ({})\n"),
          static_cast<uint32_t>(GetLastError()));
      return false;
    }

    m_init = reinterpret_cast<InitFn>(
        GetProcAddress(m_module, "everyone_library_init"));
    m_shutdown = reinterpret_cast<ShutdownFn>(
        GetProcAddress(m_module, "everyone_library_shutdown"));
    m_set_player_pose = reinterpret_cast<SetPlayerPoseFn>(
        GetProcAddress(m_module, "everyone_library_set_player_pose"));
    m_set_local_scene = reinterpret_cast<SetLocalSceneFn>(
        GetProcAddress(m_module, "everyone_library_set_local_scene"));
    m_set_camera = reinterpret_cast<SetCameraFn>(
        GetProcAddress(m_module, "everyone_library_set_camera"));
    m_set_overlay_rendering = reinterpret_cast<SetOverlayRenderingFn>(
        GetProcAddress(m_module, "everyone_library_set_overlay_rendering"));
    m_set_engine_space = reinterpret_cast<SetEngineSpaceFn>(
        GetProcAddress(m_module, "everyone_library_set_engine_space"));

    if (m_init == nullptr || m_set_player_pose == nullptr) {
      Output::send<LogLevel::Warning>(
          STR("EveryoneClient: native library is missing exports\n"));
      return false;
    }

    const std::string log_path = to_utf8(directory + L"everyone-library.log");
    if (m_init(kRaiPalHost, log_path.c_str()) != 0) {
      Output::send<LogLevel::Warning>(
          STR("EveryoneClient: native library failed to initialize\n"));
      return false;
    }

    // Unreal's basis is X forward, Y right, Z up, and world units are cm.
    if (m_set_engine_space != nullptr) {
      m_set_engine_space(static_cast<float>(kWorldScale), 0.0f, 1.0f, 0.0f, 1.0f,
                         0.0f, 0.0f, 0.0f, 0.0f, 1.0f);
    }

    // All the overlay's world markers come from this client.
    if (m_set_overlay_rendering != nullptr) {
      m_set_overlay_rendering(1);
    }

    m_started = true;
    Output::send<LogLevel::Verbose>(
        STR("EveryoneClient: native library initialized\n"));
    return true;
  }

  auto shutdown() -> void {
    if (m_shutdown != nullptr) {
      m_shutdown();
    }
  }

  auto set_player_pose(float px, float py, float pz, float qx, float qy,
                       float qz, float qw) -> void {
    if (m_set_player_pose != nullptr) {
      m_set_player_pose(px, py, pz, qx, qy, qz, qw);
    }
  }

  auto set_local_scene(int32_t scene, int32_t origin, bool sign_x, bool sign_y,
                       bool sign_z) -> void {
    if (m_set_local_scene != nullptr) {
      m_set_local_scene(scene, origin, sign_x ? 1 : 0, sign_y ? 1 : 0,
                        sign_z ? 1 : 0);
    }
  }

  auto set_camera(float px, float py, float pz, float qx, float qy, float qz,
                  float qw, float scale_x, float scale_y, float fov) -> void {
    if (m_set_camera != nullptr) {
      m_set_camera(px, py, pz, qx, qy, qz, qw, scale_x, scale_y, fov);
    }
  }

  auto started() const -> bool { return m_started; }

private:
  HMODULE m_module{};
  InitFn m_init{};
  ShutdownFn m_shutdown{};
  SetPlayerPoseFn m_set_player_pose{};
  SetLocalSceneFn m_set_local_scene{};
  SetCameraFn m_set_camera{};
  SetOverlayRenderingFn m_set_overlay_rendering{};
  SetEngineSpaceFn m_set_engine_space{};
  bool m_attempted{false};
  bool m_started{false};
};

class EveryoneClient : public CppUserModBase {
public:
  EveryoneClient() : CppUserModBase() {
    ModName = STR("EveryoneClient");
    ModVersion = EVERYONE_STR(EVERYONE_CLIENT_VERSION);
    ModDescription = STR("Everyone client for Unreal Engine");
    ModAuthors = STR("EveryoneProject");

    Output::send<LogLevel::Verbose>(STR("EveryoneClient initialized\n"));
  }

  ~EveryoneClient() override { EveryoneNative::instance().shutdown(); }

  auto on_unreal_init() -> void override { EveryoneNative::instance().start(); }

  auto on_update() -> void override {
    if (!EveryoneNative::instance().started()) {
      return;
    }

    try {
      update_local_state();
    } catch (const std::exception &error) {
      log_error(to_wide(error.what()));
    } catch (...) {
      log_error(L"unknown error");
    }
  }

private:
  static auto local_pawn() -> AActor * {
    auto *player_controller_obj =
        UObjectGlobals::FindFirstOf(STR("PlayerController"));
    if (!player_controller_obj) {
      return nullptr;
    }

    auto **pawn_ptr =
        player_controller_obj->GetValuePtrByPropertyNameInChain<UObject *>(
            STR("Pawn"));
    if (!pawn_ptr || !*pawn_ptr) {
      return nullptr;
    }

    return Cast<AActor>(*pawn_ptr);
  }

  static auto get_scene_hash() -> int32_t {
    static std::wstring last_scene_name;
    static int32_t cached_hash = 0;

    auto *player_controller_obj =
        UObjectGlobals::FindFirstOf(STR("PlayerController"));
    if (!player_controller_obj) {
      return cached_hash;
    }

    auto *world = player_controller_obj->GetWorld();
    if (!world) {
      return cached_hash;
    }

    FString map_name = world->GetURL().Map;
    const auto *name_ptr = *map_name;
    std::wstring scene_name(name_ptr ? name_ptr : L"");

    if (scene_name == last_scene_name) {
      return cached_hash;
    }

    uint32_t hash = 2166136261u;
    for (wchar_t c : scene_name) {
      hash ^= static_cast<uint32_t>(c);
      hash *= 16777619u;
    }
    cached_hash = static_cast<int32_t>(hash);
    last_scene_name = scene_name;

    return cached_hash;
  }

  static auto update_local_state() -> void {
    auto *pawn = local_pawn();
    if (pawn == nullptr) {
      return;
    }

    const FRotator actor_rotation = pawn->K2_GetActorRotation();
    const FVector location = pawn->K2_GetActorLocation();
    const FQuat rotation = rotator_quaternion(actor_rotation);

    auto &native = EveryoneNative::instance();
    native.set_player_pose(
        static_cast<float>(location.X()), static_cast<float>(location.Y()),
        static_cast<float>(location.Z()), static_cast<float>(rotation.GetX()),
        static_cast<float>(rotation.GetY()),
        static_cast<float>(rotation.GetZ()),
        static_cast<float>(rotation.GetW()));
    // Origin and lossy-scale signs are not supported by the Unreal client yet.
    native.set_local_scene(get_scene_hash(), 0, true, true, true);

    auto *camera_manager =
        UObjectGlobals::FindFirstOf(STR("PlayerCameraManager"));
    if (camera_manager == nullptr) {
      return;
    }

    FVector camera_location;
    FRotator camera_rotation;
    if (!get_camera_location(camera_manager, camera_location) ||
        !get_camera_rotation(camera_manager, camera_rotation)) {
      return;
    }

    float camera_fov = 90.0f;
    get_camera_fov(camera_manager, camera_fov);

    const CameraAxes axes = camera_axes(camera_rotation);
    const FQuat camera_quat = rotator_quaternion(camera_rotation);
    const float fov_radians = static_cast<float>(camera_fov * kDegToRad);

    double scale_x = 0.0;
    double scale_y = 0.0;
    auto *controller = UObjectGlobals::FindFirstOf(STR("PlayerController"));
    if (controller != nullptr) {
      constexpr double kSampleDistance = 100.0;
      const FVector center_world =
          v_add(camera_location, v_scale(axes.forward, kSampleDistance));
      const FVector x_world =
          v_add(center_world, v_scale(axes.right, kSampleDistance));
      const FVector y_world =
          v_add(center_world, v_scale(axes.up, kSampleDistance));

      double center_x = 0.0, center_y = 0.0;
      double x_point_x = 0.0, x_point_y = 0.0;
      double y_point_x = 0.0, y_point_y = 0.0;
      if (project_to_screen(controller, center_world, center_x, center_y) &&
          project_to_screen(controller, x_world, x_point_x, x_point_y) &&
          project_to_screen(controller, y_world, y_point_x, y_point_y)) {
        scale_x = x_point_x - center_x;
        scale_y = center_y - y_point_y;
        if (scale_x <= 0.0 || scale_y <= 0.0) {
          scale_x = 0.0;
          scale_y = 0.0;
        }
      }
    }

    native.set_camera(static_cast<float>(camera_location.X()),
                      static_cast<float>(camera_location.Y()),
                      static_cast<float>(camera_location.Z()),
                      static_cast<float>(camera_quat.GetX()),
                      static_cast<float>(camera_quat.GetY()),
                      static_cast<float>(camera_quat.GetZ()),
                      static_cast<float>(camera_quat.GetW()),
                      static_cast<float>(scale_x),
                      static_cast<float>(scale_y), fov_radians);
  }

  static auto log_error(const std::wstring &message) -> void {
    static bool logged = false;
    if (logged) {
      return;
    }
    logged = true;
    Output::send<LogLevel::Warning>(STR("EveryoneClient error: {}\n"), message);
  }
};

} // namespace

#define MY_AWESOME_MOD_API __declspec(dllexport)
extern "C" {
MY_AWESOME_MOD_API RC::CppUserModBase *start_mod() {
  return new EveryoneClient();
}

MY_AWESOME_MOD_API void uninstall_mod(RC::CppUserModBase *mod) { delete mod; }
}
