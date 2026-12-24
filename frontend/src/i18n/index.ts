import { useSyncExternalStore } from 'react'
import { ar } from './ar'
import { en } from './en'
import type { components } from '../api/schema'

export type Locale = components['schemas']['Locale']

const dictionaries = { en, ar }
const listeners = new Set<() => void>()
const stored = localStorage.getItem('locale')
let current: Locale = stored === 'ar' || stored === 'en' ? stored : navigator.language.startsWith('ar') ? 'ar' : 'en'

function applyToDocument() {
  document.documentElement.lang = current
  document.documentElement.dir = current === 'ar' ? 'rtl' : 'ltr'
}
applyToDocument()

export const locale = () => current

export function setLocale(next: Locale) {
  current = next
  localStorage.setItem('locale', next)
  applyToDocument()
  listeners.forEach((listener) => listener())
}

const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function useI18n() {
  const active = useSyncExternalStore(subscribe, locale)
  return { t: dictionaries[active], locale: active }
}

/** Western digits and the Gregorian calendar in both languages. */
export const tag = (language: Locale) => `${language}-u-nu-latn-ca-gregory`

/** Puts values in place of "{name}". */
export const fill = (text: string, values: Record<string, string>) =>
  text.replace(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole)

/** A date read and written in UTC, so that it is the same day in every browser. */
const utc = (date: string) => new Date(`${date}T00:00:00Z`)

export const formatDate = (date: string, language: Locale, options: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat(tag(language), { ...options, timeZone: 'UTC' }).format(utc(date))

/** When something happened, in the company's time zone. */
export const formatTime = (at: string, language: Locale, timeZone: string) =>
  new Intl.DateTimeFormat(tag(language), { dateStyle: 'medium', timeStyle: 'short', timeZone }).format(new Date(at))

/** Money arrives as an integer in minor units. No floats on the way to the screen. */
export const money = (minor: number, currency: string, decimals: number, language: Locale) =>
  new Intl.NumberFormat(tag(language), {
    style: 'currency',
    currency,
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  }).format(`${minor}E-${decimals}` as Intl.StringNumericLiteral)

/** "45.5" typed by a person, as 4550 with two decimals. Anything else is -1, which the server refuses. */
export function toMinor(text: string, decimals: number) {
  const found = /^(\d+)(?:\.(\d*))?$/.exec(text.trim())
  const fraction = found?.[2] ?? ''
  return found && fraction.length <= decimals ? Number(found[1] + fraction.padEnd(decimals, '0')) : -1
}

export const fromMinor = (minor: number, decimals: number) => {
  const digits = String(minor).padStart(decimals + 1, '0')
  return decimals ? `${digits.slice(0, -decimals)}.${digits.slice(-decimals)}` : digits
}

/** 1 is Monday, as the server counts. 2024-01-01 was a Monday. */
export const weekdayName = (day: number, language: Locale, weekday: 'short' | 'long' = 'short') =>
  formatDate(`2024-01-0${day}`, language, { weekday })

/** The seven days of the week that holds `today`, starting on the first working day after the days off. */
export function week(today: string, workDays: number[]) {
  const days = [1, 2, 3, 4, 5, 6, 7]
  const first = days.find((day) => workDays.includes(day) && !workDays.includes(((day + 5) % 7) + 1)) ?? 1
  const now = utc(today)
  const back = (now.getUTCDay() - (first % 7) + 7) % 7
  return days.map((_, i) => {
    const date = new Date(now.getTime() + (i - back) * 86_400_000)
    const day = date.getUTCDay() || 7
    return { date: date.toISOString().slice(0, 10), day, works: workDays.includes(day) }
  })
}
