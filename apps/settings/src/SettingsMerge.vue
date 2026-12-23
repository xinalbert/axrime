<script setup lang="ts">
import { onMounted, ref } from 'vue';
import type { SettingsField } from './api';
import { translate, type Locale } from './i18n';

type Value = string | number | boolean | null;
const props = defineProps<{
  locale: Locale;
  changes: Array<{ field: SettingsField; current: Value; incoming: Value }>;
}>();
const emit = defineEmits<{ apply: [fields: SettingsField[]]; cancel: [] }>();
const selected = ref<SettingsField[]>([]);
const heading = ref<HTMLHeadingElement>();
const t = (id: string) => translate(props.locale, id);
const labels: Record<SettingsField, string> = {
  candidate_count: 'candidate-count',
  learn_from_selection: 'learning-enabled',
  pinyin_layout: 'pinyin-layout',
  theme: 'candidate-theme',
  layout: 'candidate-layout',
  number_alignment: 'number-alignment',
  font_family: 'candidate-font',
  background: 'candidate-background',
  highlight: 'candidate-highlight',
};

function display(field: SettingsField, value: Value) {
  if (value === null) return t(field === 'font_family' ? 'candidate-font-system' : 'theme-default');
  if (value === '') return t('config-merge-empty');
  if (typeof value === 'boolean') return t(value ? 'config-merge-on' : 'config-merge-off');
  if (field === 'theme' || field === 'layout') return t(`${field}-${value}`);
  if (field === 'number_alignment') return t(`number-alignment-${value}`);
  if (field === 'pinyin_layout') return t(`pinyin-layout-${value}`);
  return value;
}

onMounted(() => heading.value?.focus());
</script>

<template>
  <div class="preview" aria-labelledby="config-merge-heading">
    <h3 id="config-merge-heading" ref="heading" tabindex="-1">{{ t('config-merge-heading') }}</h3>
    <p id="config-merge-description">{{ t('config-merge-description') }}</p>
    <div class="merge-table">
      <table aria-labelledby="config-merge-heading" aria-describedby="config-merge-description">
        <thead>
          <tr>
            <th scope="col">{{ t('config-merge-setting') }}</th>
            <th scope="col">{{ t('config-merge-local') }}</th>
            <th scope="col">{{ t('config-merge-incoming') }}</th>
            <th id="config-merge-use" scope="col">{{ t('config-merge-use') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="change in changes" :key="change.field">
            <th :id="`config-merge-${change.field}`" scope="row">{{ t(labels[change.field]) }}</th>
            <td>{{ display(change.field, change.current) }}</td>
            <td>{{ display(change.field, change.incoming) }}</td>
            <td><input
              v-model="selected"
              type="checkbox"
              :value="change.field"
              :aria-labelledby="`config-merge-use config-merge-${change.field}`"
            /></td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="backup-actions">
      <button type="button" class="primary" :disabled="selected.length === 0" @click="emit('apply', selected)">{{ t('config-merge-apply') }}</button>
      <button type="button" @click="emit('cancel')">{{ t('personal-sync-cancel') }}</button>
    </div>
  </div>
</template>

<style scoped>
.merge-table { margin-top: 0.75rem; overflow-x: auto; }
table { width: 100%; border-collapse: collapse; text-align: left; }
th, td { border-bottom: 1px solid var(--border); padding: 0.45rem 0.5rem; }
td:last-child, thead th:last-child { text-align: center; width: 1%; }
input[type="checkbox"] { width: 1.15rem; min-height: 1.15rem; accent-color: var(--accent); }
</style>
