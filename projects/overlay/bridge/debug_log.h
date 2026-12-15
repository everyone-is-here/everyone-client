#pragma once

// Points DebugLog at a file. The Rust side sets this to
// <native_dir>/logs/everyone-native.log. When no path has been set, DebugLog
// falls back to EVERYONE_OVERLAY_LOG (and, in diagnostic builds, a file next to
// the library).
void DebugLogSetPath(const char* path);
void DebugLog(const char* format, ...);
