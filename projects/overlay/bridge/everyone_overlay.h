#ifndef EVERYONE_OVERLAY_H
#define EVERYONE_OVERLAY_H

#ifdef __cplusplus
extern "C" {
#endif

int everyone_overlay_native_start(const char *native_dir,
                                  const unsigned char *font_data, int font_size);
void everyone_overlay_native_set_input_capture(int open);
float everyone_overlay_native_dpi_scale(void);

void everyone_overlay_draw(void);
void everyone_overlay_toggle(void);
void everyone_overlay_hook_ready(void);
void everyone_overlay_keyboard_capture_changed(int available);

#ifdef __cplusplus
}
#endif

#endif
