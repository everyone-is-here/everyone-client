cmake_minimum_required(VERSION 3.15)
cmake_policy(SET CMP0048 NEW)
cmake_policy(SET CMP0091 NEW)
project(ingame_overlay)

if(WIN32) # Setup some variables for Windows build
  set(INGAMEOVERLAY_SOURCES
    src/Windows/SimpleWindowsGamingInput.cpp
    src/Windows/RendererDetector.cpp
    src/Windows/DX9Hook.cpp
    src/Windows/DX10Hook.cpp
    src/Windows/DX11Hook.cpp
    src/Windows/DX12Hook.cpp
    src/Windows/OpenGLHook.cpp
    src/Windows/VulkanHook.cpp
    src/Windows/WindowsHook.cpp
  )

  set(PRIVATE_INGAMEOVERLAY_HEADERS
    src/VulkanHelpers.h
    src/Windows/DirectXVTables.h
    src/Windows/SimpleWindowsGamingInput.h
    src/Windows/WindowsGamingInputVTables.h
    src/Windows/DXVKDetector.h
    src/Windows/DX9Hook.h
    src/Windows/DX10Hook.h
    src/Windows/DX11Hook.h
    src/Windows/DX12Hook.h
    src/Windows/OpenGLHook.h
    src/Windows/VulkanHook.h
    src/Windows/WindowsHook.h
  )

  set(IMGUI_SOURCES
    deps/ImGui/backends/imgui_impl_dx9.h
    deps/ImGui/backends/imgui_impl_dx9.cpp
    deps/ImGui/backends/imgui_impl_dx10.h
    deps/ImGui/backends/imgui_impl_dx10.cpp
    deps/ImGui/backends/imgui_impl_dx11.h
    deps/ImGui/backends/imgui_impl_dx11.cpp
    deps/ImGui/backends/imgui_impl_dx12.h
    deps/ImGui/backends/imgui_impl_dx12.cpp
    deps/ImGui/backends/imgui_impl_opengl3.h
    deps/ImGui/backends/imgui_impl_opengl3.cpp
    deps/ImGui/backends/imgui_impl_vulkan.h
    deps/ImGui/backends/imgui_impl_vulkan.cpp
    deps/ImGui/backends/imgui_impl_win32.h
    deps/ImGui/backends/imgui_impl_win32.cpp
    deps/ImGui/backends/imgui_win_shader_blobs.h
    deps/ImGui/backends/imgui_win_shader_blobs.cpp
  )

elseif(APPLE)
  set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -stdlib=libc++")
  set(CMAKE_OBJCXX_FLAGS "${CMAKE_OBJCXX_FLAGS} -stdlib=libc++")

  enable_language(OBJCXX)
  link_libraries("-framework AppKit -framework Carbon -framework Metal -framework MetalKit")

  set(INGAMEOVERLAY_SOURCES
    src/MacOSX/RendererDetector.mm
    src/MacOSX/NSViewHook.mm
    src/MacOSX/OpenGLHook.mm
    src/MacOSX/MetalHook.mm
  )

  set(PRIVATE_INGAMEOVERLAY_HEADERS
    src/MacOSX/NSViewHook.h
    src/MacOSX/OpenGLHook.h
    src/MacOSX/MetalHook.h
  )

  set(IMGUI_SOURCES
    deps/ImGui/backends/imgui_impl_opengl2.h
    deps/ImGui/backends/imgui_impl_opengl2.cpp
    deps/ImGui/backends/imgui_impl_opengl3.h
    deps/ImGui/backends/imgui_impl_opengl3.cpp
    deps/ImGui/backends/imgui_impl_metal.h
    deps/ImGui/backends/imgui_impl_metal.mm
    deps/ImGui/backends/imgui_impl_osx.h
    deps/ImGui/backends/imgui_impl_osx.mm
  )

elseif(UNIX)

  set(INGAMEOVERLAY_SOURCES
    src/Linux/RendererDetector.cpp
    src/Linux/OpenGLXHook.cpp
    src/Linux/X11Hook.cpp
    src/Linux/VulkanHook.cpp
    src/Linux/PresentPointerHook.cpp
  )

  set(PRIVATE_INGAMEOVERLAY_HEADERS
    src/VulkanHelpers.h
    src/Linux/OpenGLXHook.h
    src/Linux/X11Hook.h
    src/Linux/VulkanHook.h
  )

  set(IMGUI_SOURCES
    deps/ImGui/backends/imgui_impl_vulkan.h
    deps/ImGui/backends/imgui_impl_vulkan.cpp
    deps/ImGui/backends/imgui_impl_opengl3.h
    deps/ImGui/backends/imgui_impl_opengl3.cpp
    deps/ImGui/backends/imgui_impl_x11.h
    deps/ImGui/backends/imgui_impl_x11.cpp
  )

else()
  message(FATAL_ERROR "No CMake for other platforms")

endif()

set(CMAKE_C_STANDARD_LIBRARIES "" CACHE STRING "" FORCE)
set(CMAKE_CXX_STANDARD_LIBRARIES "" CACHE STRING "" FORCE)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(INGAMEOVERLAY_DYNAMIC_RUNTIME "Link against dynamic runtime (Windows)" ON)
option(INGAMEOVERLAY_USE_SPDLOG "Enable logs with SPDLOG." OFF)
option(EVERYONE_OVERLAY_DEBUG_LOG "Route overlay diagnostics to a log file (and add per-frame renderer probes). For debugging the Everyone client overlay." OFF)
option(INGAMEOVERLAY_USE_SYSTEM_LIBRARIES "Use system libraries instead of building them from deps" OFF)

find_package(Threads REQUIRED)

# The vendored System / mini_detour / imgui sources are written for MSVC.
# When cross-compiling for Windows with clang, MSVC-style code needs its
# extensions (e.g. pointer-to-int casts that clang otherwise rejects).
# mingw also ships lowercase windows.h/tlhelp32.h while the sources use the
# MSVC casing, so compat/ provides case-fixing shims.
if(WIN32)
  add_compile_options(-fms-extensions -Wno-void-pointer-to-int-cast -fpermissive)
  include_directories(${CMAKE_CURRENT_SOURCE_DIR}/compat)
endif()

if(NOT ${IMGUI_USER_CONFIG} STREQUAL "")
  set(IMGUI_USER_CONFIG_VALUE IMGUI_USER_CONFIG="${IMGUI_USER_CONFIG}")
  get_filename_component(IMGUI_USER_CONFIG_NAME_VALUE ${IMGUI_USER_CONFIG} NAME)
  set(IMGUI_USER_CONFIG_NAME_VALUE IMGUI_USER_CONFIG="${IMGUI_USER_CONFIG_NAME_VALUE}")
else()
  set(IMGUI_USER_CONFIG "" CACHE FILEPATH "")
endif()

list(APPEND INGAMEOVERLAY_SOURCES
  src/BaseHook.cpp
  src/Internal.cpp
  src/RendererHookInternal.cpp
  src/RendererResourceInternal.cpp
  deps/cimgui/cimgui.cpp
)

list(APPEND PRIVATE_INGAMEOVERLAY_HEADERS
  src/InternalIncludes.h
  src/BaseHook.h
  src/RendererHookInternal.h
  src/RendererResourceInternal.h
)

list(APPEND IMGUI_SOURCES
  deps/ImGui/imgui_demo.cpp
  deps/ImGui/imgui.cpp
  deps/ImGui/imgui_draw.cpp
  deps/ImGui/imgui_tables.cpp
  deps/ImGui/imgui_widgets.cpp
)

set(INGAMEOVERLAY_HEADERS
  ${CMAKE_CURRENT_SOURCE_DIR}/include/InGameOverlay/RendererHook.h
  ${CMAKE_CURRENT_SOURCE_DIR}/include/InGameOverlay/RendererDetector.h
  ${CMAKE_CURRENT_SOURCE_DIR}/include/InGameOverlay/RendererResource.h
)

set(INGAMEOVERLAY_IMGUI_HEADERS
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imconfig.h
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imgui.h
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imgui_internal.h
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imstb_rectpack.h
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imstb_textedit.h
  ${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/imstb_truetype.h
  $<$<BOOL:${IMGUI_USER_CONFIG}>:${IMGUI_USER_CONFIG}>
)

if(${INGAMEOVERLAY_DYNAMIC_RUNTIME})
set(MINIDETOUR_DYNAMIC_RUNTIME "" CACHE BOOL ON FORCE)
set(MINIDETOUR_DYNAMIC_RUNTIME ON CACHE BOOL "" FORCE)
set(SYSTEM_DYNAMIC_RUNTIME ON CACHE BOOL "" FORCE)
else()
set(MINIDETOUR_DYNAMIC_RUNTIME "" CACHE BOOL OFF FORCE)
set(MINIDETOUR_DYNAMIC_RUNTIME OFF CACHE BOOL "" FORCE)
set(SYSTEM_DYNAMIC_RUNTIME OFF CACHE BOOL "" FORCE)
endif()

if(NOT ${INGAMEOVERLAY_USE_SYSTEM_LIBRARIES})
  if(${INGAMEOVERLAY_USE_SPDLOG})
    add_subdirectory(deps/spdlog EXCLUDE_FROM_ALL)
  endif()
  add_subdirectory(deps/System EXCLUDE_FROM_ALL)
  add_subdirectory(deps/mini_detour EXCLUDE_FROM_ALL)
else()
  if(${INGAMEOVERLAY_USE_SPDLOG})
    find_package(spdlog CONFIG REQUIRED)
  endif()
  find_package(MiniDetour CONFIG REQUIRED)
  find_package(System CONFIG REQUIRED)
endif()

add_library(ingame_overlay
  ${INGAMEOVERLAY_SOURCES}
  ${IMGUI_SOURCES}
  ${INGAMEOVERLAY_IMGUI_HEADERS}
  ${INGAMEOVERLAY_HEADERS}
  ${PRIVATE_INGAMEOVERLAY_HEADERS}
)

set_target_properties(ingame_overlay PROPERTIES
  MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>$<$<BOOL:${INGAMEOVERLAY_DYNAMIC_RUNTIME}>:DLL>"
  POSITION_INDEPENDENT_CODE ON
  C_VISIBILITY_PRESET hidden
  CXX_VISIBILITY_PRESET hidden
  VISIBILITY_INLINES_HIDDEN ON
)

target_link_libraries(ingame_overlay
  PUBLIC

  Nemirtingas::System
  Nemirtingas::MiniDetour

  $<$<BOOL:${INGAMEOVERLAY_USE_SPDLOG}>:spdlog::spdlog_header_only>

  $<$<BOOL:${WIN32}>:opengl32>
  $<$<BOOL:${WIN32}>:dxgi>
  $<$<BOOL:${UNIX}>:dl>
  $<$<AND:$<BOOL:${UNIX}>,$<NOT:$<BOOL:${APPLE}>>>:GL>
  $<$<AND:$<BOOL:${UNIX}>,$<NOT:$<BOOL:${APPLE}>>>:X11>
  $<$<AND:$<BOOL:${UNIX}>,$<NOT:$<BOOL:${APPLE}>>>:Xi>
)

target_compile_options(ingame_overlay
  PRIVATE
  $<$<BOOL:${MSVC}>:/MP>
  $<$<BOOL:${MSVC}>:/utf-8>
)

target_include_directories(ingame_overlay
  PUBLIC
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui>
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/deps/ImGui/misc/freetype>
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/deps/cimgui>
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/src/VulkanSDK/include>
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/src/glad2/include>

  $<INSTALL_INTERFACE:include>
)

target_compile_definitions(ingame_overlay
  PRIVATE
  IMGUI_DISABLE_WIN32_DEFAULT_IME_FUNCTIONS
  $<$<BOOL:${EVERYONE_OVERLAY_DEBUG_LOG}>:EVERYONE_OVERLAY_DEBUG_LOG>
  $<$<BOOL:${INGAMEOVERLAY_USE_SPDLOG}>:INGAMEOVERLAY_USE_SPDLOG>
  $<BUILD_INTERFACE:${IMGUI_USER_CONFIG_VALUE}>
  PUBLIC
  $<INSTALL_INTERFACE:${IMGUI_USER_CONFIG_NAME_VALUE}>
  IMGUI_IMPL_OPENGL_LOADER_CUSTOM
  IMGUI_IMPL_OPENGL_LOADER_GLAD2
  IMGUI_IMPL_VULKAN_NO_PROTOTYPES
  IMGUI_DISABLE_OBSOLETE_KEYIO
  IMGUI_DISABLE_OBSOLETE_FUNCTIONS
  IMGUI_DISABLE_APPLE_GAMEPAD
)

add_library(Nemirtingas::InGameOverlay ALIAS ingame_overlay)
set_target_properties(ingame_overlay PROPERTIES EXPORT_NAME InGameOverlay)

#############################
## Everyone overlay bridge
#############################
add_library(everyone_overlay_embedded STATIC
    bridge/everyone_overlay.cpp
    bridge/debug_log.cpp
    bridge/overlay_paths.cpp
)

target_link_libraries(everyone_overlay_embedded
    PRIVATE
    Nemirtingas::InGameOverlay
    Threads::Threads
)

# Keep imgui.h configuration consistent with the ingame_overlay build.
target_compile_definitions(everyone_overlay_embedded PRIVATE
    IMGUI_DISABLE_OBSOLETE_KEYIO
    IMGUI_DISABLE_OBSOLETE_FUNCTIONS
    IMGUI_DISABLE_APPLE_GAMEPAD
    $<$<BOOL:${EVERYONE_OVERLAY_DEBUG_LOG}>:EVERYONE_OVERLAY_DEBUG_LOG>
)

set_target_properties(everyone_overlay_embedded PROPERTIES
    POSITION_INDEPENDENT_CODE ON
    C_VISIBILITY_PRESET hidden
    CXX_VISIBILITY_PRESET hidden
    VISIBILITY_INLINES_HIDDEN ON
)

if(WIN32)
    # ImGui's Win32 backend needs these; MSVC gets them via `#pragma
    # comment(lib)` which lld/mingw ignores.
    target_link_libraries(everyone_overlay_embedded PRIVATE user32 gdi32 dwmapi)
endif()


##################
## Install rules
install(TARGETS ingame_overlay EXPORT InGameOverlayTargets
  RUNTIME DESTINATION bin
  LIBRARY DESTINATION lib
  ARCHIVE DESTINATION lib
)

install(FILES ${INGAMEOVERLAY_HEADERS}
  DESTINATION include/InGameOverlay
)

install(FILES ${INGAMEOVERLAY_IMGUI_HEADERS}
  DESTINATION include/InGameOverlay/ImGui
)

# Export targets
install(
  EXPORT InGameOverlayTargets
  FILE InGameOverlayConfig.cmake
  NAMESPACE Nemirtingas::
  DESTINATION lib/cmake/InGameOverlay
)
