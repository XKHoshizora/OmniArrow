import catalog from '../../locales/messages.json'

const byLocale = { zh: 0, en: 1, ja: 2 }
export type Locale = keyof typeof byLocale
export type Language = 'system' | Locale
const preferred = navigator.language.split('-')[0]
let locale: Locale = preferred === 'ja' || preferred === 'zh' ? preferred : 'en'

// The native process chooses the effective language. Substitute slots once,
// so that literal braces or dollar signs in device names are never evaluated.
export function t(id: keyof typeof catalog, ...args: (string | number)[]) {
  return catalog[id][byLocale[locale]].replace(/\{(\d+)\}/g, (_, slot) =>
    String(args[Number(slot)] ?? ''),
  )
}
export function setLocale(next: Locale) {
  locale = next
  document.documentElement.lang = next === 'zh' ? 'zh-CN' : next
  document.title = 'Omni Arrow · ' + t('layout')
}
setLocale(locale)
