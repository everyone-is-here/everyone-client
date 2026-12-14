use super::imgui::{self, Color, vec2};
use super::imgui_ffi as raw;

const ACCENT: [f32; 4] = [0.619_607_87, 0.576_470_6, 0.768_627_46, 0.549_019_63];
const ACCENT_HOVERED: [f32; 4] = [0.737_254_9, 0.694_117_67, 0.886_274_5, 0.549_019_63];
const ACCENT_ACTIVE: [f32; 4] = [0.815_686_3, 0.772_549_03, 0.964_705_9, 0.549_019_63];
const BORDER: [f32; 4] = [0.423_529_42, 0.380_392_16, 0.572_549_05, 0.549_356_2];
const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 0.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

const COLORS: &[(u32, [f32; 4])] = &[
    (raw::ImGuiCol__ImGuiCol_Text, WHITE),
    (
        raw::ImGuiCol__ImGuiCol_TextDisabled,
        [1.0, 1.0, 1.0, 0.360_515],
    ),
    (
        raw::ImGuiCol__ImGuiCol_WindowBg,
        [0.098_039_22, 0.098_039_22, 0.098_039_22, 1.0],
    ),
    (raw::ImGuiCol__ImGuiCol_ChildBg, [1.0, 0.0, 0.0, 0.0]),
    (
        raw::ImGuiCol__ImGuiCol_PopupBg,
        [0.098_039_22, 0.098_039_22, 0.098_039_22, 1.0],
    ),
    (raw::ImGuiCol__ImGuiCol_Border, BORDER),
    (raw::ImGuiCol__ImGuiCol_BorderShadow, CLEAR),
    (
        raw::ImGuiCol__ImGuiCol_FrameBg,
        [0.156_862_75, 0.156_862_75, 0.156_862_75, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_FrameBgHovered,
        [0.380_392_16, 0.423_529_42, 0.572_549_05, 0.549_019_63],
    ),
    (raw::ImGuiCol__ImGuiCol_FrameBgActive, ACCENT),
    (
        raw::ImGuiCol__ImGuiCol_TitleBg,
        [0.098_039_22, 0.098_039_22, 0.098_039_22, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TitleBgActive,
        [0.098_039_22, 0.098_039_22, 0.098_039_22, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TitleBgCollapsed,
        [0.258_823_54, 0.258_823_54, 0.258_823_54, 0.0],
    ),
    (raw::ImGuiCol__ImGuiCol_MenuBarBg, CLEAR),
    (
        raw::ImGuiCol__ImGuiCol_ScrollbarBg,
        [0.156_862_75, 0.156_862_75, 0.156_862_75, 0.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_ScrollbarGrab,
        [0.156_862_75, 0.156_862_75, 0.156_862_75, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_ScrollbarGrabHovered,
        [0.235_294_12, 0.235_294_12, 0.235_294_12, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_ScrollbarGrabActive,
        [0.294_117_66, 0.294_117_66, 0.294_117_66, 1.0],
    ),
    (raw::ImGuiCol__ImGuiCol_CheckMark, ACCENT),
    (raw::ImGuiCol__ImGuiCol_CheckboxSelectedBg, ACCENT),
    (raw::ImGuiCol__ImGuiCol_SliderGrab, ACCENT),
    (raw::ImGuiCol__ImGuiCol_SliderGrabActive, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_Button, ACCENT),
    (raw::ImGuiCol__ImGuiCol_ButtonHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_ButtonActive, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_Header, ACCENT),
    (raw::ImGuiCol__ImGuiCol_HeaderHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_HeaderActive, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_Separator, ACCENT),
    (raw::ImGuiCol__ImGuiCol_SeparatorHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_SeparatorActive, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_ResizeGrip, ACCENT),
    (raw::ImGuiCol__ImGuiCol_ResizeGripHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_ResizeGripActive, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_InputTextCursor, WHITE),
    (raw::ImGuiCol__ImGuiCol_Tab, ACCENT),
    (raw::ImGuiCol__ImGuiCol_TabHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_TabSelected, ACCENT_ACTIVE),
    (raw::ImGuiCol__ImGuiCol_TabSelectedOverline, CLEAR),
    (
        raw::ImGuiCol__ImGuiCol_TabDimmed,
        [0.0, 0.450_980_4, 1.0, 0.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TabDimmedSelected,
        [0.133_333_34, 0.258_823_54, 0.423_529_42, 0.0],
    ),
    (raw::ImGuiCol__ImGuiCol_TabDimmedSelectedOverline, CLEAR),
    (
        raw::ImGuiCol__ImGuiCol_PlotLines,
        [0.294_117_66, 0.294_117_66, 0.294_117_66, 1.0],
    ),
    (raw::ImGuiCol__ImGuiCol_PlotLinesHovered, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_PlotHistogram, ACCENT),
    (raw::ImGuiCol__ImGuiCol_PlotHistogramHovered, ACCENT_HOVERED),
    (
        raw::ImGuiCol__ImGuiCol_TableHeaderBg,
        [0.188_235_3, 0.188_235_3, 0.2, 1.0],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TableBorderStrong,
        [0.423_529_42, 0.380_392_16, 0.572_549_05, 0.549_019_63],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TableBorderLight,
        [0.423_529_42, 0.380_392_16, 0.572_549_05, 0.291_845_5],
    ),
    (raw::ImGuiCol__ImGuiCol_TableRowBg, CLEAR),
    (
        raw::ImGuiCol__ImGuiCol_TableRowBgAlt,
        [1.0, 1.0, 1.0, 0.034_334_78],
    ),
    (
        raw::ImGuiCol__ImGuiCol_TextLink,
        [0.737_254_9, 0.694_117_67, 0.886_274_5, 1.0],
    ),
    (raw::ImGuiCol__ImGuiCol_TextSelectedBg, ACCENT_HOVERED),
    (raw::ImGuiCol__ImGuiCol_TreeLines, BORDER),
    (raw::ImGuiCol__ImGuiCol_DragDropTarget, [1.0, 1.0, 0.0, 0.9]),
    (raw::ImGuiCol__ImGuiCol_DragDropTargetBg, CLEAR),
    (raw::ImGuiCol__ImGuiCol_UnsavedMarker, WHITE),
    (raw::ImGuiCol__ImGuiCol_NavCursor, [0.0, 0.0, 0.0, 1.0]),
    (
        raw::ImGuiCol__ImGuiCol_NavWindowingHighlight,
        [1.0, 1.0, 1.0, 0.7],
    ),
    (
        raw::ImGuiCol__ImGuiCol_NavWindowingDimBg,
        [0.8, 0.8, 0.8, 0.2],
    ),
    (
        raw::ImGuiCol__ImGuiCol_ModalWindowDimBg,
        [0.8, 0.8, 0.8, 0.35],
    ),
];

pub(crate) const WINDOW_MARGIN: f32 = 16.0;
pub(crate) const MIN_UI_SCALE: f32 = 0.5;
pub(crate) const MAX_UI_SCALE: f32 = 3.0;
pub(crate) const FONT_DATA: &[u8] =
    include_bytes!("../../../overlay/deps/ImGui/misc/fonts/Roboto-Medium.ttf");
pub(crate) const TEXT_BACKDROP: Color = 0xA000_0000;
pub(crate) const SHAPE_PRIMARY: Color = 0xFFFF_FFFF;
pub(crate) const SHAPE_SECONDARY: Color = 0xFF00_0000;
pub(crate) const SUCCESS: Color = 0xFF78_DC78;
pub(crate) const ERROR: Color = 0xFFFF_7878;

pub(crate) fn text() -> Color {
    imgui::color_u32(imgui::COLOR_TEXT)
}

pub(crate) fn text_disabled() -> Color {
    imgui::color_u32(imgui::COLOR_TEXT_DISABLED)
}

pub(crate) const fn with_alpha(color: Color, alpha: u8) -> Color {
    (color & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

pub(crate) fn sanitize_ui_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE)
    } else {
        1.0
    }
}

pub(crate) fn window_margin() -> f32 {
    WINDOW_MARGIN * imgui::ui_scale()
}

pub(crate) fn apply(ui_scale: f32) {
    let scale = sanitize_ui_scale(ui_scale);
    let style = unsafe { &mut *raw::igGetStyle() };

    style.FontScaleMain = scale;
    style.Alpha = 1.0;
    style.DisabledAlpha = 0.1;
    style.WindowPadding = vec2(10.0 * scale, 10.0 * scale);
    style.WindowRounding = 10.0 * scale;
    style.WindowBorderSize = 0.0;
    style.WindowMinSize = vec2(30.0 * scale, 30.0 * scale);
    style.WindowTitleAlign = vec2(0.5, 0.5);
    style.WindowMenuButtonPosition = raw::ImGuiDir_ImGuiDir_Right;
    style.ChildRounding = 10.0 * scale;
    style.ChildBorderSize = 1.0 * scale;
    style.PopupRounding = 10.0 * scale;
    style.PopupBorderSize = 0.0;
    style.FramePadding = vec2(10.0 * scale, 3.5 * scale);
    style.FrameRounding = 10.0 * scale;
    style.FrameBorderSize = 1.0 * scale;
    style.ItemSpacing = vec2(10.0 * scale, 8.0 * scale);
    style.ItemInnerSpacing = vec2(5.0 * scale, 5.0 * scale);
    style.CellPadding = vec2(4.0 * scale, 2.0 * scale);
    style.IndentSpacing = 5.0 * scale;
    style.ColumnsMinSpacing = 5.0 * scale;
    style.ScrollbarSize = 15.0 * scale;
    style.ScrollbarRounding = 9.0 * scale;
    style.GrabMinSize = 15.0 * scale;
    style.GrabRounding = 10.0 * scale;
    style.TabRounding = 10.0 * scale;
    style.TabBorderSize = 0.0;
    style.TabCloseButtonMinWidthSelected = 0.0;
    style.TabCloseButtonMinWidthUnselected = 0.0;
    style.ColorButtonPosition = raw::ImGuiDir_ImGuiDir_Right;
    style.ButtonTextAlign = vec2(0.5, 0.5);
    style.SelectableTextAlign = vec2(0.0, 0.0);

    for &(index, color) in COLORS {
        style.Colors[index as usize] = raw::ImVec4_c {
            x: color[0],
            y: color[1],
            z: color[2],
            w: color[3],
        };
    }
}
