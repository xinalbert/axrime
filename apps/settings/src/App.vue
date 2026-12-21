<script setup lang="ts">
import { computed, onMounted, ref, watchEffect } from 'vue';
import { describeError, finishSettings, getCandidateField, getConfig, noteActivity, updateConfig } from './api';
import type { IntegerField, SettingsSnapshot } from './api';
import { preferredLocale, translate, type Locale } from './i18n';

const locale = ref<Locale>(preferredLocale());
const t = (id: string, args?: Record<string, number>) => translate(locale.value, id, args);
watchEffect(() => {
  document.documentElement.lang = locale.value;
  document.title = t('title');
});

const snapshot = ref<SettingsSnapshot>();
const field = ref<IntegerField>();
const draft = ref<number | string>('');
const action = ref<'load' | 'save' | 'finish'>();
const feedback = ref<{ message: string; detail?: string }>();
const conflict = ref(false);
const finished = ref(false);
let lastActivity = -Infinity;
const dirty = computed(() => !!snapshot.value && draft.value !== snapshot.value.config.input.candidate_count);
const valid = computed(() => {
  const value = draft.value;
  const limits = field.value;
  return !!limits && typeof value === 'number' && Number.isInteger(value) && value >= limits.min && value <= limits.max;
});

async function load(reload = false) {
  action.value = 'load';
  feedback.value = undefined;
  try {
    const [loaded, limits] = await Promise.all([getConfig(), getCandidateField()]);
    snapshot.value = loaded;
    field.value = limits;
    draft.value = loaded.config.input.candidate_count;
    conflict.value = false;
    if (reload) feedback.value = { message: 'reloaded' };
  } catch (error) {
    feedback.value = { message: 'load-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

async function save() {
  const loaded = snapshot.value;
  const count = draft.value;
  if (!loaded || !dirty.value || !valid.value || typeof count !== 'number' || action.value || conflict.value) return false;

  action.value = 'save';
  feedback.value = undefined;
  try {
    loaded.config = await updateConfig(count, loaded.config.input.candidate_count);
    draft.value = loaded.config.input.candidate_count;
    feedback.value = { message: 'saved' };
    return true;
  } catch (error) {
    const { kind, detail } = describeError(error);
    conflict.value = kind === 'conflict';
    feedback.value = { message: conflict.value ? 'conflict' : 'save-error', detail };
    return false;
  } finally {
    action.value = undefined;
  }
}

async function finish() {
  if (action.value || (dirty.value && !await save())) return;
  action.value = 'finish';
  try {
    await finishSettings();
    finished.value = true;
    feedback.value = undefined;
  } catch (error) {
    feedback.value = { message: 'finish-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

function activity(event: Event) {
  if (!event.isTrusted || finished.value || !snapshot.value) return;
  const now = performance.now();
  if (now - lastActivity < 10_000) return;
  lastActivity = now;
  void noteActivity().catch(() => {
    if (!action.value && !finished.value) feedback.value = { message: 'session-unavailable' };
  });
}

onMounted(() => load());
</script>

<template>
  <main @pointerdown="activity" @keydown="activity" @input="activity">
    <header>
      <h1>{{ t('title') }}</h1>
      <select v-model="locale" :aria-label="t('language')">
        <option value="zh-CN" lang="zh-CN">简体中文</option>
        <option value="en-US" lang="en-US">English</option>
      </select>
    </header>

    <p v-if="finished" role="status">{{ t('finished') }}</p>
    <form v-else-if="snapshot && field" @submit.prevent="save">
      <section aria-labelledby="input-heading">
        <h2 id="input-heading">{{ t('input-heading') }}</h2>
        <div class="setting">
          <div>
            <label for="candidate-count">{{ t('candidate-count') }}</label>
            <p id="candidate-range">{{ t('candidate-range', { min: field.min, max: field.max }) }}</p>
          </div>
          <input
            id="candidate-count"
            v-model.number="draft"
            type="number"
            step="1"
            :min="field.min"
            :max="field.max"
            required
            aria-describedby="candidate-range"
            :disabled="!!action"
          />
        </div>
      </section>

      <section aria-labelledby="file-heading">
        <div class="file">
          <div>
            <h2 id="file-heading">{{ t('file-heading') }}</h2>
            <code>{{ snapshot.path }}</code>
          </div>
          <button type="button" :disabled="!!action" @click="load(true)">{{ t('reload') }}</button>
        </div>
      </section>

      <div class="actions">
        <button type="button" :disabled="!!action || draft === field.defaultValue" @click="draft = field.defaultValue">
          {{ t('restore-default') }}
        </button>
        <button type="submit" :disabled="!!action || !dirty || !valid || conflict">
          {{ t(action === 'save' ? 'saving' : 'save') }}
        </button>
        <button class="primary" type="button" :disabled="!!action || (dirty && (!valid || conflict))" @click="finish">
          {{ t(dirty ? 'save-and-finish' : 'finish') }}
        </button>
      </div>
    </form>
    <p v-else-if="action === 'load'" role="status">{{ t('loading') }}</p>
    <button v-else type="button" @click="load(true)">{{ t('reload') }}</button>

    <p v-if="feedback" :role="feedback.detail ? 'alert' : 'status'" :class="{ error: feedback.detail }">
      {{ t(feedback.message) }}
      <small v-if="feedback.detail">{{ feedback.detail }}</small>
    </p>
  </main>
</template>
