/*
 * Copyright (C) Nemirtingas
 * This file is part of the ingame overlay project
 *
 * The ingame overlay project is free software; you can redistribute it
 * and/or modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 3 of the License, or (at your option) any later version.
 *
 * The ingame overlay project is distributed in the hope that it will be
 * useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
 * Lesser General Public License for more details.
 *
 * You should have received a copy of the GNU Lesser General Public
 * License along with the ingame overlay project; if not, see
 * <http://www.gnu.org/licenses/>.
 */

#include "X11Hook.h"

#include "../DpiScale.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <dlfcn.h>
#include <thread>

#include <X11/extensions/XInput2.h>

#undef Status

#include <imgui.h>
#include <backends/imgui_impl_x11.h>
#include <System/Library.h>

extern int ImGui_ImplX11_EventHandler(XEvent& event, XEvent* nextEvent);

namespace InGameOverlay {

static constexpr const char X11_DLL_NAME[] = "libX11.so";

static uint16_t ReadXSettings16(const unsigned char* data, bool littleEndian)
{
    if (littleEndian)
        return static_cast<uint16_t>(data[0] | (data[1] << 8));
    return static_cast<uint16_t>((data[0] << 8) | data[1]);
}

static uint32_t ReadXSettings32(const unsigned char* data, bool littleEndian)
{
    if (littleEndian)
        return static_cast<uint32_t>(data[0])
            | (static_cast<uint32_t>(data[1]) << 8)
            | (static_cast<uint32_t>(data[2]) << 16)
            | (static_cast<uint32_t>(data[3]) << 24);
    return (static_cast<uint32_t>(data[0]) << 24)
        | (static_cast<uint32_t>(data[1]) << 16)
        | (static_cast<uint32_t>(data[2]) << 8)
        | static_cast<uint32_t>(data[3]);
}

static float ParseXftDpiResource(const char* resources)
{
    if (resources == nullptr)
        return 0.0f;

    const char* cursor = resources;
    while (*cursor != '\0')
    {
        const char* line = cursor;
        const char* end = std::strchr(cursor, '\n');
        if (end == nullptr)
            end = cursor + std::strlen(cursor);

        while (line < end && (*line == ' ' || *line == '\t'))
            ++line;

        const char* colon = std::strchr(line, ':');
        if (colon != nullptr && colon < end)
        {
            const char* keyEnd = colon;
            while (keyEnd > line && (keyEnd[-1] == ' ' || keyEnd[-1] == '\t' || keyEnd[-1] == '\r'))
                --keyEnd;

            if (keyEnd - line == 7 && std::strncmp(line, "Xft.dpi", 7) == 0)
            {
                const char* value = colon + 1;
                while (value < end && (*value == ' ' || *value == '\t'))
                    ++value;

                char* valueEnd = nullptr;
                float dpi = std::strtof(value, &valueEnd);
                if (valueEnd != value && dpi > 0.0f)
                    return dpi;
            }
        }

        cursor = *end != '\0' ? end + 1 : end;
    }

    return 0.0f;
}

static float ReadXSettingsScale(Display* display)
{
    const char* scalingFactorName = "Gdk/WindowScalingFactor";
    const char* xftDpiName = "Xft/DPI";
    int screen = DefaultScreen(display);
    char selectionName[32];
    std::snprintf(selectionName, sizeof(selectionName), "_XSETTINGS_S%d", screen);

    Atom selectionAtom = XInternAtom(display, selectionName, True);
    if (selectionAtom == None)
        return 0.0f;

    Window owner = XGetSelectionOwner(display, selectionAtom);
    if (owner == None)
        return 0.0f;

    Atom settingsAtom = XInternAtom(display, "_XSETTINGS_SETTINGS", True);
    if (settingsAtom == None)
        return 0.0f;

    Atom actualType = None;
    int actualFormat = 0;
    unsigned long itemCount = 0;
    unsigned long bytesAfter = 0;
    unsigned char* data = nullptr;
    int status = XGetWindowProperty(display, owner, settingsAtom, 0, 256 * 1024, False, settingsAtom,
        &actualType, &actualFormat, &itemCount, &bytesAfter, &data);
    if (status != Success || data == nullptr || actualFormat != 8 || itemCount < 12)
    {
        if (data != nullptr)
            XFree(data);
        return 0.0f;
    }

    float bestScale = 0.0f;
    const unsigned char* cursor = data;
    const unsigned char* end = data + itemCount;
    bool littleEndian = cursor[0] == LSBFirst;
    uint32_t settingCount = ReadXSettings32(cursor + 8, littleEndian);
    cursor += 12;

    for (uint32_t i = 0; i < settingCount && cursor + 8 <= end; ++i)
    {
        uint8_t type = cursor[0];
        uint16_t nameLength = ReadXSettings16(cursor + 2, littleEndian);
        cursor += 4;
        if (cursor + nameLength > end)
            break;

        const char* name = reinterpret_cast<const char*>(cursor);
        bool isScalingFactor = nameLength == std::strlen(scalingFactorName)
            && std::memcmp(name, scalingFactorName, nameLength) == 0;
        bool isXftDpi = nameLength == std::strlen(xftDpiName)
            && std::memcmp(name, xftDpiName, nameLength) == 0;

        cursor += nameLength;
        cursor += (4 - (nameLength & 3)) & 3;
        if (cursor + 4 > end)
            break;
        cursor += 4;

        if (type == 0)
        {
            if (cursor + 4 > end)
                break;

            int32_t value = static_cast<int32_t>(ReadXSettings32(cursor, littleEndian));
            cursor += 4;

            if (value > 0)
            {
                if (isScalingFactor)
                {
                    bestScale = std::max(bestScale, static_cast<float>(value));
                }
                else if (isXftDpi)
                {
                    float dpi = value >= 1000 ? static_cast<float>(value) / 1024.0f : static_cast<float>(value);
                    bestScale = std::max(bestScale, dpi / 96.0f);
                }
            }
        }
        else if (type == 1)
        {
            if (cursor + 4 > end)
                break;

            uint32_t valueLength = ReadXSettings32(cursor, littleEndian);
            cursor += 4;
            if (cursor + valueLength > end)
                break;
            cursor += valueLength;
            cursor += (4 - (valueLength & 3)) & 3;
        }
        else if (type == 2)
        {
            if (cursor + 8 > end)
                break;
            cursor += 8;
        }
        else
        {
            break;
        }
    }

    XFree(data);
    return bestScale;
}

static float ParseEnvScale(const char* name)
{
    const char* value = std::getenv(name);
    if (value == nullptr || *value == '\0')
        return 0.0f;

    char* valueEnd = nullptr;
    float scale = std::strtof(value, &valueEnd);
    if (valueEnd == value || !(scale > 0.0f))
        return 0.0f;

    return scale;
}

static float DetectDpiScale(Display* display)
{
    float bestScale = 1.0f;
    if (display != nullptr)
    {
        float xftDpi = ParseXftDpiResource(XResourceManagerString(display));
        if (xftDpi > 0.0f)
            bestScale = std::max(bestScale, xftDpi / 96.0f);
        bestScale = std::max(bestScale, ReadXSettingsScale(display));
    }

    bestScale = std::max(bestScale, ParseEnvScale("GDK_SCALE"));
    bestScale = std::max(bestScale, ParseEnvScale("QT_SCALE_FACTOR"));
    return std::clamp(bestScale, 1.0f, 4.0f);
}

float X11Hook_t::GetDpiScale() const
{
    return _DpiScale;
}

float GetOverlayDpiScale()
{
    return X11Hook_t::Inst()->GetDpiScale();
}

X11Hook_t* X11Hook_t::_inst = nullptr;

static std::shared_ptr<Display> GetX11Display()
{
    auto displayHandle = XOpenDisplay(nullptr);
    if (displayHandle == nullptr)
        return std::shared_ptr<Display>(nullptr);

    return std::shared_ptr<Display>(displayHandle, [](Display* handle)
    {
        if (handle != nullptr)
            XCloseDisplay(handle);
    });
}

typedef int (*EnumX11WindowsCallback_t)(Display* display, Window window, void* userParameter);

static void RunEnumX11Windows(Display* display, Window rootWindow, EnumX11WindowsCallback_t callback, void* userParameter)
{
    Window parentWindow;
    Window* childrenWindows;
    Window* child;
    unsigned int childCount;

    if (XQueryTree(display, rootWindow, &rootWindow, &parentWindow, &childrenWindows, &childCount) && childCount)
    {
        for (unsigned int i = 0; i < childCount; ++i)
        {
            if (!callback(display, childrenWindows[i], userParameter))
                return;

            RunEnumX11Windows(display, childrenWindows[i], callback, userParameter);
        }
    }
}

static void EnumX11Windows(EnumX11WindowsCallback_t callback, void* userParameter, Display* display = nullptr)
{
    std::shared_ptr<Display> localDisplay;
    if (display == nullptr)
    {
        localDisplay = GetX11Display();
        display = localDisplay.get();
    }

    if (display == nullptr)
        return;

    Window rootWindow = DefaultRootWindow(display);
    if (rootWindow == None || !callback(display, rootWindow, userParameter))
        return;

    RunEnumX11Windows(display, rootWindow, callback, userParameter);
}

static uint32_t ToggleKeyToNativeKey(InGameOverlay::ToggleKey k)
{
    struct {
        InGameOverlay::ToggleKey lib_key;
        uint32_t native_key;
    } mapping[] = {
        { InGameOverlay::ToggleKey::ALT  , XK_Alt_L     },
        { InGameOverlay::ToggleKey::CTRL , XK_Control_L },
        { InGameOverlay::ToggleKey::SHIFT, XK_Shift_L   },
        { InGameOverlay::ToggleKey::TAB  , XK_Tab       },
        { InGameOverlay::ToggleKey::F1   , XK_F1        },
        { InGameOverlay::ToggleKey::F2   , XK_F2        },
        { InGameOverlay::ToggleKey::F3   , XK_F3        },
        { InGameOverlay::ToggleKey::F4   , XK_F4        },
        { InGameOverlay::ToggleKey::F5   , XK_F5        },
        { InGameOverlay::ToggleKey::F6   , XK_F6        },
        { InGameOverlay::ToggleKey::F7   , XK_F7        },
        { InGameOverlay::ToggleKey::F8   , XK_F8        },
        { InGameOverlay::ToggleKey::F9   , XK_F9        },
        { InGameOverlay::ToggleKey::F10  , XK_F10       },
        { InGameOverlay::ToggleKey::F11  , XK_F11       },
        { InGameOverlay::ToggleKey::F12  , XK_F12       },
    };

    for (auto const& item : mapping)
    {
        if (item.lib_key == k)
            return item.native_key;
    }

    return 0;
}

static inline bool GetKeyState(Display* d, KeySym keySym, char szKey[32])
{
    int iKeyCodeToFind = XKeysymToKeycode(d, keySym);

    return szKey[iKeyCodeToFind / 8] & (1 << (iKeyCodeToFind % 8));
}

bool X11Hook_t::StartHook(std::function<void()>& keyCombinationCallback, ToggleKey toggleKeys[], int toggleKeysCount)
{
    if (!_Hooked)
    {
        if (!keyCombinationCallback)
        {
            INGAMEOVERLAY_ERROR("Failed to hook X11: No key combination callback.");
            return false;
        }

        if (toggleKeys == nullptr && toggleKeysCount > 0)
        {
            INGAMEOVERLAY_ERROR("Failed to hook X11: No key combination.");
            return false;
        }

        void* hX11 = System::Library::GetLibraryHandle(X11_DLL_NAME);
        if (hX11 == nullptr)
        {
            INGAMEOVERLAY_WARN("Failed to hook X11: Cannot find {}", X11_DLL_NAME);
            return false;
        }

        System::Library::Library libX11;
        LibraryName = System::Library::GetLibraryPath(hX11);

        if (!libX11.OpenLibrary(LibraryName, false))
        {
            INGAMEOVERLAY_WARN("Failed to hook X11: Cannot load {}", LibraryName);
            return false;
        }

        struct {
            void** func_ptr;
            void* hook_ptr;
            const char* func_name;
        } hook_array[] = {
            { (void**)&_XEventsQueued, (void*)&X11Hook_t::MyXEventsQueued, "XEventsQueued" },
            { (void**)&_XPending     , (void*)&X11Hook_t::MyXPending     , "XPending"      },
            { (void**)&_XQueryPointer, (void*)&X11Hook_t::MyXQueryPointer, "XQueryPointer" },
            { (void**)&_XWarpPointer , (void*)&X11Hook_t::MyXWarpPointer , "XWarpPointer"  },
            { (void**)&_XCheckIfEvent, (void*)&X11Hook_t::MyXCheckIfEvent, "XCheckIfEvent" },
            { (void**)&_XWindowEvent , (void*)&X11Hook_t::MyXWindowEvent , "XWindowEvent"  },
            { (void**)&_XIfEvent     , (void*)&X11Hook_t::MyXIfEvent     , "XIfEvent"      },
        };

        for (auto& entry : hook_array)
        {
            *entry.func_ptr = libX11.GetSymbol<void*>(entry.func_name);
            if (entry.func_ptr == nullptr)
            {
                INGAMEOVERLAY_ERROR("Failed to hook X11: Event function {} missing.", entry.func_name);
                return false;
            }
        }

        INGAMEOVERLAY_INFO("Hooked X11");

        _KeyCombinationCallback = std::move(keyCombinationCallback);
        
        for (int i = 0; i < toggleKeysCount; ++i)
        {
            uint32_t k = ToggleKeyToNativeKey(toggleKeys[i]);
            if (k != 0 && std::find(_NativeKeyCombination.begin(), _NativeKeyCombination.end(), k) == _NativeKeyCombination.end())
                _NativeKeyCombination.emplace_back(k);
        }

        _Hooked = true;

        BeginHook();
        
        for (auto& entry : hook_array)
        {
            HookFunc(std::make_pair(entry.func_ptr, entry.hook_ptr));
        }

        // SDL/Unity may warp through XInput2 instead of XWarpPointer.
        _XIWarpPointer = reinterpret_cast<XIWarpPointerFn>(dlsym(RTLD_DEFAULT, "XIWarpPointer"));
        if (_XIWarpPointer != nullptr)
        {
            HookFunc(std::make_pair((void**)&_XIWarpPointer, (void*)&X11Hook_t::MyXIWarpPointer));
        }

        EndHook();
    }
    return true;
}

void X11Hook_t::HideAppInputs(bool hide)
{
    _ApplicationInputsHidden = hide;
    _VirtualCursorActive.store(hide);

    // Start the virtual cursor at the real pointer when the overlay opens.
    if (hide && _Initialized && _Display != nullptr && _GameWnd != 0)
    {
        Window root, child;
        int rootX, rootY, winX, winY;
        unsigned int mask;
        if (_XQueryPointer(_Display, _GameWnd, &root, &child, &rootX, &rootY, &winX, &winY, &mask))
        {
            std::lock_guard<std::mutex> lock(_VirtualCursorMutex);
            _VirtualCursorX = winX;
            _VirtualCursorY = winY;
        }
    }
}

void X11Hook_t::HideOverlayInputs(bool hide)
{
    _OverlayInputsHidden = hide;
}

void X11Hook_t::ResetRenderState(OverlayHookState state)
{
    if (!_Initialized)
        return;

    _Display = nullptr;
    _GameWnd = 0;
    _DpiScale = 1.0f;
    _DpiCheckCountdown = 0;

    HideAppInputs(false);
    HideOverlayInputs(true);

    ImGui_ImplX11_Shutdown();
    _Initialized = false;
}

bool X11Hook_t::SetInitialWindowSize(Window wnd)
{
    // _Display is normally captured from the game's own XPending/XEventsQueued
    // calls, but those may not have happened yet (or the game may be idle), so
    // open our own connection if needed.
    if (_Display == nullptr)
        _Display = XOpenDisplay(nullptr);

    if (_Display == nullptr)
        return false;

    unsigned int width, height;
    Window unused_window;
    int unused_int;
    unsigned int unused_unsigned_int;

    XGetGeometry(_Display, wnd, &unused_window, &unused_int, &unused_int, &width, &height, &unused_unsigned_int, &unused_unsigned_int);

    ImGui::GetIO().DisplaySize = ImVec2((float)width, (float)height);
    return true;
}

bool X11Hook_t::PrepareForOverlay(Window wnd)
{
    if(!_Hooked || _Display == nullptr)
        return false;

    if (_GameWnd != wnd)
        ResetRenderState(OverlayHookState::Removing);

    if (!_Initialized)
    {
        _GameWnd = wnd;
        _DpiScale = DetectDpiScale(_Display);
        _DpiCheckCountdown = 60;

        unsigned int width, height;
        Window unused_window;
        int unused_int;
        unsigned int unused_unsigned_int;
        if (XGetGeometry(_Display, wnd, &unused_window, &unused_int, &unused_int, &width, &height, &unused_unsigned_int, &unused_unsigned_int))
        {
            _WindowWidth = static_cast<int>(width);
            _WindowHeight = static_cast<int>(height);
        }

        InitXInput2();
        ImGui_ImplX11_Init(_Display, (void*)wnd, (void*)&X11Hook_t::MyOverlayXQueryPointer);

        _Initialized = true;
    }

    if (_DpiCheckCountdown == 0)
    {
        _DpiScale = DetectDpiScale(_Display);
        _DpiCheckCountdown = 60;
    }
    else
    {
        --_DpiCheckCountdown;
    }

    if (!_OverlayInputsHidden)
    {
        ImGui_ImplX11_NewFrame();

        const ImVec2 displaySize = ImGui::GetIO().DisplaySize;
        std::lock_guard<std::mutex> lock(_VirtualCursorMutex);
        _WindowWidth = static_cast<int>(displaySize.x);
        _WindowHeight = static_cast<int>(displaySize.y);
        if (_WindowWidth > 0)
            _VirtualCursorX = std::clamp(_VirtualCursorX, 0.0, static_cast<double>(_WindowWidth));
        if (_WindowHeight > 0)
            _VirtualCursorY = std::clamp(_VirtualCursorY, 0.0, static_cast<double>(_WindowHeight));
    }

    return true;
}

std::vector<Window> X11Hook_t::FindApplicationX11Window(int32_t processId)
{
    struct
    {
        int32_t pid;
        std::vector<Window> windows;
        Atom pidAtom;
    } windowParams{
        processId,
        {},
        None
    };

    EnumX11Windows([](Display* display, Window window, void* userParameter) -> int
    {
        auto params = reinterpret_cast<decltype(windowParams)*>(userParameter);
        if (params->pidAtom == None)
            params->pidAtom = XInternAtom(display, "_NET_WM_PID", True);

        if (params->pidAtom == None)
            return 0;

        XTextProperty data;
        int status = XGetTextProperty(display, window, &data, params->pidAtom);
        if (!status || data.nitems <= 0)
            return 1;

        int32_t processId = 0;
        switch (data.format)
        {
            case 32: processId = *(int32_t*)data.value; break;
            case 16: processId = *(int16_t*)data.value; break;
            case 8 : processId = data.value[0]; break;
            default: return 1;
        }

        if (processId == params->pid)
            params->windows.emplace_back(window);

        return 1;
    }, &windowParams);

    return windowParams.windows;
}

/////////////////////////////////////////////////////////////////////////////////////
// X11 window hooks
bool IgnoreEvent(XEvent &event)
{
    switch(event.type)
    {
        // Keyboard
        case KeyPress: case KeyRelease:
        // MouseButton
        case ButtonPress: case ButtonRelease:
        // Mouse move
        case MotionNotify:
        // XInput2 events, including raw mouse motion the game would otherwise
        // use for camera look. Windows blocks the equivalent via GetRawInputData.
        case GenericEvent:
        // Copy to clipboard request
        case SelectionRequest:
            return true;
    }
    return false;
}

int X11Hook_t::_CheckForOverlay(Display *d, int num_events)
{
    if( _Initialized )
    {
        XEvent event, nextEvent;
        XEvent* pNextEvent;
        while(num_events)
        {
            XPeekEvent(d, &event);

            if (event.type == KeyRelease && num_events > 1)
            {
                XNextEvent(d, &event);
                XPeekEvent(d, &nextEvent);
                XPutBackEvent(d, &event);
                pNextEvent = &nextEvent;
                // Consume only 1 event because we don't want to send the KeyRelease event
                // but we still want to send the KeyPress event.
            }
            else
            {
                pNextEvent = nullptr;
            }

            if (!_ProcessEvent(d, event, pNextEvent))
            {
                if(num_events)
                    num_events = 1;
                break;
            }

            XNextEvent(d, &event);
            --num_events;
        }
    }
    return num_events;
}

bool X11Hook_t::_ProcessEvent(Display* d, XEvent& event, XEvent* nextEvent)
{
    if (event.type == ConfigureNotify && event.xconfigure.window == _GameWnd)
        _DpiCheckCountdown = 0;

    char szKey[32];

    bool hide_app_inputs = _ApplicationInputsHidden;
    bool hide_overlay_inputs = _OverlayInputsHidden;


    // Is the event is a key press
    if (event.type == KeyPress || event.type == KeyRelease)
    {
        XQueryKeymap(d, szKey);
        int key_count = 0;
        for (auto const& key : _NativeKeyCombination)
        {
            if (GetKeyState(d, key, szKey))
                ++key_count;
        }

        if (!_NativeKeyCombination.empty() && key_count == _NativeKeyCombination.size())
        {// All shortcut keys are pressed
            if (!_KeyCombinationPushed)
            {
                _KeyCombinationCallback();

                if (_OverlayInputsHidden)
                    hide_overlay_inputs = true;

                if (_ApplicationInputsHidden)
                {
                    hide_app_inputs = true;

                    // Save the last known cursor pos when opening the overlay
                    // so we can spoof the XQueryPointer return value.
                    _XQueryPointer(d, _GameWnd, &_SavedRoot, &_SavedChild, &_SavedCursorRX, &_SavedCursorRY, &_SavedCursorX, &_SavedCursorY, &_SavedMask);
                }

                _KeyCombinationPushed = true;
            }
        }
        else
        {
            _KeyCombinationPushed = false;
        }
    }

    if (event.type == FocusIn || event.type == FocusOut)
    {
        ImGui::GetIO().SetAppAcceptingEvents(event.type == FocusIn);
    }

    if (!hide_overlay_inputs || event.type == FocusIn || event.type == FocusOut)
    {
        ImGui_ImplX11_EventHandler(event, nextEvent);
    }

    return hide_app_inputs && IgnoreEvent(event);
}

Bool X11Hook_t::MyXQueryPointer(Display* display, Window w, Window* root_return, Window* child_return, int* root_x_return, int* root_y_return, int* win_x_return, int* win_y_return, unsigned int* mask_return)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    Bool res = inst->_XQueryPointer(display, w, root_return, child_return, root_x_return, root_y_return, win_x_return, win_y_return, mask_return);
    if (inst->_Initialized && inst->_ApplicationInputsHidden)
    {
        if (root_return   != nullptr) *root_return   = inst->_SavedRoot;
        if (child_return  != nullptr) *child_return  = inst->_SavedChild;
        if (root_x_return != nullptr) *root_x_return = inst->_SavedCursorRX;
        if (root_y_return != nullptr) *root_y_return = inst->_SavedCursorRY;
        if (win_x_return  != nullptr) *win_x_return  = inst->_SavedCursorX;
        if (win_y_return  != nullptr) *win_y_return  = inst->_SavedCursorY;
        if (mask_return   != nullptr) *mask_return   = inst->_SavedMask;
    }

    return res;
}

int X11Hook_t::MyXWarpPointer(Display* display, Window src_w, Window dest_w, int src_x, int src_y, unsigned int src_width, unsigned int src_height, int dest_x, int dest_y)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    // Games in relative-mouse mode recenter the pointer every frame. While the
    // overlay owns the mouse, swallow that recenter so the pointer is free to
    // move and ImGui's cursor can follow it. The game's own look-around uses raw
    // motion, which this does not touch.
    if (inst->_Initialized && inst->_ApplicationInputsHidden)
        return 1;

    return inst->_XWarpPointer(display, src_w, dest_w, src_x, src_y, src_width, src_height, dest_x, dest_y);
}

int X11Hook_t::MyXIWarpPointer(Display* display, int deviceid, Window src_w, Window dest_w, double src_x, double src_y, unsigned int src_width, unsigned int src_height, double dest_x, double dest_y)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    if (inst->_Initialized && inst->_ApplicationInputsHidden)
        return 1;

    return inst->_XIWarpPointer(display, deviceid, src_w, dest_w, src_x, src_y, src_width, src_height, dest_x, dest_y);
}

Bool X11Hook_t::MyOverlayXQueryPointer(Display* display, Window w, Window* root_return, Window* child_return, int* root_x_return, int* root_y_return, int* win_x_return, int* win_y_return, unsigned int* mask_return)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    if (inst->_Initialized && inst->_ApplicationInputsHidden)
    {
        std::lock_guard<std::mutex> lock(inst->_VirtualCursorMutex);
        const int x = static_cast<int>(inst->_VirtualCursorX);
        const int y = static_cast<int>(inst->_VirtualCursorY);

        if (win_x_return != nullptr) *win_x_return = x;
        if (win_y_return != nullptr) *win_y_return = y;
        if (root_x_return != nullptr) *root_x_return = x;
        if (root_y_return != nullptr) *root_y_return = y;
        if (child_return != nullptr) *child_return = 0;
        if (root_return != nullptr) *root_return = DefaultRootWindow(display);
        if (mask_return != nullptr) *mask_return = 0;
        return True;
    }

    return inst->_XQueryPointer(display, w, root_return, child_return, root_x_return, root_y_return, win_x_return, win_y_return, mask_return);
}

void X11Hook_t::InitXInput2()
{
    Display* display = XOpenDisplay(nullptr);
    if (display == nullptr)
        return;

    int event = 0;
    int error = 0;
    int opcode = -1;
    if (!XQueryExtension(display, "XInputExtension", &opcode, &event, &error))
    {
        XCloseDisplay(display);
        return;
    }

    unsigned char maskData[XIMaskLen(XI_RawMotion)] = {0};
    XISetMask(maskData, XI_RawMotion);

    XIEventMask mask;
    mask.deviceid = XIAllMasterDevices;
    mask.mask_len = sizeof(maskData);
    mask.mask = maskData;

    XISelectEvents(display, DefaultRootWindow(display), &mask, 1);
    XFlush(display);

    // Own thread so raw events never touch the game's event queue.
    std::thread([this, display, opcode]() {
        XEvent event;
        while (true)
        {
            XNextEvent(display, &event);

            if (event.type != GenericEvent || event.xcookie.extension != opcode ||
                event.xcookie.evtype != XI_RawMotion)
                continue;

            if (!XGetEventData(display, &event.xcookie))
                continue;

            if (_VirtualCursorActive.load() && event.xcookie.data != nullptr)
            {
                auto* raw = static_cast<XIRawEvent*>(event.xcookie.data);
                double deltaX = 0.0;
                double deltaY = 0.0;
                int valueIndex = 0;
                if (XIMaskIsSet(raw->valuators.mask, 0))
                    deltaX = raw->valuators.values[valueIndex++];
                if (XIMaskIsSet(raw->valuators.mask, 1))
                    deltaY = raw->valuators.values[valueIndex++];

                std::lock_guard<std::mutex> lock(_VirtualCursorMutex);
                _VirtualCursorX += deltaX;
                _VirtualCursorY += deltaY;
                if (_VirtualCursorX < 0.0) _VirtualCursorX = 0.0;
                if (_VirtualCursorY < 0.0) _VirtualCursorY = 0.0;
                if (_WindowWidth > 0 && _VirtualCursorX > _WindowWidth) _VirtualCursorX = _WindowWidth;
                if (_WindowHeight > 0 && _VirtualCursorY > _WindowHeight) _VirtualCursorY = _WindowHeight;
            }

            XFreeEventData(display, &event.xcookie);
        }
    }).detach();
}

int X11Hook_t::MyXEventsQueued(Display *display, int mode)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    int res = inst->_XEventsQueued(display, mode);

    if( res )
    {
        inst->_Display = display;
        res = inst->_CheckForOverlay(display, res);
    }

    return res;
}

int X11Hook_t::MyXPending(Display* display)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    int res = inst->_XPending(display);

    if( res )
    {
        inst->_Display = display;
        res = inst->_CheckForOverlay(display, res);
    }

    return res;
}

/////////////////////////////////////////////////////////////////////////////////////
// X11 event-retrieval hooks
//
// InGameOverlay only hooked XEventsQueued/XPending, but Unity and other engines
// drain the queue through XCheckIfEvent/XWindowEvent/XIfEvent. Without these the
// overlay's toggle keys and ImGui keyboard input never arrive.

Bool X11Hook_t::MyXCheckIfEvent(Display* display, XEvent* event_return, Bool (*predicate)(Display*, XEvent*, XPointer), XPointer arg)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    Bool res = inst->_XCheckIfEvent(display, event_return, predicate, arg);
    if (res && event_return != nullptr && inst->_Initialized)
    {
        inst->_Display = display;
        if (inst->_ProcessEvent(display, *event_return, nullptr))
            event_return->type = NoExpose;
    }

    return res;
}

int X11Hook_t::MyXWindowEvent(Display* display, Window w, long event_mask, XEvent* event_return)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    if (event_return != nullptr)
        event_return->type = 0;

    int res = inst->_XWindowEvent(display, w, event_mask, event_return);
    if (event_return != nullptr && event_return->type != 0 && inst->_Initialized)
    {
        inst->_Display = display;
        if (inst->_ProcessEvent(display, *event_return, nullptr))
            event_return->type = NoExpose;
    }

    return res;
}

int X11Hook_t::MyXIfEvent(Display* display, XEvent* event_return, Bool (*predicate)(Display*, XEvent*, XPointer), XPointer arg)
{
    X11Hook_t* inst = X11Hook_t::Inst();

    if (event_return != nullptr)
        event_return->type = 0;

    int res = inst->_XIfEvent(display, event_return, predicate, arg);
    if (event_return != nullptr && event_return->type != 0 && inst->_Initialized)
    {
        inst->_Display = display;
        if (inst->_ProcessEvent(display, *event_return, nullptr))
            event_return->type = NoExpose;
    }

    return res;
}

/////////////////////////////////////////////////////////////////////////////////////

X11Hook_t::X11Hook_t() :
    _Initialized(false),
    _Hooked(false),
    _Display(nullptr),
    _GameWnd(0),
    _KeyCombinationPushed(false),
    _ApplicationInputsHidden(false),
    _OverlayInputsHidden(true),
    _XQueryPointer(nullptr),
    _XWarpPointer(nullptr),
    _XIWarpPointer(nullptr),
    _VirtualCursorActive(false),
    _VirtualCursorX(0.0),
    _VirtualCursorY(0.0),
    _WindowWidth(0),
    _WindowHeight(0),
    _DpiScale(1.0f),
    _DpiCheckCountdown(0),
    _XEventsQueued(nullptr),
    _XPending(nullptr),
    _XCheckIfEvent(nullptr),
    _XWindowEvent(nullptr),
    _XIfEvent(nullptr)
{
}

X11Hook_t::~X11Hook_t()
{
    INGAMEOVERLAY_INFO("X11 Hook removed");

    ResetRenderState(OverlayHookState::Removing);

    _inst->UnhookAll();
    _inst = nullptr;
}

X11Hook_t* X11Hook_t::Inst()
{
    if (_inst == nullptr)
        _inst = new X11Hook_t;

    return _inst;
}

const char* X11Hook_t::GetLibraryName() const
{
    return LibraryName.c_str();
}

}// namespace InGameOverlay