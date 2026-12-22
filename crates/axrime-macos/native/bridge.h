#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct AxrimeSession AxrimeSession;
typedef struct AxrimePanel AxrimePanel;

typedef struct {
    const uint8_t *bytes;
    size_t len;
} AxrimeText;

typedef struct {
    float width;
    float height;
} AxrimePanelSize;

// Handles are used exclusively on the AppKit main thread. Strings returned by
// the session stay valid until the next mutation or until the session is freed.
AxrimeSession *axrime_session_new(void);
void axrime_session_free(AxrimeSession *session);
bool axrime_session_key(AxrimeSession *session, uint32_t scalar);
bool axrime_session_commit_preedit(AxrimeSession *session);
AxrimeText axrime_session_preedit(const AxrimeSession *session);
AxrimeText axrime_session_commit(const AxrimeSession *session);
bool axrime_session_has_candidates(const AxrimeSession *session);
AxrimePanelSize axrime_session_panel_size(const AxrimeSession *session);

// The CAMetalLayer must outlive the returned handle.
AxrimePanel *axrime_panel_new(void *layer, AxrimeText languages);
void axrime_panel_free(AxrimePanel *panel);
bool axrime_panel_draw(AxrimePanel *panel, const AxrimeSession *session, float scale, bool dark);
bool axrime_panel_click(const AxrimePanel *panel, AxrimeSession *session, float x, float y);
