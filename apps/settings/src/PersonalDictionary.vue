<script setup lang="ts">
import { computed, onMounted, ref, watch, watchEffect } from 'vue';
import {
  describeError, downloadFile, exportPersonalDictionary, getPersonalDictionary, readPersonalBackup, readRimePersonalExport,
  savePersonalDictionary, type PersonalDictionary, type PersonalEntry,
} from './api';
import { translate, type Locale } from './i18n';

const props = defineProps<{ locale: Locale }>();
const emit = defineEmits<{ pending: [value: boolean] }>();
const t = (id: string, args?: Record<string, number>) => translate(props.locale, id, args);
const saved = ref<PersonalDictionary>();
const entries = ref<PersonalEntry[]>([]);
const text = ref('');
const code = ref('');
const fileInput = ref<HTMLInputElement>();
const rimeInput = ref<HTMLInputElement>();
const busy = ref(false);
const conflict = ref(false);
const feedback = ref<{ message: string; detail?: string; skipped?: { count: number; first: number } }>();
const pageSize = 50;
const page = ref(1);
const pageCount = computed(() => Math.max(1, Math.ceil(entries.value.length / pageSize)));
const pageStart = computed(() => (page.value - 1) * pageSize);
const visibleEntries = computed(() => entries.value.slice(pageStart.value, pageStart.value + pageSize));
watch(pageCount, count => { page.value = Math.min(page.value, count); });
const key = (entry: PersonalEntry) => JSON.stringify([entry.text, entry.code]);
const dirty = computed(() => {
  const previous = new Set(saved.value?.entries.map(key));
  return previous.size !== entries.value.length || entries.value.some(entry => !previous.has(key(entry)));
});
const canAdd = computed(() => !!saved.value && !busy.value && !conflict.value
  && !!text.value.trim() && /^[a-z]+(?: [a-z]+)*$/.test(code.value.trim()));
watchEffect(() => emit('pending', busy.value || dirty.value));

async function run(operation: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  feedback.value = undefined;
  try {
    await operation();
  } catch (error) {
    const { kind, detail } = describeError(error);
    if (kind === 'conflict') conflict.value = true;
    feedback.value = { message: kind === 'conflict' ? 'personal-conflict' : 'personal-error', detail };
  } finally {
    busy.value = false;
  }
}

function load() {
  return run(async () => {
    saved.value = await getPersonalDictionary();
    entries.value = saved.value.entries.slice();
    page.value = 1;
    conflict.value = false;
  });
}

function add() {
  if (!canAdd.value) return;
  const previousCount = entries.value.length;
  merge([{ text: text.value.trim(), code: code.value.trim() }]);
  if (entries.value.length > previousCount) page.value = pageCount.value;
  text.value = '';
  code.value = '';
}

function merge(words: PersonalEntry[]) {
  entries.value = [...new Map([...entries.value, ...words].map(entry => [key(entry), entry])).values()];
}

function save() {
  const expected = saved.value;
  if (!expected || !dirty.value || conflict.value) return;
  return run(async () => {
    saved.value = await savePersonalDictionary({
      dictionary: { version: expected.version, entries: entries.value },
      expected,
    });
    entries.value = saved.value.entries.slice();
    feedback.value = { message: 'personal-saved' };
  });
}

function chooseBackup(event: Event, format: 'axrime' | 'rime') {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  return run(async () => {
    const previous = entries.value.length;
    const preview = format === 'rime'
      ? await readRimePersonalExport(file)
      : { dictionary: await readPersonalBackup(file), skipped_lines: [] };
    merge(preview.dictionary.entries);
    const [first] = preview.skipped_lines;
    feedback.value = {
      message: preview.dictionary.entries.length === 0
        ? 'personal-import-empty'
        : entries.value.length > previous ? 'personal-imported' : 'personal-matches',
      skipped: first === undefined ? undefined : { first, count: preview.skipped_lines.length },
    };
  });
}

function download() {
  return run(async () => downloadFile(await exportPersonalDictionary(), 'AxRime-personal.yaml'));
}

function discard() {
  entries.value = saved.value?.entries.slice() ?? [];
  feedback.value = undefined;
}

onMounted(load);
</script>

<template>
  <section aria-labelledby="personal-heading">
    <h2 id="personal-heading">{{ t('personal-heading') }}</h2>
    <p>{{ t('personal-description') }}</p>
    <div class="personal-fields" @keydown.enter.prevent="add">
      <label>{{ t('personal-text') }}<input v-model="text" type="text" :disabled="busy || !saved || conflict" /></label>
      <label>{{ t('personal-pinyin') }}<input v-model="code" type="text" :disabled="busy || !saved || conflict" /></label>
      <button type="button" :disabled="!canAdd" @click="add">{{ t('personal-add') }}</button>
    </div>
    <ul v-if="entries.length" class="personal-entries">
      <li v-for="(entry, index) in visibleEntries" :key="key(entry)">
        <span>{{ entry.text }} <code>{{ entry.code }}</code></span>
        <button type="button" :disabled="busy || conflict" @click="entries.splice(pageStart + index, 1)">{{ t('personal-remove') }}</button>
      </li>
    </ul>
    <div v-if="pageCount > 1" class="backup-actions">
      <button type="button" :disabled="busy || page === 1" @click="page--">{{ t('personal-previous-page') }}</button>
      <button type="button" :disabled="busy || page === pageCount" @click="page++">{{ t('personal-next-page') }}</button>
      <span role="status">{{ t('personal-page', { page, pages: pageCount, entries: entries.length }) }}</span>
    </div>
    <div class="backup-actions">
      <input ref="fileInput" type="file" accept=".yaml,.yml,application/yaml" hidden @change="chooseBackup($event, 'axrime')" />
      <input ref="rimeInput" type="file" accept=".txt,.tsv,text/plain,text/tab-separated-values" hidden @change="chooseBackup($event, 'rime')" />
      <button type="button" :disabled="busy || !saved || conflict" @click="fileInput?.click()">{{ t('personal-import') }}</button>
      <button type="button" :disabled="busy || !saved || conflict" @click="rimeInput?.click()">{{ t('personal-import-rime') }}</button>
      <button type="button" :disabled="busy || !saved" @click="download">{{ t('personal-export') }}</button>
      <button v-if="conflict || !dirty" type="button" :disabled="busy" @click="load">{{ t('personal-reload') }}</button>
      <button v-else-if="dirty" type="button" :disabled="busy" @click="discard">{{ t('personal-discard') }}</button>
      <button type="button" :disabled="busy || !dirty || conflict" @click="save">{{ t('personal-save') }}</button>
    </div>
    <p v-if="feedback" role="status">
      {{ t(feedback.message) }}
      <span v-if="feedback.skipped">{{ t('personal-import-skipped', feedback.skipped) }}</span>
      <span v-if="feedback.detail">{{ feedback.detail }}</span>
    </p>
  </section>
</template>
