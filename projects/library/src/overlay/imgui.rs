use std::ffi::CString;
use std::os::raw::c_char;

use std::ptr;

use super::imgui_ffi as raw;

pub(crate) type Key = raw::ImGuiKey;
pub(crate) type Color = raw::ImU32;

pub const WINDOW_NO_TITLE_BAR: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoTitleBar as raw::ImGuiWindowFlags;
pub const WINDOW_NO_RESIZE: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoResize as raw::ImGuiWindowFlags;
pub const WINDOW_NO_MOVE: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoMove as raw::ImGuiWindowFlags;
pub const WINDOW_NO_COLLAPSE: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoCollapse as raw::ImGuiWindowFlags;
pub const WINDOW_NO_BRING_TO_FRONT: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoBringToFrontOnFocus as raw::ImGuiWindowFlags;
pub const WINDOW_ALWAYS_AUTO_RESIZE: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_AlwaysAutoResize as raw::ImGuiWindowFlags;
pub const WINDOW_NO_SAVED_SETTINGS: raw::ImGuiWindowFlags =
    raw::ImGuiWindowFlags__ImGuiWindowFlags_NoSavedSettings as raw::ImGuiWindowFlags;
pub const CONFIG_ALWAYS: raw::ImGuiCond = raw::ImGuiCond__ImGuiCond_Always as raw::ImGuiCond;
pub const CHILD_BORDERS: raw::ImGuiChildFlags =
    raw::ImGuiChildFlags__ImGuiChildFlags_Borders as raw::ImGuiChildFlags;
pub const INPUT_ENTER_RETURNS_TRUE: raw::ImGuiInputTextFlags =
    raw::ImGuiInputTextFlags__ImGuiInputTextFlags_EnterReturnsTrue as raw::ImGuiInputTextFlags;
pub const MOUSE_LEFT: raw::ImGuiMouseButton =
    raw::ImGuiMouseButton__ImGuiMouseButton_Left as raw::ImGuiMouseButton;
pub const POPUP_ANY: raw::ImGuiPopupFlags =
    raw::ImGuiPopupFlags__ImGuiPopupFlags_AnyPopup as raw::ImGuiPopupFlags;
pub const TABLE_NO_SAVED_SETTINGS: raw::ImGuiTableFlags =
    raw::ImGuiTableFlags__ImGuiTableFlags_NoSavedSettings as raw::ImGuiTableFlags;
pub const TABLE_WIDTH_FIXED: raw::ImGuiTableColumnFlags =
    raw::ImGuiTableColumnFlags__ImGuiTableColumnFlags_WidthFixed as raw::ImGuiTableColumnFlags;
pub const TABLE_WIDTH_STRETCH: raw::ImGuiTableColumnFlags =
    raw::ImGuiTableColumnFlags__ImGuiTableColumnFlags_WidthStretch as raw::ImGuiTableColumnFlags;
pub const TAB_SET_SELECTED: raw::ImGuiTabItemFlags =
    raw::ImGuiTabItemFlags__ImGuiTabItemFlags_SetSelected as raw::ImGuiTabItemFlags;
pub const TAB_ITEM_LEADING: raw::ImGuiTabItemFlags =
    raw::ImGuiTabItemFlags__ImGuiTabItemFlags_Leading as raw::ImGuiTabItemFlags;
pub const COLOR_TEXT_DISABLED: raw::ImGuiCol =
    raw::ImGuiCol__ImGuiCol_TextDisabled as raw::ImGuiCol;
pub const COLOR_TEXT: raw::ImGuiCol = raw::ImGuiCol__ImGuiCol_Text as raw::ImGuiCol;

pub const KEY_TAB: Key = raw::ImGuiKey_ImGuiKey_Tab;
pub const KEY_ESCAPE: Key = raw::ImGuiKey_ImGuiKey_Escape;
const KEY_ZERO: Key = raw::ImGuiKey_ImGuiKey_0;
const KEY_A: Key = raw::ImGuiKey_ImGuiKey_A;

pub fn key(character: char) -> Key {
    match character {
        '0'..='9' => KEY_ZERO + character as Key - '0' as Key,
        'A'..='Z' => KEY_A + character as Key - 'A' as Key,
        _ => 0,
    }
}

pub fn vec2(x: f32, y: f32) -> raw::ImVec2_c {
    raw::ImVec2_c { x, y }
}

pub fn display_size() -> raw::ImVec2_c {
    unsafe { (*raw::igGetIO_Nil()).DisplaySize }
}

pub fn set_mouse_draw_cursor(enabled: bool) {
    unsafe {
        (*raw::igGetIO_Nil()).MouseDrawCursor = enabled;
    }
}

pub fn take_toggle_character(character: char) -> bool {
    if character == '\0' {
        return false;
    }
    unsafe {
        let io = &mut *raw::igGetIO_Nil();
        let characters = io.InputQueueCharacters;
        if characters.Data.is_null() || characters.Size <= 0 {
            return false;
        }
        for index in 0..characters.Size {
            if *characters.Data.add(index as usize) == character as u16 {
                io.InputQueueCharacters.Size = 0;
                return true;
            }
        }
    }
    false
}
pub fn style() -> &'static raw::ImGuiStyle {
    unsafe { &*raw::igGetStyle() }
}

pub fn ui_scale() -> f32 {
    style().FontScaleMain
}

fn string(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

pub fn text(value: &str) {
    let value = string(value);
    unsafe { raw::igTextUnformatted(value.as_ptr(), ptr::null()) };
}

pub fn text_disabled_wrapped(value: &str) {
    let tint = style_color_u32(COLOR_TEXT_DISABLED);
    unsafe {
        raw::igPushStyleColor_U32(COLOR_TEXT, tint);
        raw::igPushTextWrapPos(0.0);
    }
    text(value);
    unsafe {
        raw::igPopTextWrapPos();
        raw::igPopStyleColor(1);
    }
}

pub fn text_disabled(value: &str) {
    let tint = style_color_u32(COLOR_TEXT_DISABLED);
    unsafe { raw::igPushStyleColor_U32(COLOR_TEXT, tint) };
    text(value);
    unsafe { raw::igPopStyleColor(1) };
}
pub fn text_colored_wrapped(color: Color, value: &str) {
    unsafe {
        raw::igPushStyleColor_U32(COLOR_TEXT, color);
        raw::igPushTextWrapPos(0.0);
    }
    text(value);
    unsafe {
        raw::igPopTextWrapPos();
        raw::igPopStyleColor(1);
    }
}
pub fn text_bold(value: &str) {
    text(value);
    let position = item_rect_min();
    let offset = (font_size() * 0.04).max(0.5);
    let value = string(value);
    unsafe {
        raw::ImDrawList_AddText_Vec2(
            raw::igGetWindowDrawList(),
            vec2(position.x + offset, position.y),
            raw::igGetColorU32_Col(COLOR_TEXT, 1.0),
            value.as_ptr(),
            ptr::null(),
        );
    }
}

pub fn button(label: &str) -> bool {
    let label = string(label);
    unsafe { raw::igButton(label.as_ptr(), vec2(0.0, 0.0)) }
}

pub fn small_button(label: &str) -> bool {
    let label = string(label);
    unsafe { raw::igSmallButton(label.as_ptr()) }
}

pub fn checkbox(label: &str, value: &mut bool) -> bool {
    let label = string(label);
    unsafe { raw::igCheckbox(label.as_ptr(), value) }
}

pub fn radio(label: &str, active: bool) -> bool {
    let label = string(label);
    unsafe { raw::igRadioButton_Bool(label.as_ptr(), active) }
}

pub fn selectable(label: &str, selected: bool) -> bool {
    selectable_with_size(label, selected, vec2(0.0, 0.0))
}

pub fn selectable_with_size(label: &str, selected: bool, size: raw::ImVec2_c) -> bool {
    let label = string(label);
    unsafe { raw::igSelectable_Bool(label.as_ptr(), selected, 0, size) }
}

pub fn input_text(
    label: &str,
    hint: &str,
    buffer: &mut [u8],
    flags: raw::ImGuiInputTextFlags,
) -> bool {
    let label = string(label);
    let hint = string(hint);
    unsafe {
        raw::igInputTextWithHint(
            label.as_ptr(),
            hint.as_ptr(),
            buffer.as_mut_ptr().cast::<c_char>(),
            buffer.len(),
            flags,
            None,
            ptr::null_mut(),
        )
    }
}

pub fn input_float(label: &str, value: &mut f32, format: &str) -> bool {
    let label = string(label);
    let format = string(format);
    unsafe { raw::igInputFloat(label.as_ptr(), value, 0.0, 0.0, format.as_ptr(), 0) }
}

pub fn color_edit3(label: &str, color: &mut [f32; 3]) -> bool {
    let label = string(label);
    let flags = raw::ImGuiColorEditFlags__ImGuiColorEditFlags_NoInputs as raw::ImGuiColorEditFlags;
    unsafe { raw::igColorEdit3(label.as_ptr(), color.as_mut_ptr(), flags) }
}

pub fn slider_float(
    label: &str,
    value: &mut f32,
    minimum: f32,
    maximum: f32,
    format: &str,
) -> bool {
    let label = string(label);
    let format = string(format);
    unsafe {
        raw::igSliderFloat(
            label.as_ptr(),
            value,
            minimum,
            maximum,
            format.as_ptr(),
            0,
        )
    }
}

pub fn input_width(width: f32) {
    unsafe { raw::igSetNextItemWidth(width) };
}

pub fn same_line() {
    same_line_with_spacing(-1.0);
}

pub fn same_line_with_spacing(spacing: f32) {
    unsafe { raw::igSameLine(0.0, spacing) };
}

pub fn spacing() {
    unsafe { raw::igSpacing() };
}

pub fn separator() {
    unsafe { raw::igSeparator() };
}

pub fn dummy(size: raw::ImVec2_c) {
    unsafe { raw::igDummy(size) };
}

pub fn indent(width: f32) {
    unsafe { raw::igIndent(width) };
}

pub fn unindent(width: f32) {
    unsafe { raw::igUnindent(width) };
}

pub fn begin_disabled(disabled: bool) {
    unsafe { raw::igBeginDisabled(disabled) };
}

pub fn end_disabled() {
    unsafe { raw::igEndDisabled() };
}

pub fn text_link(label: &str) -> bool {
    let label = string(label);
    unsafe { raw::igTextLink(label.as_ptr()) }
}

pub fn set_tooltip(value: &str) {
    let value = string(value);
    unsafe { raw::igSetItemTooltip(value.as_ptr()) };
}

pub fn set_keyboard_focus_here() {
    unsafe { raw::igSetKeyboardFocusHere(0) };
}

pub fn is_key_pressed(key: Key) -> bool {
    unsafe { raw::igIsKeyPressed_Bool(key, false) }
}

pub fn is_item_active() -> bool {
    unsafe { raw::igIsItemActive() }
}

pub fn is_item_deactivated_after_edit() -> bool {
    unsafe { raw::igIsItemDeactivatedAfterEdit() }
}

pub fn is_mouse_down(button: raw::ImGuiMouseButton) -> bool {
    unsafe { raw::igIsMouseDown_Nil(button) }
}

pub fn is_popup_open() -> bool {
    unsafe { raw::igIsPopupOpen_Str(ptr::null(), POPUP_ANY) }
}

pub fn open_popup(id: &str) {
    let id = string(id);
    unsafe { raw::igOpenPopup_Str(id.as_ptr(), 0) };
}

pub fn close_current_popup() {
    unsafe { raw::igCloseCurrentPopup() };
}

pub fn begin_popup_modal(name: &str) -> bool {
    let name = string(name);
    unsafe { raw::igBeginPopupModal(name.as_ptr(), ptr::null_mut(), WINDOW_ALWAYS_AUTO_RESIZE) }
}

pub fn end_popup() {
    unsafe { raw::igEndPopup() };
}

pub fn begin_child(id: &str, size: raw::ImVec2_c, child_flags: raw::ImGuiChildFlags) -> bool {
    let id = string(id);
    unsafe { raw::igBeginChild_Str(id.as_ptr(), size, child_flags, 0) }
}

pub fn end_child() {
    unsafe { raw::igEndChild() };
}

pub fn begin_table(id: &str, columns: i32) -> bool {
    let id = string(id);
    unsafe {
        raw::igBeginTable(
            id.as_ptr(),
            columns,
            TABLE_NO_SAVED_SETTINGS,
            vec2(0.0, 0.0),
            0.0,
        )
    }
}

pub fn end_table() {
    unsafe { raw::igEndTable() };
}

pub fn table_setup_column(label: &str, flags: raw::ImGuiTableColumnFlags, width: f32) {
    let label = string(label);
    unsafe { raw::igTableSetupColumn(label.as_ptr(), flags, width, 0) };
}

pub fn table_next_row() {
    unsafe { raw::igTableNextRow(0, 0.0) };
}

pub fn table_set_column(index: i32) {
    unsafe { raw::igTableSetColumnIndex(index) };
}

pub fn begin_tab_bar(id: &str) -> bool {
    let id = string(id);
    unsafe { raw::igBeginTabBar(id.as_ptr(), 0) }
}

pub fn end_tab_bar() {
    unsafe { raw::igEndTabBar() };
}

pub fn begin_tab_item(label: &str, flags: raw::ImGuiTabItemFlags) -> bool {
    let label = string(label);
    unsafe { raw::igBeginTabItem(label.as_ptr(), ptr::null_mut(), flags) }
}

pub fn tab_item_spacing(id: &str, flags: raw::ImGuiTabItemFlags, width: f32) {
    let id = string(id);
    unsafe { raw::igTabItemSpacing(id.as_ptr(), flags, width) };
}

pub fn end_tab_item() {
    unsafe { raw::igEndTabItem() };
}

pub fn current_id(id: &str) -> raw::ImGuiID {
    let id = string(id);
    unsafe { raw::igGetID_Str(id.as_ptr()) }
}

pub fn queue_first_tab_focus(tab_bar_id: raw::ImGuiID) {
    if tab_bar_id == 0 {
        return;
    }
    let tab_bar = unsafe { raw::igTabBarFindByID(tab_bar_id) };
    if tab_bar.is_null() {
        return;
    }
    let mut order = 0;
    loop {
        let tab = unsafe { raw::igTabBarFindTabByOrder(tab_bar, order) };
        if tab.is_null() {
            return;
        }
        if unsafe { (*tab).Flags } & TAB_ITEM_LEADING != 0 {
            order += 1;
            continue;
        }
        unsafe { raw::igTabBarQueueFocus_TabItemPtr(tab_bar, tab) };
        return;
    }
}

pub fn begin_combo(label: &str, preview: &str) -> bool {
    let label = string(label);
    let preview = string(preview);
    unsafe { raw::igBeginCombo(label.as_ptr(), preview.as_ptr(), 0) }
}

pub fn end_combo() {
    unsafe { raw::igEndCombo() };
}

pub fn set_item_default_focus() {
    unsafe { raw::igSetItemDefaultFocus() };
}

pub fn push_id(id: &str) {
    let id = string(id);
    unsafe { raw::igPushID_Str(id.as_ptr()) };
}

pub fn push_id_int(id: i32) {
    unsafe { raw::igPushID_Int(id) };
}

pub fn pop_id() {
    unsafe { raw::igPopID() };
}

pub fn push_font() {
    unsafe { raw::igPushFont(ptr::null_mut(), style().FontSizeBase) };
}

pub fn push_font_scaled(scale: f32) {
    unsafe { raw::igPushFont(ptr::null_mut(), style().FontSizeBase * scale) };
}

pub fn pop_font() {
    unsafe { raw::igPopFont() };
}

pub fn set_next_window_pos(position: raw::ImVec2_c) {
    unsafe { raw::igSetNextWindowPos(position, CONFIG_ALWAYS, vec2(0.0, 0.0)) };
}

pub fn set_next_window_pos_pivot(position: raw::ImVec2_c, pivot: raw::ImVec2_c) {
    unsafe { raw::igSetNextWindowPos(position, CONFIG_ALWAYS, pivot) };
}

pub fn scroll_here_y(center_y_ratio: f32) {
    unsafe { raw::igSetScrollHereY(center_y_ratio) };
}

pub fn set_next_window_size(size: raw::ImVec2_c) {
    unsafe { raw::igSetNextWindowSize(size, CONFIG_ALWAYS) };
}

pub fn begin_window(name: &str, flags: raw::ImGuiWindowFlags) {
    let name = string(name);
    unsafe { raw::igBegin(name.as_ptr(), ptr::null_mut(), flags) };
}

pub fn end_window() {
    unsafe { raw::igEnd() };
}

pub fn cursor_screen_pos() -> raw::ImVec2_c {
    unsafe { raw::igGetCursorScreenPos() }
}

pub fn set_cursor_screen_pos(position: raw::ImVec2_c) {
    unsafe { raw::igSetCursorScreenPos(position) };
}

pub fn cursor_pos_x() -> f32 {
    unsafe { raw::igGetCursorPosX() }
}

pub fn set_cursor_pos_x(x: f32) {
    unsafe { raw::igSetCursorPosX(x) };
}

pub fn content_region_avail() -> raw::ImVec2_c {
    unsafe { raw::igGetContentRegionAvail() }
}

pub fn window_pos() -> raw::ImVec2_c {
    unsafe { raw::igGetWindowPos() }
}

pub fn window_size() -> raw::ImVec2_c {
    unsafe { raw::igGetWindowSize() }
}

pub fn frame_height() -> f32 {
    unsafe { raw::igGetFrameHeight() }
}

pub fn text_line_height() -> f32 {
    unsafe { raw::igGetTextLineHeight() }
}

pub fn text_line_height_with_spacing() -> f32 {
    unsafe { raw::igGetTextLineHeightWithSpacing() }
}

pub fn text_size(value: &str) -> raw::ImVec2_c {
    let value = string(value);
    unsafe { raw::igCalcTextSize(value.as_ptr(), ptr::null(), false, 0.0) }
}

pub fn font_size() -> f32 {
    unsafe { raw::igGetFontSize() }
}

pub fn item_rect_min() -> raw::ImVec2_c {
    unsafe { raw::igGetItemRectMin() }
}

pub fn time() -> f64 {
    unsafe { raw::igGetTime() }
}

pub fn color_u32(index: raw::ImGuiCol) -> Color {
    style_color_u32(index)
}

fn style_color_u32(index: raw::ImGuiCol) -> Color {
    let color = style().Colors[index as usize];
    let r = (color.x.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (color.y.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (color.z.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (color.w.clamp(0.0, 1.0) * 255.0).round() as u32;
    r | (g << 8) | (b << 16) | (a << 24)
}

pub fn set_alpha(alpha: f32) {
    unsafe { (*raw::igGetStyle()).Alpha = alpha };
}

fn with_style_alpha(color: Color) -> Color {
    unsafe { raw::igGetColorU32_U32(color, 1.0) }
}

pub fn window_draw_list() -> *mut raw::ImDrawList {
    unsafe { raw::igGetWindowDrawList() }
}

pub fn push_clip_rect(draw: *mut raw::ImDrawList, min: raw::ImVec2_c, max: raw::ImVec2_c) {
    unsafe { raw::ImDrawList_PushClipRect(draw, min, max, true) };
}

pub fn pop_clip_rect(draw: *mut raw::ImDrawList) {
    unsafe { raw::ImDrawList_PopClipRect(draw) };
}

pub fn background_draw_list() -> *mut raw::ImDrawList {
    unsafe { raw::igGetBackgroundDrawList_Nil() }
}

pub fn font() -> *mut raw::ImFont {
    unsafe { raw::igGetFont() }
}

pub fn calc_text_size(font: *mut raw::ImFont, size: f32, value: &str) -> raw::ImVec2_c {
    let value = string(value);
    unsafe {
        raw::ImFont_CalcTextSizeA(
            font,
            size,
            f32::MAX,
            0.0,
            value.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
        )
    }
}

pub fn add_text(
    draw: *mut raw::ImDrawList,
    font: *mut raw::ImFont,
    size: f32,
    pos: raw::ImVec2_c,
    tint: Color,
    value: &str,
) {
    let value = string(value);
    unsafe {
        raw::ImDrawList_AddText_FontPtr(
            draw,
            font,
            size,
            pos,
            with_style_alpha(tint),
            value.as_ptr(),
            ptr::null(),
            0.0,
            ptr::null(),
        );
    }
}

pub fn add_rect_filled(
    draw: *mut raw::ImDrawList,
    min: raw::ImVec2_c,
    max: raw::ImVec2_c,
    tint: Color,
) {
    add_rect_filled_rounded(draw, min, max, tint, 0.0);
}

pub fn add_rect_filled_rounded(
    draw: *mut raw::ImDrawList,
    min: raw::ImVec2_c,
    max: raw::ImVec2_c,
    tint: Color,
    rounding: f32,
) {
    unsafe { raw::ImDrawList_AddRectFilled(draw, min, max, with_style_alpha(tint), rounding, 0) };
}

pub fn add_rect(
    draw: *mut raw::ImDrawList,
    min: raw::ImVec2_c,
    max: raw::ImVec2_c,
    tint: Color,
    rounding: f32,
    thickness: f32,
) {
    unsafe {
        raw::ImDrawList_AddRect(
            draw,
            min,
            max,
            with_style_alpha(tint),
            rounding,
            thickness,
            0,
        )
    };
}

pub fn add_line(
    draw: *mut raw::ImDrawList,
    from: raw::ImVec2_c,
    to: raw::ImVec2_c,
    tint: Color,
    thickness: f32,
) {
    unsafe { raw::ImDrawList_AddLine(draw, from, to, with_style_alpha(tint), thickness) };
}

pub fn add_convex_poly_filled(draw: *mut raw::ImDrawList, points: &[raw::ImVec2_c], tint: Color) {
    unsafe {
        raw::ImDrawList_AddConvexPolyFilled(
            draw,
            points.as_ptr(),
            points.len() as i32,
            with_style_alpha(tint),
        );
    }
}

pub fn open_in_shell(url: &str) {
    let url = string(url);
    unsafe {
        let platform = raw::igGetPlatformIO_Nil();
        if platform.is_null() {
            return;
        }
        if let Some(open) = (*platform).Platform_OpenInShellFn {
            open(raw::igGetCurrentContext(), url.as_ptr());
        }
    }
}
