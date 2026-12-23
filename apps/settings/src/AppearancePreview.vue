<script setup lang="ts">
import { computed } from 'vue';
import type { Appearance } from './api';

const props = defineProps<{
  appearance: Appearance;
  dark: boolean;
  count: number;
  background: string;
  highlight: string;
  showPager: boolean;
  pageLabel: string;
}>();

const samples = ['我用 Python 分析数据', '我用', '我哟', '喔哟', '我', '握', '窝', '涡', '沃'];
const candidates = computed(() => samples.slice(0, props.count));
const paginated = computed(() => props.showPager && props.count < samples.length);
const candidateFont = computed(() => {
  const name = props.appearance.font_family?.trim();
  return name ? `${JSON.stringify(name)}, system-ui, sans-serif` : 'system-ui, sans-serif';
});

function contrastingText(hex: string) {
  const [red, green, blue] = [1, 3, 5].map(offset => {
    const value = parseInt(hex.slice(offset, offset + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue < 0.179 ? '#fff' : '#000';
}

const colors = computed(() => {
  const text = props.dark ? '#eff1f7' : '#252a37';
  const customText = props.appearance.background ? contrastingText(props.background) : text;
  const customSelection = props.appearance.highlight ? contrastingText(props.highlight) : text;
  return {
    '--panel-background': props.background,
    '--panel-selected': props.highlight,
    '--panel-text': customText,
    '--panel-selected-text': customSelection,
    '--panel-accent': props.appearance.highlight ? customSelection : (props.dark ? '#a7c6ff' : '#234e9b'),
  };
});
</script>

<template>
  <div class="preview-area">
    <div
      class="candidate-panel"
      :class="[appearance.layout, `number-${appearance.number_alignment}`, { dark, paginated, 'custom-background': appearance.background, 'custom-highlight': appearance.highlight }]"
      :style="colors"
    >
      <ol class="candidate-list" lang="zh-CN">
        <li v-for="(text, index) in candidates" :key="text" :class="{ selected: index === 0 }">
          <span>{{ index + 1 }}</span><span :style="{ fontFamily: candidateFont }">{{ text }}</span>
        </li>
      </ol>
      <div v-if="paginated" class="pager">
        <span>{{ pageLabel }}</span>
        <span class="previous" aria-hidden="true">‹ -</span>
        <span class="next" aria-hidden="true">= ›</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.preview-area {
  overflow-x: auto;
  padding: 2px;
}
.candidate-panel {
  --panel-border: #dde1e9;
  --panel-secondary: #586378;
  --panel-control: #edf0f6;
  --panel-disabled: #979fae;
  --number-offset: 2px;
  display: inline-block;
  max-width: min(100%, 688px);
  box-sizing: border-box;
  padding: 6px;
  border-radius: 10px;
  box-shadow: inset 0 0 0 1px var(--panel-border);
  background: var(--panel-background);
  color: var(--panel-text);
  font: 15px/1 system-ui, sans-serif;
}
.candidate-panel.dark {
  --panel-border: #34373f;
  --panel-secondary: #a3abbb;
  --panel-control: #292d36;
  --panel-disabled: #697080;
}
.candidate-panel.custom-background {
  --panel-border: color-mix(in srgb, var(--panel-text) 22%, var(--panel-background));
  --panel-secondary: color-mix(in srgb, var(--panel-text) 78%, var(--panel-background));
  --panel-control: color-mix(in srgb, var(--panel-text) 12%, var(--panel-background));
  --panel-disabled: color-mix(in srgb, var(--panel-text) 46%, var(--panel-background));
}
.vertical { width: 252px; }
.horizontal.paginated { min-width: 152px; }
.number-top { --number-offset: 0px; }
.number-bottom { --number-offset: 4px; }
.candidate-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  list-style: none;
  padding: 0;
  margin: 0;
}
.horizontal .candidate-list { flex-flow: row wrap; align-items: flex-start; }
.candidate-list li {
  display: flex;
  align-items: flex-start;
  min-height: 23px;
  max-width: 100%;
  box-sizing: border-box;
  padding: 4px 8px 4px 0;
  border-radius: 6px;
  overflow-wrap: anywhere;
}
.candidate-list li span:first-child {
  width: 28px;
  margin-top: var(--number-offset);
  flex-shrink: 0;
  text-align: center;
  font: 11px/1 monospace;
  color: var(--panel-secondary);
}
.candidate-list .selected {
  background: var(--panel-selected);
  color: var(--panel-selected-text);
}
.candidate-list .selected span:first-child { color: var(--panel-accent); }
.custom-highlight .selected {
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--panel-selected-text) 30%, var(--panel-selected));
}
.pager {
  display: grid;
  grid-template-columns: 1fr 32px 32px;
  align-items: end;
  gap: 4px;
  height: 24px;
  margin-top: 4px;
  padding-left: 8px;
  border-top: 1px solid var(--panel-border);
  color: var(--panel-secondary);
  font-size: 11px;
}
.pager span { line-height: 20px; }
.previous, .next { text-align: center; font-family: monospace; }
.previous { color: var(--panel-disabled); }
.next { color: var(--panel-text); background: var(--panel-control); border-radius: 5px; }
</style>
