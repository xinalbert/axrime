export interface Appearance {
  theme: 'system' | 'light' | 'dark';
  layout: 'vertical' | 'horizontal';
  number_alignment: 'top' | 'center' | 'bottom';
  font_family: string | null;
  background: string | null;
  highlight: string | null;
}

export const pinyinLayouts = [
  'full', 'flypy', 'ziranma', 'microsoft', 'sogou', 'abc', 'xiaolang', 'shoudao', 'jiajia', 'ziguang', 'zhuyin',
] as const;
export type PinyinLayout = typeof pinyinLayouts[number];

export interface Settings {
  version: number;
  input: { candidate_count: number; learn_from_selection: boolean; pinyin_layout: PinyinLayout };
  appearance: Appearance;
}

export type SettingsField = keyof Settings['input'] | keyof Appearance;

export interface SettingsMergePreview {
  incoming: Settings;
  fields: SettingsField[];
}

export interface SettingsSnapshot {
  config: Settings;
  path: string;
  can_manage_pinyin_dictionary: boolean;
  can_manage_user_dictionaries: boolean;
  show_candidate_pager: boolean;
}

interface SchemaNode {
  $ref?: string;
  type?: string;
  properties?: Record<string, SchemaNode>;
  minimum?: number;
  maximum?: number;
  default?: unknown;
}

interface SettingsSchema extends SchemaNode {
  $defs?: Record<string, SchemaNode>;
}

export interface InputSchema {
  candidateCount: { min: number; max: number; defaultValue: number };
  defaultLearning: boolean;
  defaultPinyinLayout: PinyinLayout;
}

interface ConfigUpdate {
  candidateCount: number;
  expectedCount: number;
  appearance: { value: Appearance; expected: Appearance };
  learning?: { value: boolean; expected: boolean };
  pinyinLayout: { value: PinyinLayout; expected: PinyinLayout };
}

export interface PersonalEntry {
  text: string;
  code: string;
}

export interface PersonalDictionary {
  version: number;
  entries: PersonalEntry[];
}

interface PersonalDictionaryUpdate {
  dictionary: PersonalDictionary;
  expected: PersonalDictionary;
}

interface RimePersonalImport {
  dictionary: PersonalDictionary;
  skipped_lines: number[];
}

export interface PersonalSyncPreview {
  revision: string | PersonalDictionary;
  added: PersonalDictionary;
  removed: PersonalDictionary;
}

interface PersonalSyncUpdate {
  source: string;
  revision: PersonalSyncPreview['revision'];
}

export interface LearnedEntry extends PersonalEntry {
  count: number;
}

export interface LearnedFrequencies {
  version: number;
  entries: LearnedEntry[];
}

export interface LearningSyncPreview {
  revision: string | LearnedFrequencies;
  changes: Array<PersonalEntry & { before: number; after: number }>;
}

interface LearningSyncUpdate {
  source: string;
  revision: LearningSyncPreview['revision'];
}

interface LearningUpdate {
  frequencies: LearnedFrequencies;
  expected: LearnedFrequencies;
}

interface RimeLearningImportRequest {
  frequencies: LearnedFrequencies;
  source: string;
}

interface RimeLearningImport {
  frequencies: LearnedFrequencies;
  skipped_lines: number[];
}

const token = new URLSearchParams(window.location.hash.slice(1)).get('token');

async function request(
  path: string,
  method: 'GET' | 'PUT' | 'POST' = 'GET',
  body?: ConfigUpdate | PersonalDictionaryUpdate | PersonalSyncUpdate | LearningUpdate | LearningSyncUpdate | RimeLearningImportRequest | { file: string; source: string }[] | File,
): Promise<Response> {
  const headers = new Headers();
  if (token) headers.set('Authorization', `Bearer ${token}`);
  const file = body instanceof File;
  if (body) headers.set('Content-Type', file ? 'application/yaml' : 'application/json');
  const response = await fetch(path, {
    method,
    headers,
    body: file ? body : JSON.stringify(body),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => undefined);
    throw error ?? new Error(`HTTP ${response.status} ${response.statusText}`);
  }
  return response;
}

export async function getInputSchema(): Promise<InputSchema> {
  const schema: SettingsSchema = await (await request('/api/schema')).json();
  const input = schema.properties?.input;
  const definitionPrefix = '#/$defs/';
  const resolved = input?.$ref?.startsWith(definitionPrefix)
    ? schema.$defs?.[input.$ref.slice(definitionPrefix.length)]
    : input;
  const field = resolved?.properties?.candidate_count;
  const min = field?.minimum;
  const max = field?.maximum;
  const defaultValue = field?.default;
  if (
    field?.type !== 'integer' || typeof min !== 'number' || typeof max !== 'number'
    || typeof defaultValue !== 'number' || !Number.isInteger(defaultValue)
    || defaultValue < min || defaultValue > max
  ) {
    throw new Error('Invalid JSON Schema for input.candidate_count');
  }
  const defaultLearning = resolved?.properties?.learn_from_selection?.default;
  if (typeof defaultLearning !== 'boolean') {
    throw new Error('Invalid JSON Schema for input.learn_from_selection');
  }
  const defaultPinyinLayout = resolved?.properties?.pinyin_layout?.default;
  const layout = pinyinLayouts.find((value) => value === defaultPinyinLayout);
  if (!layout) {
    throw new Error('Invalid JSON Schema for input.pinyin_layout');
  }
  return { candidateCount: { min, max, defaultValue }, defaultLearning, defaultPinyinLayout: layout };
}

export async function getConfig(): Promise<SettingsSnapshot> {
  return (await request('/api/config')).json();
}

export async function updateConfig(update: ConfigUpdate): Promise<Settings> {
  return (await request('/api/config', 'PUT', update)).json();
}

export async function readConfigBackup(file: File): Promise<Settings> {
  return (await request('/api/config/import', 'POST', file)).json();
}

export async function previewConfigMerge(file: File): Promise<SettingsMergePreview> {
  return (await request('/api/config/merge/preview', 'POST', file)).json();
}

export async function exportConfig(): Promise<Blob> {
  return (await request('/api/config/export')).blob();
}

export async function hasCustomDictionary(): Promise<boolean> {
  return (await (await request('/api/dictionary/pinyin')).json()).custom;
}

export async function importDictionary(files: File[]): Promise<{ skipped_rows: number; generation_tables: number }> {
  if (files.length === 1 && !files[0].name.endsWith('.dict.yaml')) {
    await request('/api/dictionary/pinyin/import', 'POST', files[0]);
    return { skipped_rows: 0, generation_tables: 0 };
  }
  if (files.reduce((bytes, file) => bytes + file.size, 0) > 64 * 1024 * 1024) {
    throw new Error('Dictionary files exceed 64 MiB in total');
  }
  const tables = await Promise.all(files.map(async (file) => ({
    file: file.name,
    source: new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await file.arrayBuffer()),
  })));
  return (await request('/api/dictionary/pinyin/import-tables', 'POST', tables)).json();
}

export async function exportDictionary(): Promise<Blob> {
  return (await request('/api/dictionary/pinyin/export')).blob();
}

export async function resetDictionary(): Promise<void> {
  await request('/api/dictionary/pinyin/reset', 'POST');
}

export async function getPersonalDictionary(): Promise<PersonalDictionary> {
  return (await request('/api/dictionary/personal')).json();
}

export async function savePersonalDictionary(update: PersonalDictionaryUpdate): Promise<PersonalDictionary> {
  return (await request('/api/dictionary/personal', 'PUT', update)).json();
}

export async function readPersonalBackup(file: File): Promise<PersonalDictionary> {
  return (await request('/api/dictionary/personal/import', 'POST', file)).json();
}

export async function readRimePersonalExport(file: File): Promise<RimePersonalImport> {
  return (await request('/api/dictionary/personal/import-rime', 'POST', file)).json();
}

export async function exportPersonalDictionary(): Promise<Blob> {
  return (await request('/api/dictionary/personal/export')).blob();
}

export async function exportPersonalSync(): Promise<Blob> {
  return (await request('/api/dictionary/personal/sync/export', 'POST')).blob();
}

export async function previewPersonalSync(file: File): Promise<PersonalSyncPreview> {
  return (await request('/api/dictionary/personal/sync/preview', 'POST', file)).json();
}

export async function applyPersonalSync(file: File, revision: PersonalSyncPreview['revision']): Promise<PersonalDictionary> {
  const source = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
  return (await request('/api/dictionary/personal/sync/apply', 'POST', { source, revision })).json();
}

export async function getLearning(): Promise<LearnedFrequencies> {
  return (await request('/api/dictionary/learning')).json();
}

export async function exportLearningSync(): Promise<Blob> {
  return (await request('/api/dictionary/learning/sync/export', 'POST')).blob();
}

export async function previewLearningSync(file: File): Promise<LearningSyncPreview> {
  return (await request('/api/dictionary/learning/sync/preview', 'POST', file)).json();
}

export async function applyLearningSync(file: File, revision: LearningSyncPreview['revision']): Promise<LearnedFrequencies> {
  const source = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
  return (await request('/api/dictionary/learning/sync/apply', 'POST', { source, revision })).json();
}

export async function saveLearning(update: LearningUpdate): Promise<LearnedFrequencies> {
  return (await request('/api/dictionary/learning', 'PUT', update)).json();
}

export async function readLearningBackup(file: File): Promise<LearnedFrequencies> {
  return (await request('/api/dictionary/learning/import', 'POST', file)).json();
}

export async function readRimeLearningExport(file: File, frequencies: LearnedFrequencies): Promise<RimeLearningImport> {
  const source = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
  return (await request('/api/dictionary/learning/import-rime', 'POST', { frequencies, source })).json();
}

export async function exportLearning(): Promise<Blob> {
  return (await request('/api/dictionary/learning/export')).blob();
}

export function downloadFile(file: Blob, name: string) {
  const url = URL.createObjectURL(file);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function noteActivity(): Promise<void> {
  await request('/api/activity', 'POST');
}

export async function finishSettings(): Promise<void> {
  await request('/api/finish', 'POST');
}

export function describeError(error: unknown): { kind: string; detail: string } {
  if (
    typeof error === 'object' && error !== null &&
    'kind' in error && typeof error.kind === 'string' &&
    'detail' in error && typeof error.detail === 'string'
  ) {
    return { kind: error.kind, detail: error.detail };
  }
  return { kind: 'runtime', detail: error instanceof Error ? error.message : String(error) };
}
