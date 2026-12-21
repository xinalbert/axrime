import { FluentBundle, FluentResource, type FluentVariable } from '@fluent/bundle';
import en from './locales/en-US.ftl?raw';
import zh from './locales/zh-CN.ftl?raw';

const resources = { 'en-US': en, 'zh-CN': zh };
export type Locale = keyof typeof resources;

const bundles = new Map(
  (Object.keys(resources) as Locale[]).map((locale) => {
    const bundle = new FluentBundle(locale);
    bundle.addResource(new FluentResource(resources[locale]));
    return [locale, bundle];
  }),
);

export function preferredLocale(): Locale {
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US';
}

export function translate(locale: Locale, id: string, args?: Record<string, FluentVariable>): string {
  for (const language of [locale, 'en-US'] as const) {
    const bundle = bundles.get(language);
    const message = bundle?.getMessage(id);
    if (bundle && message?.value) {
      return bundle.formatPattern(message.value, args);
    }
  }
  return id;
}
