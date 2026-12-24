#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct AxrimeSession AxrimeSession;
typedef struct AxrimePanel AxrimePanel;
typedef struct AxrimePanelPage AxrimePanelPage;
typedef struct AxrimePanelHits AxrimePanelHits;

typedef struct {
    const uint8_t *bytes;
    size_t len;
} AxrimeText;

typedef struct {
    const uint8_t *bytes;
    uint32_t width;
    uint32_t height;
    AxrimePanelHits *hits;
} AxrimePanelPixels;

// Sessions are used exclusively on the AppKit main thread. Strings returned by
// the session stay valid until the next mutation or until the session is freed.
AxrimeSession *axrime_session_new(void);
AxrimeSession *axrime_session_new_german(void);
AxrimeSession *axrime_session_new_korean(void);
AxrimeSession *axrime_session_new_japanese(void);
void axrime_redeploy(void);
void axrime_session_free(AxrimeSession *session);
bool axrime_session_key(AxrimeSession *session, uint32_t scalar);
bool axrime_session_keypad_digit(AxrimeSession *session, uint8_t digit);
void axrime_session_delete_candidate(AxrimeSession *session);
bool axrime_session_accepts_utility_input(const AxrimeSession *session, uint32_t scalar);
void axrime_session_reset(AxrimeSession *session);
void axrime_session_set_sensitive(AxrimeSession *session, bool sensitive);
void axrime_session_finish_selection(AxrimeSession *session, bool sensitive);
bool axrime_session_commit_preedit(AxrimeSession *session);
AxrimeText axrime_session_preedit(const AxrimeSession *session);
AxrimeText axrime_session_commit(const AxrimeSession *session);
bool axrime_session_has_candidates(const AxrimeSession *session);

// The page snapshot is immutable and may be shared with the render queue.
AxrimePanelPage *axrime_panel_page_new(const AxrimeSession *session);
bool axrime_panel_page_matches(const AxrimePanelPage *page, const AxrimeSession *session);
void axrime_panel_page_free(AxrimePanelPage *page);

// Use the renderer on one serial queue. Pixels stay valid until the next draw
// or until the renderer is freed. The caller owns the returned hit regions.
// An emoji rasterizer writes a square, premultiplied RGBA image in row order.
typedef bool (*AxrimeEmojiRasterizer)(AxrimeText text, uint8_t *rgba, size_t side);
AxrimePanel *axrime_panel_new(AxrimeText languages, AxrimeEmojiRasterizer rasterize_emoji);
void axrime_panel_free(AxrimePanel *panel);
AxrimePanelPixels axrime_panel_draw(AxrimePanel *panel, const AxrimePanelPage *page, float scale, bool dark, float max_width);
void axrime_panel_hits_free(AxrimePanelHits *hits);
bool axrime_panel_click(const AxrimePanelHits *hits, AxrimeSession *session, float x, float y);
