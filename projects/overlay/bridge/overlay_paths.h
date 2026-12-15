#pragma once

#ifdef __cplusplus
extern "C" {
#endif

// Sets the directory where the native side stores its files. The overlay writes
// its log to <native_dir>/logs/everyone-native.log and its ImGui state to
// <native_dir>/imgui.ini. Passing null leaves both disabled/fallback.
void EveryoneOverlaySetNativeDir(const char* native_dir);
const char* EveryoneOverlayLogPath(void);
const char* EveryoneOverlayIniPath(void);

#ifdef __cplusplus
}
#endif
