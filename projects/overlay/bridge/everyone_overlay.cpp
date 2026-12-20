#include <atomic>
#include <chrono>
#include <mutex>
#include <thread>

#include <imgui.h>
#include <InGameOverlay/RendererDetector.h>

#include "debug_log.h"
#include "everyone_overlay.h"
#include "overlay_paths.h"
#include "../src/DpiScale.h"

namespace {
std::mutex g_mutex;
std::thread *g_worker = nullptr;
std::atomic<bool> g_started{false};
InGameOverlay::RendererHook_t *g_renderer = nullptr;
ImFontAtlas *g_font_atlas = nullptr;

void SetupFontAtlas(const unsigned char *font_data, int font_size) {
  if (font_data == nullptr || font_size <= 0)
    return;

  g_font_atlas = IM_NEW(ImFontAtlas)();
  ImFontConfig config;
  config.FontDataOwnedByAtlas = false;
  config.OversampleH = 2;
  config.OversampleV = 2;
  config.PixelSnapH = false;
  g_font_atlas->AddFontFromMemoryTTF(
      const_cast<unsigned char *>(font_data), font_size, 18.0f, &config);
}

void ApplyInputCaptureLocked(bool open) {
  if (g_renderer == nullptr)
    return;

  g_renderer->HideAppInputs(open);
  g_renderer->HideOverlayInputs(false);
}

InGameOverlay::RendererHook_t *WaitForRenderer() {
  InGameOverlay::DetectRenderer();
  InGameOverlay::StopRendererDetection();

  int polls = 0;
  while (InGameOverlay::DetectRenderer(true)) {
    ++polls;
    if (polls <= 3 || polls % 25 == 0)
      DebugLog("[everyone-overlay] detect: poll %d", polls);

    std::this_thread::sleep_for(std::chrono::milliseconds(20));
  }

  DebugLog("[everyone-overlay] detect: finished after %d polls", polls);
  return InGameOverlay::GetDetectedRenderer();
}

void WorkerMain() {
  DebugLog("[everyone-overlay] waiting for a renderer...");
  InGameOverlay::RendererHook_t *renderer = WaitForRenderer();

  if (renderer == nullptr) {
    DebugLog("[everyone-overlay] no renderer detected");
    InGameOverlay::FreeDetector();
    return;
  }

  DebugLog("[everyone-overlay] renderer detected: %s (type %d)",
           renderer->GetLibraryName() != nullptr ? renderer->GetLibraryName()
                                                 : "?",
           static_cast<int>(renderer->GetRendererHookType()));

  const bool keyboard_capture = InGameOverlay::KeyboardCaptureAvailable();
  everyone_overlay_keyboard_capture_changed(keyboard_capture ? 1 : 0);

  {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_renderer = renderer;
  }

  renderer->OverlayProc = []() {
    {
      std::lock_guard<std::mutex> lock(g_mutex);
      if (g_renderer != nullptr)
        g_renderer->HideOverlayInputs(false);
    }
    everyone_overlay_draw();
  };
  renderer->OverlayHookReady = [](InGameOverlay::OverlayHookState state) {
    DebugLog("[everyone-overlay] hook state: %d", static_cast<int>(state));
    if (state == InGameOverlay::OverlayHookState::Ready)
      everyone_overlay_hook_ready();
  };

  InGameOverlay::ToggleKey toggle_keys[] = {InGameOverlay::ToggleKey::F3};
  const bool hook_started = renderer->StartHook(
      []() { everyone_overlay_toggle(); }, toggle_keys, keyboard_capture ? 1 : 0,
      g_font_atlas);
  DebugLog("[everyone-overlay] StartHook returned %d", hook_started ? 1 : 0);
}
}

extern "C" int everyone_overlay_native_start(const char *native_dir,
                                             const unsigned char *font_data,
                                             int font_size) {
  if (g_started.exchange(true))
    return 0;

  EveryoneOverlaySetNativeDir(native_dir);
  DebugLogSetPath(EveryoneOverlayLogPath());
  SetupFontAtlas(font_data, font_size);
  g_worker = new std::thread(WorkerMain);
  return 0;
}

extern "C" void everyone_overlay_native_set_input_capture(int open) {
  std::lock_guard<std::mutex> lock(g_mutex);
  ApplyInputCaptureLocked(open != 0);
}

extern "C" float everyone_overlay_native_dpi_scale(void) {
  std::lock_guard<std::mutex> lock(g_mutex);
  return InGameOverlay::GetOverlayDpiScale();
}
