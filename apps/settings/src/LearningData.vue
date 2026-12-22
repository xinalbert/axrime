<script setup lang="ts">
import { computed, onMounted, ref, watch, watchEffect } from 'vue';
import { describeError, downloadFile, exportLearning, getLearning, readLearningBackup, readRimeLearningExport, saveLearning } from './api';
import type { LearnedEntry, LearnedFrequencies } from './api';
import { translate, type Locale } from './i18n';

const props = defineProps<{ locale: Locale }>();
const emit = defineEmits<{ pending: [value: boolean] }>();
const t = (id: string, args?: Record<string, number>) => translate(props.locale, id, args);
const saved = ref<LearnedFrequencies>();
const entries = ref<LearnedEntry[]>([]);
const fileInput = ref<HTMLInputElement>();
const rimeInput = ref<HTMLInputElement>();
const busy = ref(false);
const conflict = ref(false);
const feedback = ref<{
  message: string;
  detail?: string;
  skipped?: { count: number; first: number };
}>();
const pageSize = 50;
const page = ref(1);
const pageCount = computed(() => Math.max(1, Math.ceil(entries.value.length / pageSize)));
const pageStart = computed(() => (page.value - 1) * pageSize);
const visibleEntries = computed(() => entries.value.slice(pageStart.value, pageStart.value + pageSize));
watch(pageCount, count => { page.value = Math.min(page.value, count); });
const dirty = computed(() => !!saved.value && JSON.stringify(saved.value.entries) !== JSON.stringify(entries.value));
watchEffect(() => emit('pending', busy.value || dirty.value));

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
    <p v-if="feedback" role="status">
      {{ t(feedback.message) }}
      <span v-if="feedback.skipped">{{ t('personal-import-skipped', feedback.skipped) }}</span>
      <span v-if="feedback.detail">{{ feedback.detail }}</span>
    </p>
  </section>
</template>
