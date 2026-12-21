import { invoke } from '@tauri-apps/api/core';

export interface Settings {
  version: number;
  input: { candidate_count: number };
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

export async function getCandidateField(): Promise<IntegerField> {
  const schema = await invoke<SettingsSchema>('get_config_schema');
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

export function getConfig(): Promise<SettingsSnapshot> {
  return invoke('get_config');
}

export function updateConfig(candidateCount: number, expectedCount: number): Promise<Settings> {
  return invoke('update_config', { candidateCount, expectedCount });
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
