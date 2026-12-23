<script setup lang="ts">
import { computed, onMounted, ref, watch, watchEffect } from 'vue';
import {
  applyLearningSync, describeError, downloadFile, exportLearning, exportLearningSync, getLearning,
  previewLearningSync, readLearningBackup, readRimeLearningExport, saveLearning,
  type LearnedEntry, type LearnedFrequencies, type LearningSyncPreview,
} from './api';
import { translate, type Locale } from './i18n';

const props = defineProps<{ locale: Locale }>();
const emit = defineEmits<{ pending: [value: boolean] }>();
const t = (id: string, args?: Record<string, number>) => translate(props.locale, id, args);
const saved = ref<LearnedFrequencies>();
const entries = ref<LearnedEntry[]>([]);
const fileInput = ref<HTMLInputElement>();
const rimeInput = ref<HTMLInputElement>();
const syncInput = ref<HTMLInputElement>();
const busy = ref(false);
const conflict = ref(false);
const sync = ref<{ file: File; preview: LearningSyncPreview }>();
const feedback = ref<{
  message: string;
  detail?: string;
  skipped?: { count: number; first: number };
}>();
const pageSize = 50;
const page = ref(1);
const syncPage = ref(1);
const pageCount = computed(() => Math.max(1, Math.ceil(entries.value.length / pageSize)));
const pageStart = computed(() => (page.value - 1) * pageSize);
const visibleEntries = computed(() => entries.value.slice(pageStart.value, pageStart.value + pageSize));
const syncPageCount = computed(() => Math.ceil((sync.value?.preview.changes.length ?? 0) / pageSize));
const syncStart = computed(() => (syncPage.value - 1) * pageSize);
const visibleSyncChanges = computed(() => sync.value?.preview.changes.slice(syncStart.value, syncStart.value + pageSize));
watch(pageCount, count => { page.value = Math.min(page.value, count); });
const dirty = computed(() => !!saved.value && JSON.stringify(saved.value.entries) !== JSON.stringify(entries.value));
const canSync = computed(() => !!saved.value && !busy.value && !dirty.value && !conflict.value);
watchEffect(() => emit('pending', busy.value || dirty.value || !!sync.value));

async function run(task: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  feedback.value = undefined;
  try {
    await task();
  } catch (error) {
    const { kind, detail } = describeError(error);
    conflict.value = kind === 'conflict';
    feedback.value = { message: conflict.value ? 'learning-conflict' : 'learning-error', detail };
  } finally {
    busy.value = false;
  }
}

function show(data: LearnedFrequencies) {
  sync.value = undefined;
  saved.value = data;
  entries.value = [...data.entries];
  page.value = 1;
  conflict.value = false;
}

function load() {
  return run(async () => show(await getLearning()));
}

function save() {
  const expected = saved.value;
  if (!expected || conflict.value || !dirty.value) return;
  return run(async () => {
    show(await saveLearning({ frequencies: { version: expected.version, entries: entries.value }, expected }));
    feedback.value = { message: 'learning-saved' };
  });
}

function chooseImport(event: Event, format: 'axrime' | 'rime') {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  const expected = saved.value;
  if (!file || !expected || conflict.value) return;
  return run(async () => {
    if (format === 'axrime') {
      entries.value = (await readLearningBackup(file)).entries;
      feedback.value = { message: dirty.value ? 'learning-imported' : 'backup-matches' };
      return;
    }
    const preview = await readRimeLearningExport(file, { version: expected.version, entries: entries.value });
    const same = JSON.stringify(entries.value) === JSON.stringify(preview.frequencies.entries);
    const [first] = preview.skipped_lines;
    entries.value = preview.frequencies.entries;
    feedback.value = {
      message: same ? 'learning-rime-matches' : 'learning-rime-imported',
      skipped: first === undefined ? undefined : { first, count: preview.skipped_lines.length },
    };
  });
}

function download() {
  return run(async () => downloadFile(await exportLearning(), 'AxRime-learning.yaml'));
}

function downloadSync() {
  return run(async () => downloadFile(await exportLearningSync(), 'AxRime-learning-sync.yaml'));
}

function chooseSync(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file || !canSync.value) return;
  return run(async () => {
    sync.value = undefined;
    syncPage.value = 1;
    sync.value = { file, preview: await previewLearningSync(file) };
  });
}

function confirmSync() {
  const selected = sync.value;
  if (!selected || !canSync.value) return;
  return run(async () => {
    sync.value = undefined;
    show(await applyLearningSync(selected.file, selected.preview.revision));
    feedback.value = { message: 'learning-sync-applied' };
  });
}

function discard() {
  if (saved.value) show(saved.value);
  feedback.value = undefined;
}

onMounted(load);
</script>

<template>
  <section aria-labelledby="learned-heading">
    <h2 id="learned-heading">{{ t('learning-heading') }}</h2>
    <ul v-if="entries.length" class="personal-entries">
      <li v-for="(entry, index) in visibleEntries" :key="entry.text + '\u0000' + entry.code">
        <span>{{ entry.text }} <code>{{ entry.code }}</code></span>
        <span>{{ entry.count }}</span>
        <button type="button" :disabled="busy || conflict" @click="entries.splice(pageStart + index, 1)">{{ t('personal-remove') }}</button>
      </li>
    </ul>
    <p v-else-if="saved">{{ t('learning-empty') }}</p>
    <div v-if="pageCount > 1" class="backup-actions">
      <button type="button" :disabled="busy || page === 1" @click="page--">{{ t('personal-previous-page') }}</button>
      <button type="button" :disabled="busy || page === pageCount" @click="page++">{{ t('personal-next-page') }}</button>
      <span role="status">{{ t('personal-page', { page, pages: pageCount, entries: entries.length }) }}</span>
    </div>
    <div class="backup-actions">
      <input ref="fileInput" type="file" accept=".yaml,.yml,application/yaml" hidden @change="chooseImport($event, 'axrime')" />
      <input ref="rimeInput" type="file" accept=".txt,.tsv,text/plain,text/tab-separated-values" hidden @change="chooseImport($event, 'rime')" />
      <button type="button" :disabled="busy || !saved || conflict" @click="fileInput?.click()">{{ t('learning-import') }}</button>
      <button type="button" :disabled="busy || !saved || conflict" @click="rimeInput?.click()">{{ t('learning-import-rime') }}</button>
      <button type="button" :disabled="busy || !saved" @click="download">{{ t('learning-export') }}</button>
      <button type="button" :disabled="busy || !entries.length || conflict" @click="entries = []">{{ t('learning-clear') }}</button>
      <button v-if="conflict || !dirty" type="button" :disabled="busy" @click="load">{{ t('learning-reload') }}</button>
      <button v-else type="button" :disabled="busy" @click="discard">{{ t('personal-discard') }}</button>
      <button type="button" :disabled="busy || !dirty || conflict" @click="save">{{ t('learning-save') }}</button>
    </div>
    <h3>{{ t('personal-sync-heading') }}</h3>
    <p>{{ t('learning-sync-description') }}</p>
    <div class="backup-actions">
      <input ref="syncInput" type="file" accept=".yaml,.yml,application/yaml" hidden @change="chooseSync" />
      <button type="button" :disabled="!canSync || !!sync" @click="downloadSync">{{ t('personal-sync-export') }}</button>
      <button type="button" :disabled="!canSync" @click="syncInput?.click()">{{ t('personal-sync-import') }}</button>
    </div>
    <div v-if="sync">
      <p role="status">{{ t('learning-sync-preview', { count: sync.preview.changes.length }) }}</p>
      <ul v-if="visibleSyncChanges?.length" class="personal-entries">
        <li v-for="change in visibleSyncChanges" :key="change.text + '\u0000' + change.code">
          <span>{{ change.text }} <code>{{ change.code }}</code></span>
          <span>{{ t('learning-sync-counts', { before: change.before, after: change.after }) }}</span>
        </li>
      </ul>
      <div v-if="syncPageCount > 1" class="backup-actions">
        <button type="button" :disabled="busy || syncPage === 1" @click="syncPage--">{{ t('personal-previous-page') }}</button>
        <button type="button" :disabled="busy || syncPage === syncPageCount" @click="syncPage++">{{ t('personal-next-page') }}</button>
        <span role="status">{{ t('personal-page', { page: syncPage, pages: syncPageCount, entries: sync.preview.changes.length }) }}</span>
      </div>
      <div class="backup-actions">
        <button type="button" :disabled="!canSync" @click="confirmSync">{{ t('personal-sync-apply') }}</button>
        <button type="button" :disabled="busy" @click="sync = undefined">{{ t('personal-sync-cancel') }}</button>
      </div>
    </div>
    <p v-if="feedback" role="status">
      {{ t(feedback.message) }}
      <span v-if="feedback.skipped">{{ t('personal-import-skipped', feedback.skipped) }}</span>
      <span v-if="feedback.detail">{{ feedback.detail }}</span>
    </p>
  </section>
</template>
