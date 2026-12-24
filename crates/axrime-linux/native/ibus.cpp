#include "bridge.h"
#include <ibus.h>
#include <memory>

struct AxRimeIBus {
    IBusEngine parent;
    Input *input;
    bool sensitive;
};
using AxRimeIBusClass = IBusEngineClass;
G_DEFINE_TYPE(AxRimeIBus, axrime_ibus, IBUS_TYPE_ENGINE)

namespace {
constexpr auto engineName = "axrime";
constexpr auto serviceName = "org.freedesktop.IBus.AxRime";
constexpr auto settingsProperty = "axrime-settings";
InputEngine *inputEngine;

AxRimeIBus *instance(IBusEngine *engine) {
    return reinterpret_cast<AxRimeIBus *>(engine);
}

IBusText *text(Text value) {
    if (!value.len) {
        return ibus_text_new_from_static_string("");
    }
    auto *copy = g_strndup(reinterpret_cast<const char *>(value.bytes), value.len);
    auto *result = ibus_text_new_from_string(copy);
    g_free(copy);
    return result;
}

void hide(IBusEngine *engine) {
    ibus_engine_hide_preedit_text(engine);
    ibus_engine_hide_lookup_table(engine);
}

void reset(IBusEngine *engine) {
    if (auto *input = instance(engine)->input) {
        axrime_linux_reset(input);
    }
    hide(engine);
}

void update(IBusEngine *engine, Input *input) {
    const auto commit = axrime_linux_commit(input);
    if (commit.len) {
        ibus_engine_commit_text(engine, text(commit));
        axrime_linux_finish_selection(input);
    }
    const auto preedit = axrime_linux_preedit(input);
    if (!preedit.len) {
        hide(engine);
        return;
    }

    auto *preeditText = text(preedit);
    const auto cursor = g_utf8_strlen(reinterpret_cast<const char *>(preedit.bytes), preedit.len);
    ibus_engine_update_preedit_text_with_mode(
        engine, preeditText, cursor, TRUE, IBUS_ENGINE_PREEDIT_CLEAR);

    if (!axrime_linux_candidate(input, 0).len) {
        ibus_engine_hide_lookup_table(engine);
        return;
    }
    auto *table = ibus_lookup_table_new(axrime_linux_page_size(input),
                                       axrime_linux_selected(input), TRUE, FALSE);
    for (size_t index = 0; ; ++index) {
        const auto candidate = axrime_linux_candidate(input, index);
        if (!candidate.len) {
            break;
        }
        ibus_lookup_table_append_candidate(table, text(candidate));
        if (!axrime_linux_number_keys(input)) {
            ibus_lookup_table_append_label(table, ibus_text_new_from_static_string(""));
        }
    }
    ibus_engine_update_lookup_table(engine, table, TRUE);
}

bool key(IBusEngine *engine, guint keyval) {
    const auto *self = instance(engine);
    auto *input = self->input;
    if (!input || self->sensitive || !axrime_linux_key(input, keyval)) {
        return false;
    }
    update(engine, input);
    return true;
}

gboolean processKey(IBusEngine *engine, guint keyval, guint, guint modifiers) {
    constexpr guint shortcuts = IBUS_RELEASE_MASK | IBUS_CONTROL_MASK | IBUS_MOD1_MASK |
                                IBUS_SUPER_MASK | IBUS_META_MASK | IBUS_HYPER_MASK;
    if (keyval == IBUS_KEY_Delete &&
        (modifiers & (shortcuts | IBUS_SHIFT_MASK)) == IBUS_CONTROL_MASK) {
        auto *input = instance(engine)->input;
        if (!input || !axrime_linux_delete_candidate(input)) return FALSE;
        update(engine, input);
        return TRUE;
    }
    return !(modifiers & shortcuts) &&
           (!(modifiers & IBUS_SHIFT_MASK) || acceptsShiftedKey(keyval)) && key(engine, keyval);
}

void click(IBusEngine *engine, guint index, guint button, guint) {
    const auto *self = instance(engine);
    if (self->input && !self->sensitive && button == 1 &&
        index < axrime_linux_page_size(self->input) && axrime_linux_select(self->input, index)) {
        update(engine, self->input);
    }
}

void contentType(IBusEngine *engine, guint purpose, guint hints) {
    auto *self = instance(engine);
    const bool sensitive = purpose == IBUS_INPUT_PURPOSE_PASSWORD ||
                           purpose == IBUS_INPUT_PURPOSE_PIN || (hints & IBUS_INPUT_HINT_PRIVATE);
    if (sensitive != self->sensitive) {
        self->sensitive = sensitive;
        if (self->input) axrime_linux_set_sensitive(self->input, sensitive);
        hide(engine);
    }
}

void focusIn(IBusEngine *engine) {
    auto *properties = ibus_prop_list_new();
    ibus_prop_list_append(properties, ibus_property_new(
        settingsProperty, PROP_TYPE_NORMAL, ibus_text_new_from_static_string("AxRime Settings…"),
        "preferences-system", nullptr, TRUE, TRUE, PROP_STATE_UNCHECKED, nullptr));
    ibus_engine_register_properties(engine, properties);
}

void activateProperty(IBusEngine *, const gchar *name, guint) {
    if (g_strcmp0(name, settingsProperty) != 0) return;
    gchar executable[] = AXRIME_SETTINGS_COMMAND;
    gchar *argv[] = {executable, nullptr};
    GError *error = nullptr;
    if (!g_spawn_async(nullptr, argv, nullptr, G_SPAWN_DEFAULT, nullptr, nullptr, nullptr, &error)) {
        g_warning("Could not open AxRime Settings: %s", error->message);
        g_error_free(error);
    }
}

void finalize(GObject *object) {
    axrime_linux_session_free(reinterpret_cast<AxRimeIBus *>(object)->input);
    G_OBJECT_CLASS(axrime_ibus_parent_class)->finalize(object);
}
}

static void axrime_ibus_init(AxRimeIBus *self) {
    self->input = axrime_linux_session_new(inputEngine);
}

static void axrime_ibus_class_init(AxRimeIBusClass *klass) {
    G_OBJECT_CLASS(klass)->finalize = finalize;
    klass->process_key_event = processKey;
    klass->focus_in = focusIn;
    klass->focus_out = reset;
    klass->property_activate = activateProperty;
    klass->reset = reset;
    klass->disable = reset;
    klass->set_content_type = contentType;
    klass->candidate_clicked = click;
    klass->page_up = [](IBusEngine *engine) { key(engine, IBUS_KEY_Page_Up); };
    klass->page_down = [](IBusEngine *engine) { key(engine, IBUS_KEY_Page_Down); };
    klass->cursor_up = [](IBusEngine *engine) { key(engine, IBUS_KEY_Up); };
    klass->cursor_down = [](IBusEngine *engine) { key(engine, IBUS_KEY_Down); };
}

int main() {
    ibus_init();
    auto *bus = ibus_bus_new();
    if (!ibus_bus_is_connected(bus)) {
        g_object_unref(bus);
        return 1;
    }
    g_signal_connect(bus, "disconnected", G_CALLBACK(+[](IBusBus *, gpointer) { ibus_quit(); }), nullptr);
    const std::unique_ptr<InputEngine, decltype(&axrime_linux_engine_free)> engine{
        axrime_linux_engine_new(AXRIME_DICTIONARY_DIRECTORY), axrime_linux_engine_free};
    inputEngine = engine.get();
    auto *factory = ibus_factory_new(ibus_bus_get_connection(bus));
    ibus_factory_add_engine(factory, engineName, axrime_ibus_get_type());
    const auto ownership = ibus_bus_request_name(bus, serviceName, 0);
    const bool ownsName = ownership == IBUS_BUS_REQUEST_NAME_REPLY_PRIMARY_OWNER ||
                          ownership == IBUS_BUS_REQUEST_NAME_REPLY_ALREADY_OWNER;
    if (ownsName) {
        ibus_main();
    }
    g_object_unref(factory);
    g_object_unref(bus);
    return ownsName ? 0 : 1;
}
