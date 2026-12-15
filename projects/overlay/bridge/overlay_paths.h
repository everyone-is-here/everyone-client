#pragma once

#ifdef __cplusplus
extern "C" {
#endif

void EveryoneOverlaySetNativeDir(const char* native_dir);
const char* EveryoneOverlayLogPath(void);
const char* EveryoneOverlayIniPath(void);

#ifdef __cplusplus
}
#endif
