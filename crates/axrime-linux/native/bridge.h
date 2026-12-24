#pragma once
#include <cstddef>
#include <cstdint>

struct Input;
struct InputEngine;
struct Renderer;
struct PanelFrame;
// Text is borrowed until the next key or until its session is freed.
struct Text { const uint8_t *bytes; size_t len; };
// Pixels are borrowed until the owning frame is freed.
struct Pixels { const uint8_t *pixels; uint32_t width, height; };

constexpr bool acceptsShiftedKey(uint32_t keysym) {
    return (keysym >= '!' && keysym <= '/') || (keysym >= ':' && keysym <= '@') ||
           (keysym >= '[' && keysym <= '`') || (keysym >= '{' && keysym <= '~') ||
           (keysym >= 'A' && keysym <= 'F');
}

extern "C" {
InputEngine *axrime_linux_engine_new(const char *dictionary_directory);
void axrime_linux_engine_free(InputEngine *);
Input *axrime_linux_session_new(const InputEngine *);
void axrime_linux_session_free(Input *);
bool axrime_linux_key(Input *, uint32_t keysym);
bool axrime_linux_select(Input *, size_t index);
bool axrime_linux_number_keys(const Input *);
void axrime_linux_reset(Input *);
void axrime_linux_set_sensitive(Input *, bool);
void axrime_linux_finish_selection(Input *);
bool axrime_linux_delete_candidate(Input *);
Text axrime_linux_preedit(const Input *);
Text axrime_linux_commit(const Input *);
Text axrime_linux_candidate(const Input *, size_t index);
size_t axrime_linux_page_size(const Input *);
size_t axrime_linux_selected(const Input *);
bool axrime_linux_has_previous(const Input *);
bool axrime_linux_has_next(const Input *);

Renderer *axrime_linux_panel_new(const char *locale);
void axrime_linux_panel_free(Renderer *);
int axrime_linux_panel_fd(const Renderer *);
bool axrime_linux_panel_submit(const Renderer *, const Input *);
void axrime_linux_panel_clear(const Renderer *);
PanelFrame *axrime_linux_panel_take_frame(const Renderer *);
void axrime_linux_frame_free(PanelFrame *);
Pixels axrime_linux_frame_pixels(const PanelFrame *);
bool axrime_linux_frame_click(const PanelFrame *, Input *, float x, float y);
}
