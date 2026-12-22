export interface Appearance {
  theme: 'system' | 'light' | 'dark';
  layout: 'vertical' | 'horizontal';
  background: string | null;
  highlight: string | null;
}

export interface Settings {
  version: number;
  input: { candidate_count: number };
  appearance: Appearance;
}

export interface SettingsSnapshot {
  config: Settings;
  path: string;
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

export interface IntegerField {
  min: number;
  max: number;
  defaultValue: number;
}

interface ConfigUpdate {
  candidateCount: number;
  expectedCount: number;
  appearance: { value: Appearance; expected: Appearance };
}

const token = new URLSearchParams(window.location.hash.slice(1)).get('token');

async function request(
  path: string,
  method: 'GET' | 'PUT' | 'POST' = 'GET',
  update?: ConfigUpdate,
): Promise<Response> {
  const headers = new Headers();
  if (token) headers.set('Authorization', `Bearer ${token}`);
  if (update) headers.set('Content-Type', 'application/json');
  const response = await fetch(path, {
    method,
    headers,
    body: update ? JSON.stringify(update) : undefined,
  });
  if (!response.ok) {
    const error = await response.json().catch(() => undefined);
    throw error ?? new Error(`HTTP ${response.status} ${response.statusText}`);
  }
  return response;
}

export async function getCandidateField(): Promise<IntegerField> {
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
  return { min, max, defaultValue };
}

export async function getConfig(): Promise<SettingsSnapshot> {
  return (await request('/api/config')).json();
}

export async function updateConfig(update: ConfigUpdate): Promise<Settings> {
  return (await request('/api/config', 'PUT', update)).json();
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
