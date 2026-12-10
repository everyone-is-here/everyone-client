#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <string.h>

#include "lua.h"
#include "lauxlib.h"

typedef int32_t (*InitFn)(const char *, const char *);
typedef void (*ShutdownFn)(void);
typedef void (*SetEngineSpaceFn)(float, float, float, float, float, float,
                                 float, float, float, float);
typedef void (*SetPlayerPoseFn)(float, float, float, float, float, float,
                                float);
typedef void (*SetLocalSceneFn)(int32_t, int32_t, int32_t, int32_t, int32_t);
typedef void (*SetCameraFn)(float, float, float, float, float, float, float,
                            float, float, float);
typedef void (*SetCameraModeFn)(int32_t);
typedef void (*SetOverlayRenderingFn)(int32_t);
typedef int32_t (*OriginIdFn)(const char *);
typedef void (*SetOriginTransformFn)(int32_t, float, float, float, float, float,
                                     float, float);
typedef void (*ClearOriginsFn)(void);
typedef int32_t (*ObjectSearchCountFn)(int32_t, int32_t);
typedef int32_t (*ObjectSearchQueryFn)(int32_t, int32_t, int32_t, void *);
typedef int32_t (*InspectionQueryCountFn)(int32_t, int32_t);
typedef int32_t (*InspectionQueryFn)(int32_t, int32_t, int32_t, void *);
typedef void (*SubmitInspectionResultFn)(int32_t, const char *);
typedef int32_t (*InspectionPageFn)(int32_t);
typedef int32_t (*PollEventFn)(void *);
typedef void (*SubmitSceneDumpFn)(const char *, int32_t);

typedef struct {
  int32_t component_len;
  int32_t tag_len;
  int32_t object_name_len;
  int32_t child_path_len;
  char component[128];
  char tag[128];
  char object_name[128];
  char child_path[128];
} EveryoneSearchQuery;

typedef struct {
  int32_t kind;
  int32_t player_id;
  int32_t scene;
  int32_t origin;
  int32_t pet_count;
  int32_t scale_signs[3];
  float position[3];
  float rotation[4];
  int32_t collectible_id;
  int32_t request_id;
} EveryoneClientEvent;

static HMODULE g_library;
static InitFn g_init;
static ShutdownFn g_shutdown;
static SetEngineSpaceFn g_set_engine_space;
static SetPlayerPoseFn g_set_player_pose;
static SetLocalSceneFn g_set_local_scene;
static SetCameraFn g_set_camera;
static SetCameraModeFn g_set_camera_mode;
static SetOverlayRenderingFn g_set_overlay_rendering;
static OriginIdFn g_origin_id;
static SetOriginTransformFn g_set_origin_transform;
static ClearOriginsFn g_clear_origins;
static ObjectSearchCountFn g_object_search_count;
static ObjectSearchQueryFn g_object_search_query;
static InspectionQueryCountFn g_inspection_query_count;
static InspectionQueryFn g_inspection_query;
static SubmitInspectionResultFn g_submit_inspection_result;
static InspectionPageFn g_inspection_offset;
static InspectionPageFn g_inspection_limit;
static PollEventFn g_poll_event;
static SubmitSceneDumpFn g_submit_scene_dump;

static void raise_last_error(lua_State *L, const char *operation) {
  luaL_error(L, "%s failed (Windows error %lu)", operation,
             (unsigned long)GetLastError());
}

static HMODULE native_library(lua_State *L) {
  if (g_library != NULL) {
    return g_library;
  }

  HMODULE self = NULL;
  if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                              GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                          (LPCWSTR)(uintptr_t)&native_library, &self)) {
    raise_last_error(L, "GetModuleHandleExW");
  }

  wchar_t path[MAX_PATH];
  const DWORD length = GetModuleFileNameW(self, path, MAX_PATH);
  if (length == 0 || length >= MAX_PATH) {
    raise_last_error(L, "GetModuleFileNameW");
  }

  wchar_t *separator = wcsrchr(path, L'\\');
  if (separator == NULL) {
    luaL_error(L, "could not locate the module directory");
  }
  static const wchar_t kLibraryName[] = L"\\everyone_library.dll";
  const size_t directory_length = (size_t)(separator - path);
  const size_t name_length = sizeof(kLibraryName) / sizeof(wchar_t);
  if (directory_length + name_length >= MAX_PATH) {
    luaL_error(L, "module path is too long");
  }
  memcpy(path + directory_length, kLibraryName,
         name_length * sizeof(wchar_t));

  g_library = LoadLibraryExW(
      path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                      LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
  if (g_library == NULL) {
    raise_last_error(L, "LoadLibraryExW(everyone_library.dll)");
  }

  return g_library;
}

static FARPROC resolve(lua_State *L, const char *name) {
  FARPROC symbol = GetProcAddress(native_library(L), name);
  if (symbol == NULL) {
    luaL_error(L, "everyone_library.dll is missing %s", name);
  }
  return symbol;
}

static int l_ping(lua_State *L) {
  native_library(L);
  static const char *kRequiredExports[] = {
      "everyone_library_init",
      "everyone_library_shutdown",
      "everyone_library_set_engine_space",
      "everyone_library_set_player_pose",
      "everyone_library_set_local_scene",
      "everyone_library_set_camera",
      "everyone_library_set_overlay_rendering",
      "everyone_library_poll_event",
      "everyone_library_submit_scene_dump",
      "everyone_library_inspection_query_count",
      "everyone_library_inspection_query",
      "everyone_library_submit_inspection_result",
      "everyone_library_inspection_offset",
      "everyone_library_inspection_limit",
  };
  for (size_t index = 0;
       index < sizeof(kRequiredExports) / sizeof(kRequiredExports[0]);
       ++index) {
    resolve(L, kRequiredExports[index]);
  }
  lua_pushliteral(L, "everyone_lua native module is alive");
  lua_pushinteger(L, (lua_Integer)LUA_VERSION_NUM);
  lua_pushinteger(L, (lua_Integer)sizeof(lua_Number));
  lua_pushinteger(L, (lua_Integer)sizeof(lua_Integer));
  lua_pushinteger(L, (lua_Integer)(uintptr_t)g_library);
  lua_pushboolean(L, 1);
  return 6;
}

static int l_start(lua_State *L) {
  const char *host = luaL_optstring(L, 1, "127.0.0.1");
  const char *log_path = luaL_optstring(L, 2, NULL);

  if (g_init == NULL) {
    g_init = (InitFn)(void *)resolve(L, "everyone_library_init");
  }

  const int32_t result = g_init(host, log_path);
  if (result != 0) {
    return luaL_error(L, "everyone_library_init returned %d", (int)result);
  }

  lua_pushinteger(L, result);
  return 1;
}

static int l_shutdown(lua_State *L) {
  if (g_shutdown == NULL) {
    g_shutdown = (ShutdownFn)(void *)resolve(L, "everyone_library_shutdown");
  }
  g_shutdown();
  return 0;
}

static int l_set_engine_space(lua_State *L) {
  if (g_set_engine_space == NULL) {
    g_set_engine_space =
        (SetEngineSpaceFn)(void *)resolve(L, "everyone_library_set_engine_space");
  }
  g_set_engine_space(
      (float)luaL_checknumber(L, 1), (float)luaL_checknumber(L, 2),
      (float)luaL_checknumber(L, 3), (float)luaL_checknumber(L, 4),
      (float)luaL_checknumber(L, 5), (float)luaL_checknumber(L, 6),
      (float)luaL_checknumber(L, 7), (float)luaL_checknumber(L, 8),
      (float)luaL_checknumber(L, 9), (float)luaL_checknumber(L, 10));
  return 0;
}

static int l_set_player_pose(lua_State *L) {
  if (g_set_player_pose == NULL) {
    g_set_player_pose =
        (SetPlayerPoseFn)(void *)resolve(L, "everyone_library_set_player_pose");
  }
  g_set_player_pose(
      (float)luaL_checknumber(L, 1), (float)luaL_checknumber(L, 2),
      (float)luaL_checknumber(L, 3), (float)luaL_checknumber(L, 4),
      (float)luaL_checknumber(L, 5), (float)luaL_checknumber(L, 6),
      (float)luaL_checknumber(L, 7));
  return 0;
}

static int l_set_local_scene(lua_State *L) {
  if (g_set_local_scene == NULL) {
    g_set_local_scene =
        (SetLocalSceneFn)(void *)resolve(L, "everyone_library_set_local_scene");
  }
  g_set_local_scene(
      (int32_t)luaL_checkinteger(L, 1), (int32_t)luaL_checkinteger(L, 2),
      (int32_t)luaL_checkinteger(L, 3), (int32_t)luaL_checkinteger(L, 4),
      (int32_t)luaL_checkinteger(L, 5));
  return 0;
}

static int l_set_camera(lua_State *L) {
  if (g_set_camera == NULL) {
    g_set_camera =
        (SetCameraFn)(void *)resolve(L, "everyone_library_set_camera");
  }
  g_set_camera(
      (float)luaL_checknumber(L, 1), (float)luaL_checknumber(L, 2),
      (float)luaL_checknumber(L, 3), (float)luaL_checknumber(L, 4),
      (float)luaL_checknumber(L, 5), (float)luaL_checknumber(L, 6),
      (float)luaL_checknumber(L, 7), (float)luaL_checknumber(L, 8),
      (float)luaL_checknumber(L, 9), (float)luaL_checknumber(L, 10));
  return 0;
}

static int l_set_camera_mode(lua_State *L) {
  if (g_set_camera_mode == NULL) {
    g_set_camera_mode = (SetCameraModeFn)(void *)resolve(
        L, "everyone_library_set_camera_mode");
  }
  g_set_camera_mode((int32_t)luaL_checkinteger(L, 1));
  return 0;
}

static int l_origin_id(lua_State *L) {
  if (g_origin_id == NULL) {
    g_origin_id = (OriginIdFn)(void *)resolve(L, "everyone_library_origin_id");
  }
  lua_pushinteger(L, (lua_Integer)g_origin_id(luaL_checkstring(L, 1)));
  return 1;
}

static int l_set_origin_transform(lua_State *L) {
  if (g_set_origin_transform == NULL) {
    g_set_origin_transform = (SetOriginTransformFn)(void *)resolve(
        L, "everyone_library_set_origin_transform");
  }
  g_set_origin_transform(
      (int32_t)luaL_checkinteger(L, 1), (float)luaL_checknumber(L, 2),
      (float)luaL_checknumber(L, 3), (float)luaL_checknumber(L, 4),
      (float)luaL_checknumber(L, 5), (float)luaL_checknumber(L, 6),
      (float)luaL_checknumber(L, 7), (float)luaL_checknumber(L, 8));
  return 0;
}

static int l_clear_origins(lua_State *L) {
  if (g_clear_origins == NULL) {
    g_clear_origins =
        (ClearOriginsFn)(void *)resolve(L, "everyone_library_clear_origins");
  }
  g_clear_origins();
  return 0;
}

static int l_object_search_count(lua_State *L) {
  if (g_object_search_count == NULL) {
    g_object_search_count = (ObjectSearchCountFn)(void *)resolve(
        L, "everyone_library_object_search_count");
  }
  lua_pushinteger(L, (lua_Integer)g_object_search_count(
                         (int32_t)luaL_checkinteger(L, 1),
                         (int32_t)luaL_checkinteger(L, 2)));
  return 1;
}

static int l_object_search_query(lua_State *L) {
  if (g_object_search_query == NULL) {
    g_object_search_query = (ObjectSearchQueryFn)(void *)resolve(
        L, "everyone_library_object_search_query");
  }
  EveryoneSearchQuery query;
  memset(&query, 0, sizeof(query));
  if (g_object_search_query(
          (int32_t)luaL_checkinteger(L, 1),
          (int32_t)luaL_checkinteger(L, 2),
          (int32_t)luaL_checkinteger(L, 3), &query) != 1) {
    lua_pushnil(L);
    return 1;
  }
  lua_createtable(L, 0, 4);
  lua_pushlstring(L, query.component, (size_t)query.component_len);
  lua_setfield(L, -2, "component");
  lua_pushlstring(L, query.tag, (size_t)query.tag_len);
  lua_setfield(L, -2, "tag");
  lua_pushlstring(L, query.object_name, (size_t)query.object_name_len);
  lua_setfield(L, -2, "object_name");
  lua_pushlstring(L, query.child_path, (size_t)query.child_path_len);
  lua_setfield(L, -2, "child_path");
  return 1;
}

static int l_set_overlay_rendering(lua_State *L) {
  if (g_set_overlay_rendering == NULL) {
    g_set_overlay_rendering = (SetOverlayRenderingFn)(void *)resolve(
        L, "everyone_library_set_overlay_rendering");
  }
  g_set_overlay_rendering(lua_toboolean(L, 1) ? 1 : 0);
  return 0;
}

static int copy_to_clipboard(const char *text) {
  const int length = MultiByteToWideChar(CP_UTF8, 0, text, -1, NULL, 0);
  if (length <= 0) {
    return 0;
  }

  HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, (SIZE_T)length * sizeof(wchar_t));
  if (memory == NULL) {
    return 0;
  }

  wchar_t *data = (wchar_t *)GlobalLock(memory);
  if (data == NULL) {
    GlobalFree(memory);
    return 0;
  }
  MultiByteToWideChar(CP_UTF8, 0, text, -1, data, length);
  GlobalUnlock(memory);

  if (!OpenClipboard(NULL)) {
    GlobalFree(memory);
    return 0;
  }
  EmptyClipboard();
  if (SetClipboardData(CF_UNICODETEXT, memory) == NULL) {
    GlobalFree(memory);
    CloseClipboard();
    return 0;
  }
  CloseClipboard();
  return 1;
}

static int l_poll_event(lua_State *L) {
  if (g_poll_event == NULL) {
    g_poll_event =
        (PollEventFn)(void *)resolve(L, "everyone_library_poll_event");
  }
  EveryoneClientEvent event;
  memset(&event, 0, sizeof(event));
  if (g_poll_event(&event) != 1) {
    lua_pushnil(L);
    return 1;
  }
  lua_pushinteger(L, (lua_Integer)event.kind);
  lua_pushinteger(L, (lua_Integer)event.request_id);
  return 2;
}

static int l_inspection_query_count(lua_State *L) {
  if (g_inspection_query_count == NULL) {
    g_inspection_query_count = (InspectionQueryCountFn)(void *)resolve(
        L, "everyone_library_inspection_query_count");
  }
  lua_pushinteger(L, (lua_Integer)g_inspection_query_count(
                         (int32_t)luaL_checkinteger(L, 1),
                         (int32_t)luaL_checkinteger(L, 2)));
  return 1;
}

static int l_inspection_query(lua_State *L) {
  if (g_inspection_query == NULL) {
    g_inspection_query =
        (InspectionQueryFn)(void *)resolve(L, "everyone_library_inspection_query");
  }
  EveryoneSearchQuery query;
  memset(&query, 0, sizeof(query));
  if (g_inspection_query((int32_t)luaL_checkinteger(L, 1),
                         (int32_t)luaL_checkinteger(L, 2),
                         (int32_t)luaL_checkinteger(L, 3), &query) != 1) {
    lua_pushnil(L);
    return 1;
  }
  lua_createtable(L, 0, 4);
  lua_pushlstring(L, query.component, (size_t)query.component_len);
  lua_setfield(L, -2, "component");
  lua_pushlstring(L, query.tag, (size_t)query.tag_len);
  lua_setfield(L, -2, "tag");
  lua_pushlstring(L, query.object_name, (size_t)query.object_name_len);
  lua_setfield(L, -2, "object_name");
  lua_pushlstring(L, query.child_path, (size_t)query.child_path_len);
  lua_setfield(L, -2, "child_path");
  return 1;
}

static int l_inspection_offset(lua_State *L) {
  if (g_inspection_offset == NULL) {
    g_inspection_offset =
        (InspectionPageFn)(void *)resolve(L, "everyone_library_inspection_offset");
  }
  lua_pushinteger(
      L, (lua_Integer)g_inspection_offset((int32_t)luaL_checkinteger(L, 1)));
  return 1;
}

static int l_inspection_limit(lua_State *L) {
  if (g_inspection_limit == NULL) {
    g_inspection_limit =
        (InspectionPageFn)(void *)resolve(L, "everyone_library_inspection_limit");
  }
  lua_pushinteger(
      L, (lua_Integer)g_inspection_limit((int32_t)luaL_checkinteger(L, 1)));
  return 1;
}

static int l_submit_inspection_result(lua_State *L) {
  if (g_submit_inspection_result == NULL) {
    g_submit_inspection_result = (SubmitInspectionResultFn)(void *)resolve(
        L, "everyone_library_submit_inspection_result");
  }
  g_submit_inspection_result((int32_t)luaL_checkinteger(L, 1),
                             luaL_checkstring(L, 2));
  return 0;
}

static int l_submit_scene_dump(lua_State *L) {
  const char *text = luaL_checkstring(L, 1);
  if (g_submit_scene_dump == NULL) {
    g_submit_scene_dump = (SubmitSceneDumpFn)(void *)resolve(
        L, "everyone_library_submit_scene_dump");
  }
  const int32_t copied = copy_to_clipboard(text);
  g_submit_scene_dump(text, copied);
  lua_pushboolean(L, copied);
  return 1;
}

static const luaL_Reg kFunctions[] = {
    {"ping", l_ping},
    {"start", l_start},
    {"shutdown", l_shutdown},
    {"set_engine_space", l_set_engine_space},
    {"set_player_pose", l_set_player_pose},
    {"set_local_scene", l_set_local_scene},
    {"set_camera", l_set_camera},
    {"set_camera_mode", l_set_camera_mode},
    {"set_overlay_rendering", l_set_overlay_rendering},
    {"origin_id", l_origin_id},
    {"set_origin_transform", l_set_origin_transform},
    {"clear_origins", l_clear_origins},
    {"object_search_count", l_object_search_count},
    {"object_search_query", l_object_search_query},
    {"inspection_query_count", l_inspection_query_count},
    {"inspection_query", l_inspection_query},
    {"submit_inspection_result", l_submit_inspection_result},
    {"inspection_offset", l_inspection_offset},
    {"inspection_limit", l_inspection_limit},
    {"poll_event", l_poll_event},
    {"submit_scene_dump", l_submit_scene_dump},
    {NULL, NULL},
};

__declspec(dllexport) int luaopen_everyone_lua(lua_State *L) {
  lua_getglobal(L, "_VERSION");
  const char *host_version = lua_tostring(L, -1);
  if (host_version == NULL || strcmp(host_version, "Lua 5.4") != 0) {
    return luaL_error(L, "everyone_lua requires Lua 5.4 (host reports %s)",
                      host_version == NULL ? "nil" : host_version);
  }
  lua_pop(L, 1);

  luaL_newlib(L, kFunctions);
  lua_pushliteral(L, "0.1.0");
  lua_setfield(L, -2, "version");
  return 1;
}
