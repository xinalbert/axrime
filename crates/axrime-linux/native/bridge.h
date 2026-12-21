#pragma once
#include <cstddef>
#include <cstdint>

struct Input;
struct SoftwarePanel;
// Text is borrowed until the next key or until its session is freed.
struct Text { const uint8_t *bytes; size_t len; };
// The frame is borrowed until the next draw or until its panel is freed.
struct Frame { const uint8_t *pixels; uint32_t width, height; };

extern "C" {
Input *axrime_linux_session_new();
void axrime_linux_session_free(Input *);
bool axrime_linux_key(Input *, uint32_t keysym);
Text axrime_linux_preedit(const Input *);
Text axrime_linux_commit(const Input *);
Text axrime_linux_candidate(const Input *, size_t index);
size_t axrime_linux_page_size(const Input *);
size_t axrime_linux_selected(const Input *);
bool axrime_linux_has_previous(const Input *);
bool axrime_linux_has_next(const Input *);

SoftwarePanel *axrime_linux_panel_new(const char *locale);
void axrime_linux_panel_free(SoftwarePanel *);
Frame axrime_linux_panel_draw(SoftwarePanel *, const Input *);
bool axrime_linux_panel_click(const SoftwarePanel *, Input *, float x, float y);
}
