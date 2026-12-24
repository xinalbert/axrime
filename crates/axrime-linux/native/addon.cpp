#include "bridge.h"
#include "x11_panel.h"
#include <cstdlib>

#include <fcitx-config/configuration.h>
#include <fcitx-config/option.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>

namespace {
FCITX_CONFIGURATION(AxRimeConfig,
    fcitx::ExternalOption settings{this, "Settings", "Open AxRime Settings in browser",
                                   "\"" AXRIME_SETTINGS_COMMAND "\""};
);

bool disabled(fcitx::InputContext *context) {
    using fcitx::CapabilityFlag;
    return context->capabilityFlags().testAny(
        fcitx::CapabilityFlags{CapabilityFlag::PasswordOrSensitive, CapabilityFlag::Disable});
}

std::string copy(Text text) {
    return {reinterpret_cast<const char *>(text.bytes), text.len};
}

class State : public fcitx::InputContextProperty {
public:
    std::unique_ptr<Input, decltype(&axrime_linux_session_free)> input{nullptr, axrime_linux_session_free};
    std::unique_ptr<X11Panel> panel;
    std::unique_ptr<fcitx::EventSource> openPanel;
};

class Candidate final : public fcitx::CandidateWord {
public:
    using Select = std::function<void(fcitx::InputContext *)>;
    Candidate(std::string text, Select select)
        : CandidateWord(fcitx::Text(std::move(text))), select_(std::move(select)) {}
    void select(fcitx::InputContext *context) const override {
        // Updating the panel replaces the list that owns this candidate.
        auto select = select_;
        select(context);
    }
private:
    Select select_;
};

class Page final : public fcitx::CandidateList, public fcitx::PageableCandidateList {
public:
    using Turn = std::function<void(bool)>;
    Page(Input &input, std::function<void(fcitx::InputContext *, size_t)> select, Turn turn)
        : selected_(static_cast<int>(axrime_linux_selected(&input))),
          previous_(axrime_linux_has_previous(&input)), next_(axrime_linux_has_next(&input)),
          turn_(std::move(turn)) {
        setPageable(this);
        const bool numberKeys = axrime_linux_number_keys(&input);
        for (uint32_t index = 0; index < 9; ++index) {
            Text text = axrime_linux_candidate(&input, index);
            if (!text.len) break;
            labels_.emplace_back(numberKeys ? std::to_string(index + 1) + ". " : "");
            words_.push_back(std::make_unique<Candidate>(copy(text),
                [select, index](fcitx::InputContext *context) { select(context, index); }));
        }
    }
    const fcitx::Text &label(int index) const override { return labels_.at(index); }
    const fcitx::CandidateWord &candidate(int index) const override { return *words_.at(index); }
    int size() const override { return static_cast<int>(words_.size()); }
    int cursorIndex() const override { return selected_; }
    fcitx::CandidateLayoutHint layoutHint() const override { return fcitx::CandidateLayoutHint::Vertical; }
    bool hasPrev() const override { return previous_; }
    bool hasNext() const override { return next_; }
    bool usedNextBefore() const override { return previous_; }
    void prev() override { if (previous_) { auto turn = turn_; turn(false); } }
    void next() override { if (next_) { auto turn = turn_; turn(true); } }

private:
    int selected_;
    bool previous_, next_;
    Turn turn_;
    std::vector<fcitx::Text> labels_;
    std::vector<std::unique_ptr<Candidate>> words_;
};

class AxRime final : public fcitx::InputMethodEngine {
public:
    explicit AxRime(fcitx::Instance *instance) : instance_(instance) {
        instance_->inputContextManager().registerProperty("axrime", &factory_);
        cursorWatcher_ = instance_->watchEvent(fcitx::EventType::InputContextCursorRectChanged,
            fcitx::EventWatcherPhase::PostInputMethod, [this](fcitx::Event &event) {
                auto *context = static_cast<fcitx::InputContextEvent &>(event).inputContext();
                if (instance_->inputMethod(context) != "axrime") return;
                auto &state = *context->propertyFor(&factory_);
                if (state.panel && state.input)
                    state.panel->move(context->cursorRect());
            });
        focusWatcher_ = instance_->watchEvent(fcitx::EventType::InputContextFocusOut,
            fcitx::EventWatcherPhase::PostInputMethod, [this](fcitx::Event &event) {
                clear(static_cast<fcitx::InputContextEvent &>(event).inputContext());
            });
        capabilityWatcher_ = instance_->watchEvent(fcitx::EventType::InputContextCapabilityChanged,
            fcitx::EventWatcherPhase::PostInputMethod, [this](fcitx::Event &event) {
                auto *context = static_cast<fcitx::InputContextEvent &>(event).inputContext();
                if (disabled(context)) clear(context);
            });
    }

    void keyEvent(const fcitx::InputMethodEntry &, fcitx::KeyEvent &event) override {
        using fcitx::KeyState;
        const fcitx::KeyStates shortcut{KeyState::Ctrl, KeyState::Alt, KeyState::Super,
                                       KeyState::Meta};
        const auto &key = event.key();
        if (!event.isRelease() &&
            key.sym() == FcitxKey_Delete &&
            (key.states() & (shortcut | KeyState::Shift)) == KeyState::Ctrl) {
            auto *context = event.inputContext();
            auto &state = *context->propertyFor(&factory_);
            if (!disabled(context) && state.input &&
                axrime_linux_delete_candidate(state.input.get())) {
                update(context, state);
                event.filterAndAccept();
            }
            return;
        }
        if (!event.isRelease() && !key.states().testAny(shortcut) &&
            (!key.states().testAny(KeyState::Shift) || acceptsShiftedKey(key.sym())) &&
            apply(event.inputContext(), key.sym()))
            event.filterAndAccept();
    }

    void reset(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &event) override {
        clear(event.inputContext());
    }

    void deactivate(const fcitx::InputMethodEntry &, fcitx::InputContextEvent &event) override {
        clear(event.inputContext());
    }

    const fcitx::Configuration *getConfig() const override { return &config_; }

private:
    void clear(fcitx::InputContext *context) {
        auto &state = *context->propertyFor(&factory_);
        if (!state.input) return;
        state.input.reset();
        if (state.panel) state.panel->hide();
        context->inputPanel().reset();
        context->updatePreedit();
        context->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    }

    bool apply(fcitx::InputContext *context, uint32_t key) {
        if (disabled(context)) {
            clear(context);
            return false;
        }
        auto &state = *context->propertyFor(&factory_);
        if (!state.input) state.input.reset(axrime_linux_session_new(engine_.get()));
        if (!axrime_linux_key(state.input.get(), key)) return false;
        update(context, state);
        return true;
    }

    void update(fcitx::InputContext *context, State &state) {
        const auto commit = copy(axrime_linux_commit(state.input.get()));
        const auto preedit = copy(axrime_linux_preedit(state.input.get()));
        auto &panel = context->inputPanel();
        panel.reset();
        if (context->isPreeditEnabled() &&
            context->capabilityFlags().test(fcitx::CapabilityFlag::Preedit)) {
            using fcitx::TextFormatFlag;
            fcitx::Text client(preedit, fcitx::TextFormatFlags{
                TextFormatFlag::Underline, TextFormatFlag::DontCommit});
            client.setCursor(static_cast<int>(preedit.size()));
            panel.setClientPreedit(client);
        } else {
            panel.setPreedit(fcitx::Text(preedit));
        }
        if (!commit.empty()) {
            auto *input = state.input.get();
            context->commitString(commit);
            if (state.input.get() == input) axrime_linux_finish_selection(input);
        }
        context->updatePreedit();
        updateCandidates(context, state);
    }

    bool useX11Panel(fcitx::InputContext *context, const State &state) const {
        if (!state.input || !axrime_linux_candidate(state.input.get(), 0).len) return false;
        const auto flags = context->capabilityFlags();
        return (!axrime_linux_preedit(state.input.get()).len || context->isPreeditEnabled()) &&
            !flags.testAny(fcitx::CapabilityFlags{fcitx::CapabilityFlag::ClientSideInputPanel,
                                                  fcitx::CapabilityFlag::RelativeRect}) &&
            context->display().rfind("x11:", 0) == 0 && !std::getenv("WAYLAND_DISPLAY");
    }

    void scheduleX11Panel(fcitx::InputContext *context, State &state) {
        if (!state.openPanel) {
            state.openPanel = instance_->eventLoop().addDeferEvent(
                [this, context, &state](fcitx::EventSource *) {
                    if (!context->hasFocus() || disabled(context) ||
                        instance_->inputMethod(context) != "axrime" || !useX11Panel(context, state))
                        return true;
                    state.panel = std::make_unique<X11Panel>(instance_->eventLoop(),
                        context->display().substr(4), [this, context, &state](float x, float y) {
                            if (context->hasFocus() && !disabled(context) &&
                                instance_->inputMethod(context) == "axrime" &&
                                state.input && state.panel->click(*state.input, x, y))
                                update(context, state);
                        });
                    updateCandidates(context, state);
                    return true;
                });
        }
        state.openPanel->setOneShot();
    }

    void updateCandidates(fcitx::InputContext *context, State &state) {
        if (useX11Panel(context, state)) {
            if (!state.panel) {
                scheduleX11Panel(context, state);
                return;
            }
            if (state.panel->show(*state.input, context->cursorRect())) {
                context->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
                return;
            }
        }
        if (state.panel) state.panel->hide();
        if (state.input && axrime_linux_candidate(state.input.get(), 0).len) {
            context->inputPanel().setCandidateList(std::make_unique<Page>(*state.input,
                [this](fcitx::InputContext *ic, size_t index) {
                    auto &state = *ic->propertyFor(&factory_);
                    if (ic->hasFocus() && !disabled(ic) && state.input &&
                        axrime_linux_select(state.input.get(), index)) {
                        update(ic, state);
                    }
                },
                [this, context](bool next) { apply(context, next ? 0xff56 : 0xff55); }));
        }
        context->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    }

    fcitx::Instance *instance_;
    std::unique_ptr<InputEngine, decltype(&axrime_linux_engine_free)> engine_{
        axrime_linux_engine_new(AXRIME_DICTIONARY_DIRECTORY), axrime_linux_engine_free};
    AxRimeConfig config_;
    fcitx::FactoryFor<State> factory_{[](fcitx::InputContext &) { return new State; }};
    using Watcher = std::unique_ptr<fcitx::HandlerTableEntry<fcitx::EventHandler>>;
    Watcher cursorWatcher_;
    Watcher focusWatcher_;
    Watcher capabilityWatcher_;
};

class Factory final : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        return new AxRime(manager->instance());
    }
};
} // namespace

FCITX_ADDON_FACTORY(Factory)
