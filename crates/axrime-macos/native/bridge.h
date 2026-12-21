#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct AxrimeSession AxrimeSession;
typedef struct AxrimePanel AxrimePanel;

typedef struct {
    const uint8_t *bytes;
    size_t len;
} AxrimeText;

// Handles are used exclusively on the AppKit main thread. Strings returned by
// the session stay valid until the next key or until the session is freed.
AxrimeSession *axrime_session_new(void);
void axrime_session_free(AxrimeSession *session);
bool axrime_session_key(AxrimeSession *session, uint32_t scalar);
AxrimeText axrime_session_preedit(const AxrimeSession *session);
AxrimeText axrime_session_commit(const AxrimeSession *session);
float axrime_session_panel_height(const AxrimeSession *session);

// The CAMetalLayer must outlive the returned handle.
AxrimePanel *axrime_panel_new(void *layer, AxrimeText languages);
void axrime_panel_free(AxrimePanel *panel);
float axrime_panel_width(void);
bool axrime_panel_draw(AxrimePanel *panel, const AxrimeSession *session, float scale, bool dark);
bool axrime_panel_click(const AxrimePanel *panel, AxrimeSession *session, float x, float y);
