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

#pragma once

#include "../RendererHookInternal.h"

#include <atomic>
#include <mutex>

#include <X11/X.h> // XEvent types
#include <X11/Xlib.h> // XEvent structure
#include <X11/Xutil.h> // XEvent keysym

namespace InGameOverlay {

class X11Hook_t :
    public BaseHook_t
{
private:
    static X11Hook_t* _inst;

    // Variables
    bool _Hooked;
    bool _Initialized;
    Display* _Display;
    Window _GameWnd;

    // In (bool): Is toggle wanted
    // Out(bool): Is the overlay visible, if true, inputs will be disabled
    std::function<void()> _KeyCombinationCallback;
    std::vector<uint32_t> _NativeKeyCombination;
    Window _SavedRoot;
    Window _SavedChild;
    int _SavedCursorRX;
    int _SavedCursorRY;
    int _SavedCursorX;
    int _SavedCursorY;
    unsigned int _SavedMask;
    bool _KeyCombinationPushed;
    bool _ApplicationInputsHidden;
    bool _OverlayInputsHidden;

    // Functions
    X11Hook_t();
    int _CheckForOverlay(Display *d, int num_events);
    // Runs toggle detection + ImGui for one event. Returns true when the event
    // should be withheld from the application.
    bool _ProcessEvent(Display* d, XEvent& event, XEvent* nextEvent);

    // Hook to X11 window messages
    decltype(::XQueryPointer)* _XQueryPointer;
    decltype(::XWarpPointer)* _XWarpPointer;
    // XInput2 warp (double coordinates), resolved from libXi at runtime.
    using XIWarpPointerFn = int (*)(Display*, int, Window, Window, double, double, unsigned int, unsigned int, double, double);
    XIWarpPointerFn _XIWarpPointer;
    // XInput2 raw motion drives a virtual cursor for ImGui while app inputs
    // are hidden, because the game freely warps the real pointer. Read on a
    // separate X connection so raw events never enter the game's queue.
    std::atomic<bool> _VirtualCursorActive;
    std::mutex _VirtualCursorMutex;
    double _VirtualCursorX;
    double _VirtualCursorY;
    std::vector<std::pair<int, bool>> _PendingRawButtons;
    int _WindowWidth;
    int _WindowHeight;
    decltype(::XEventsQueued)* _XEventsQueued;
    decltype(::XPending)* _XPending;
    // Unity (among others) never calls XEventsQueued/XPending in its event loop;
    // it drains the queue with these instead, so they must be hooked too.
    decltype(::XCheckIfEvent)* _XCheckIfEvent;
    decltype(::XWindowEvent)* _XWindowEvent;
    decltype(::XIfEvent)* _XIfEvent;

    static Bool MyXQueryPointer(Display* display, Window w, Window* root_return, Window* child_return, int* root_x_return, int* root_y_return, int* win_x_return, int* win_y_return, unsigned int* mask_return);
    static int MyXWarpPointer(Display* display, Window src_w, Window dest_w, int src_x, int src_y, unsigned int src_width, unsigned int src_height, int dest_x, int dest_y);
    static int MyXIWarpPointer(Display* display, int deviceid, Window src_w, Window dest_w, double src_x, double src_y, unsigned int src_width, unsigned int src_height, double dest_x, double dest_y);
    static Bool MyOverlayXQueryPointer(Display* display, Window w, Window* root_return, Window* child_return, int* root_x_return, int* root_y_return, int* win_x_return, int* win_y_return, unsigned int* mask_return);
    void InitXInput2();
    void ProcessRawButtonEvents();
    static int MyXEventsQueued(Display * display, int mode);
    static int MyXPending(Display* display);
    static Bool MyXCheckIfEvent(Display* display, XEvent* event_return, Bool (*predicate)(Display*, XEvent*, XPointer), XPointer arg);
    static int MyXWindowEvent(Display* display, Window w, long event_mask, XEvent* event_return);
    static int MyXIfEvent(Display* display, XEvent* event_return, Bool (*predicate)(Display*, XEvent*, XPointer), XPointer arg);

public:
    std::string LibraryName;

    virtual ~X11Hook_t();

    void ResetRenderState(OverlayHookState state);
    bool SetInitialWindowSize(Window wnd);
    bool PrepareForOverlay(Window wnd);
    std::vector<Window> FindApplicationX11Window(int32_t processId);

    Window GetGameWnd() const{ return _GameWnd; }

    bool StartHook(std::function<void()>& keyCombinationCallback, ToggleKey toggleKeys[], int toggleKeysCount);
    void HideAppInputs(bool hide);
    void HideOverlayInputs(bool hide);
    static X11Hook_t* Inst();
    virtual const char* GetLibraryName() const;
};

}// namespace InGameOverlay