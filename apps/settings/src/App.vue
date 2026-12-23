<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watchEffect } from 'vue';
import {
  describeError, downloadFile, exportConfig, exportDictionary, finishSettings, getConfig,
  getInputSchema, hasCustomDictionary, importDictionary, noteActivity, previewConfigMerge, readConfigBackup,
  resetDictionary, updateConfig,
} from './api';
import { pinyinLayouts } from './api';
import type { Appearance, InputSchema, PinyinLayout, SettingsField, SettingsMergePreview, SettingsSnapshot } from './api';
import AppearancePreview from './AppearancePreview.vue';
import LearningData from './LearningData.vue';
import PersonalDictionary from './PersonalDictionary.vue';
import SettingsMerge from './SettingsMerge.vue';
import { preferredLocale, translate, type Locale } from './i18n';

const locale = ref<Locale>(preferredLocale());
const t = (id: string, args?: Record<string, number>) => translate(locale.value, id, args);
watchEffect(() => {
  document.documentElement.lang = locale.value;
  document.title = t('title');
});

const snapshot = ref<SettingsSnapshot>();
const inputSchema = ref<InputSchema>();
const field = computed(() => inputSchema.value?.candidateCount);
const draft = ref<number | string>('');
const learning = ref(false);
const pinyinLayout = ref<PinyinLayout>('full');
const defaultAppearance: Appearance = {
  theme: 'system', layout: 'vertical', number_alignment: 'center',
  font_family: null, background: null, highlight: null,
};
const appearance = ref<Appearance>({ ...defaultAppearance });
const colorFields = ['background', 'highlight'] as const;
const colorScheme = window.matchMedia('(prefers-color-scheme: dark)');
const systemDark = ref(colorScheme.matches);
const dark = computed(() => appearance.value.theme === 'dark' || (appearance.value.theme === 'system' && systemDark.value));
const themeColors = computed(() => dark.value
  ? { background: '#1c1e23', highlight: '#27354e' }
  : { background: '#fcfcfe', highlight: '#e6efff' });
const action = ref<'load' | 'save' | 'finish' | 'import' | 'export' | 'dictionary'>();
const backupInput = ref<HTMLInputElement>();
const mergeInput = ref<HTMLInputElement>();
const merge = ref<SettingsMergePreview>();
const configBusy = computed(() => !!action.value || !!merge.value);
const mergeChanges = computed(() => {
  if (!merge.value) return [];
  const current = {
    ...appearance.value,
    candidate_count: draft.value,
    learn_from_selection: learning.value,
    pinyin_layout: pinyinLayout.value,
  };
  const incoming = { ...merge.value.incoming.input, ...merge.value.incoming.appearance };
  return merge.value.fields
    .filter((key) => key !== 'learn_from_selection' || snapshot.value?.can_manage_user_dictionaries)
    .filter((key) => current[key] !== incoming[key])
    .map((key) => ({ field: key, current: current[key], incoming: incoming[key] }));
});
const dictionaryInput = ref<HTMLInputElement>();
const customDictionary = ref<boolean>();
const dictionaryFiles = ref<File[]>([]);
const dictionaryImportReport = ref<Awaited<ReturnType<typeof importDictionary>>>();
const personalPending = ref(false);
const learningPending = ref(false);
const feedback = ref<{ message: string; detail?: string }>();
const conflict = ref(false);
const finished = ref(false);
let lastActivity = -Infinity;
function sameAppearance(left: Appearance, right: Appearance) {
  return left.theme === right.theme && left.layout === right.layout
    && left.number_alignment === right.number_alignment
    && (left.font_family?.trim() || null) === (right.font_family?.trim() || null)
    && left.background === right.background && left.highlight === right.highlight;
}
const dirty = computed(() => {
  const saved = snapshot.value?.config;
  return !!saved && (
    draft.value !== saved.input.candidate_count || !sameAppearance(appearance.value, saved.appearance)
    || learning.value !== saved.input.learn_from_selection
    || pinyinLayout.value !== saved.input.pinyin_layout
  );
});
const isDefault = computed(() => draft.value === field.value?.defaultValue
  && (!snapshot.value?.can_manage_user_dictionaries || learning.value === inputSchema.value?.defaultLearning)
  && pinyinLayout.value === inputSchema.value?.defaultPinyinLayout
  && sameAppearance(appearance.value, defaultAppearance));
const valid = computed(() => {
  const value = draft.value;
  const limits = field.value;
  return !!limits && typeof value === 'number' && Number.isInteger(value) && value >= limits.min && value <= limits.max;
});

async function load(reload = false) {
  action.value = 'load';
  feedback.value = undefined;
  try {
    const [loaded, schema] = await Promise.all([getConfig(), getInputSchema()]);
    snapshot.value = loaded;
    inputSchema.value = schema;
    draft.value = loaded.config.input.candidate_count;
    learning.value = loaded.config.input.learn_from_selection;
    pinyinLayout.value = loaded.config.input.pinyin_layout;
    appearance.value = { ...loaded.config.appearance };
    conflict.value = false;
    if (reload) feedback.value = { message: 'reloaded' };
    if (loaded.can_manage_pinyin_dictionary) {
      try {
        customDictionary.value = await hasCustomDictionary();
      } catch (error) {
        customDictionary.value = undefined;
        feedback.value = { message: 'dictionary-error', detail: describeError(error).detail };
      }
    }
  } catch (error) {
    feedback.value = { message: 'load-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

async function save() {
  const loaded = snapshot.value;
  const count = draft.value;
  if (!loaded || !dirty.value || !valid.value || typeof count !== 'number' || configBusy.value || conflict.value) return false;

  action.value = 'save';
  feedback.value = undefined;
  try {
    loaded.config = await updateConfig({
      candidateCount: count,
      expectedCount: loaded.config.input.candidate_count,
      appearance: {
        value: { ...appearance.value, font_family: appearance.value.font_family?.trim() || null },
        expected: loaded.config.appearance,
      },
      learning: loaded.can_manage_user_dictionaries
        ? { value: learning.value, expected: loaded.config.input.learn_from_selection }
        : undefined,
      pinyinLayout: { value: pinyinLayout.value, expected: loaded.config.input.pinyin_layout },
    });
    draft.value = loaded.config.input.candidate_count;
    learning.value = loaded.config.input.learn_from_selection;
    pinyinLayout.value = loaded.config.input.pinyin_layout;
    appearance.value = { ...loaded.config.appearance };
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

function restoreDefaults() {
  const schema = inputSchema.value;
  if (!schema) return;
  draft.value = schema.candidateCount.defaultValue;
  if (snapshot.value?.can_manage_user_dictionaries) learning.value = schema.defaultLearning;
  pinyinLayout.value = schema.defaultPinyinLayout;
  appearance.value = { ...defaultAppearance };
}

async function importBackup(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const backup = input.files?.[0];
  input.value = '';
  if (!backup || configBusy.value || conflict.value) return;

  action.value = 'import';
  feedback.value = undefined;
  try {
    const settings = await readConfigBackup(backup);
    draft.value = settings.input.candidate_count;
    if (snapshot.value?.can_manage_user_dictionaries) learning.value = settings.input.learn_from_selection;
    pinyinLayout.value = settings.input.pinyin_layout;
    appearance.value = { ...settings.appearance };
    feedback.value = { message: dirty.value ? 'backup-loaded' : 'backup-matches' };
  } catch (error) {
    feedback.value = { message: 'backup-import-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

async function previewMerge(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const backup = input.files?.[0];
  input.value = '';
  if (!backup || configBusy.value || conflict.value) return;

  action.value = 'import';
  feedback.value = undefined;
  try {
    merge.value = await previewConfigMerge(backup);
    if (mergeChanges.value.length === 0) {
      merge.value = undefined;
      feedback.value = { message: 'config-merge-matches' };
    }
  } catch (error) {
    feedback.value = { message: 'backup-import-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

function applyMerge(fields: SettingsField[]) {
  const incoming = merge.value?.incoming;
  if (!incoming) return;
  for (const field of fields) {
    if (field === 'candidate_count') {
      draft.value = incoming.input.candidate_count;
    } else if (field === 'learn_from_selection') {
      learning.value = incoming.input.learn_from_selection;
    } else if (field === 'pinyin_layout') {
      pinyinLayout.value = incoming.input.pinyin_layout;
    } else {
      Object.assign(appearance.value, { [field]: incoming.appearance[field] });
    }
  }
  merge.value = undefined;
  feedback.value = { message: dirty.value ? 'backup-loaded' : 'config-merge-matches' };
}

async function downloadBackup() {
  if (action.value) return;
  action.value = 'export';
  feedback.value = undefined;
  try {
    downloadFile(await exportConfig(), 'AxRime-settings.yaml');
  } catch (error) {
    feedback.value = { message: 'backup-export-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

async function manageDictionary(operation: () => Promise<void>) {
  if (action.value) return;
  action.value = 'dictionary';
  feedback.value = undefined;
  dictionaryImportReport.value = undefined;
  try {
    await operation();
  } catch (error) {
    feedback.value = { message: 'dictionary-error', detail: describeError(error).detail };
  } finally {
    action.value = undefined;
  }
}

function chooseDictionary(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = '';
  const selected = new Map(dictionaryFiles.value.map((file) => [file.name, file]));
  for (const file of files) selected.set(file.name, file);
  dictionaryFiles.value = Array.from(selected.values());
}

function applyDictionary() {
  if (!dictionaryFiles.value.length) return;
  void manageDictionary(async () => {
    dictionaryImportReport.value = await importDictionary(dictionaryFiles.value);
    dictionaryFiles.value = [];
    customDictionary.value = true;
    feedback.value = { message: 'dictionary-changed' };
  });
}

function downloadDictionary() {
  return manageDictionary(async () => downloadFile(await exportDictionary(), 'AxRime-pinyin.dict.yaml'));
}

function restoreDictionary() {
  return manageDictionary(async () => {
    await resetDictionary();
    customDictionary.value = false;
    feedback.value = { message: 'dictionary-changed' };
  });
}

function setColor(color: typeof colorFields[number], event: Event) {
  appearance.value[color] = (event.target as HTMLInputElement).value;
}

async function finish() {
  if (configBusy.value || personalPending.value || learningPending.value || (dirty.value && !await save())) return;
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

function updateSystemTheme(event: MediaQueryListEvent) {
  systemDark.value = event.matches;
}

onMounted(() => {
  colorScheme.addEventListener('change', updateSystemTheme);
  void load();
});
onUnmounted(() => colorScheme.removeEventListener('change', updateSystemTheme));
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
            <label for="pinyin-layout">{{ t('pinyin-layout') }}</label>
            <p id="pinyin-layout-description">{{ t('pinyin-layout-description') }}</p>
          </div>
          <select id="pinyin-layout" v-model="pinyinLayout" aria-describedby="pinyin-layout-description" :disabled="configBusy">
            <option v-for="layout in pinyinLayouts" :key="layout" :value="layout">
              {{ t(`pinyin-layout-${layout}`) }}
            </option>
          </select>
        </div>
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
            :disabled="configBusy"
          />
        </div>
        <div v-if="snapshot.can_manage_user_dictionaries" class="setting">
          <div>
            <label for="learn-from-selection">{{ t('learning-enabled') }}</label>
            <p id="learning-description">{{ t('learning-description') }}</p>
          </div>
          <input id="learn-from-selection" v-model="learning" type="checkbox"
            aria-describedby="learning-description" :disabled="configBusy" />
        </div>
      </section>

      <section class="appearance" aria-labelledby="appearance-heading">
        <h2 id="appearance-heading">{{ t('appearance-heading') }}</h2>
        <div class="setting">
          <label for="candidate-font">{{ t('candidate-font') }}</label>
          <input
            id="candidate-font"
            v-model="appearance.font_family"
            type="text"
            :placeholder="t('candidate-font-system')"
            :title="t('candidate-font-help')"
            :disabled="configBusy"
          >
        </div>
        <div class="setting">
          <label for="candidate-theme">{{ t('candidate-theme') }}</label>
          <select id="candidate-theme" v-model="appearance.theme" :disabled="configBusy">
            <option value="system">{{ t('theme-system') }}</option>
            <option value="light">{{ t('theme-light') }}</option>
            <option value="dark">{{ t('theme-dark') }}</option>
          </select>
        </div>
        <div class="setting">
          <label for="candidate-layout">{{ t('candidate-layout') }}</label>
          <select id="candidate-layout" v-model="appearance.layout" :disabled="configBusy">
            <option value="vertical">{{ t('layout-vertical') }}</option>
            <option value="horizontal">{{ t('layout-horizontal') }}</option>
          </select>
        </div>
        <div class="setting">
          <label for="number-alignment">{{ t('number-alignment') }}</label>
          <select id="number-alignment" v-model="appearance.number_alignment" :disabled="configBusy">
            <option value="top">{{ t('number-alignment-top') }}</option>
            <option value="center">{{ t('number-alignment-center') }}</option>
            <option value="bottom">{{ t('number-alignment-bottom') }}</option>
          </select>
        </div>
        <div v-for="color in colorFields" :key="color" class="setting">
          <label :for="`candidate-${color}`">{{ t(`candidate-${color}`) }}</label>
          <div class="color-controls">
            <input
              :id="`candidate-${color}`"
              type="color"
              :value="appearance[color] ?? themeColors[color]"
              :disabled="configBusy"
              @input="setColor(color, $event)"
            />
            <button type="button" :disabled="configBusy || appearance[color] === null" @click="appearance[color] = null">
              {{ t('theme-default') }}
            </button>
          </div>
        </div>
        <div class="preview">
          <h3>{{ t('appearance-preview') }}</h3>
          <AppearancePreview
            :appearance="appearance"
            :dark="dark"
            :count="typeof draft === 'number' && valid ? draft : snapshot.config.input.candidate_count"
            :background="appearance.background ?? themeColors.background"
            :highlight="appearance.highlight ?? themeColors.highlight"
            :show-pager="snapshot.show_candidate_pager"
            :page-label="t('preview-page', { number: 1 })"
          />
        </div>
      </section>

      <section aria-labelledby="file-heading">
        <div class="file">
          <div>
            <h2 id="file-heading">{{ t('file-heading') }}</h2>
            <code>{{ snapshot.path }}</code>
          </div>
          <button type="button" :disabled="configBusy" @click="load(true)">{{ t('reload') }}</button>
        </div>
        <div class="backup">
          <p id="backup-description">{{ t('backup-description') }}</p>
          <div class="backup-actions">
            <input ref="backupInput" type="file" accept=".yaml,.yml,application/yaml" hidden @change="importBackup" />
            <button type="button" aria-describedby="backup-description" :disabled="configBusy || conflict" @click="backupInput?.click()">
              {{ t('backup-import') }}
            </button>
            <button type="button" :disabled="configBusy" @click="downloadBackup">{{ t('backup-export') }}</button>
            <input id="config-merge-file" ref="mergeInput" type="file" accept=".yaml,.yml,application/yaml" hidden @change="previewMerge" />
            <button type="button" :disabled="configBusy || conflict" @click="mergeInput?.click()">{{ t('config-merge-import') }}</button>
          </div>
          <SettingsMerge v-if="merge" :locale="locale" :changes="mergeChanges" @apply="applyMerge" @cancel="merge = undefined" />
        </div>
      </section>

      <section v-if="snapshot.can_manage_pinyin_dictionary" aria-labelledby="dictionary-heading">
        <h2 id="dictionary-heading">{{ t('dictionary-heading') }}</h2>
        <p v-if="customDictionary !== undefined">{{ t(customDictionary ? 'dictionary-custom' : 'dictionary-default') }}</p>
        <p id="dictionary-description">{{ t('dictionary-description') }}</p>
        <div class="backup-actions">
          <input ref="dictionaryInput" type="file" accept=".yaml,.yml,application/yaml" multiple hidden @change="chooseDictionary" />
          <button type="button" aria-describedby="dictionary-description" :disabled="!!action" @click="dictionaryInput?.click()">
            {{ t('dictionary-add-files') }}
          </button>
          <button type="button" :disabled="!!action || !customDictionary" @click="downloadDictionary">{{ t('dictionary-export') }}</button>
          <button type="button" :disabled="!!action || !customDictionary" @click="restoreDictionary">{{ t('dictionary-reset') }}</button>
        </div>
        <ul v-if="dictionaryFiles.length">
          <li v-for="(file, index) in dictionaryFiles" :key="file.name">
            {{ file.name }}
            <button type="button" :disabled="!!action" @click="dictionaryFiles.splice(index, 1)">{{ t('dictionary-remove-file') }}</button>
          </li>
        </ul>
        <button v-if="dictionaryFiles.length" type="button" :disabled="!!action" @click="applyDictionary">
          {{ t('dictionary-import', { count: dictionaryFiles.length }) }}
        </button>
        <p v-if="dictionaryImportReport?.skipped_rows" role="status">
          {{ t('dictionary-skipped', { count: dictionaryImportReport.skipped_rows }) }}
        </p>
        <p v-if="dictionaryImportReport?.generation_tables" role="status">
          {{ t('dictionary-generation', { count: dictionaryImportReport.generation_tables }) }}
        </p>
      </section>

      <PersonalDictionary v-if="snapshot.can_manage_user_dictionaries" :locale="locale" @pending="personalPending = $event" />
      <LearningData v-if="snapshot.can_manage_user_dictionaries" :locale="locale" @pending="learningPending = $event" />

      <div class="actions">
        <button type="button" :disabled="configBusy || isDefault" @click="restoreDefaults">
          {{ t('restore-default') }}
        </button>
        <button type="submit" :disabled="configBusy || !dirty || !valid || conflict">
          {{ t(action === 'save' ? 'saving' : 'save') }}
        </button>
        <button class="primary" type="button" :disabled="configBusy || personalPending || learningPending || (dirty && (!valid || conflict))" @click="finish">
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
