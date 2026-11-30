#pragma once

// Points DebugLog at a file. The mod's launcher has no easy way to pass an env
// var, so the Rust side sets this to a sibling of its own log file. When no
// path has been set, DebugLog falls back to EVERYONE_OVERLAY_LOG (and, in
// diagnostic builds, a file next to the library).
void DebugLogSetPath(const char* path);
void DebugLog(const char* format, ...);
