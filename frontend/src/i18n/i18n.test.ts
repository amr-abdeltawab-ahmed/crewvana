import { expect, it } from 'vitest'
import { fromMinor, money, setLocale, toMinor, week } from '.'

it('turns the page right to left for Arabic', () => {
  setLocale('ar')
  expect([document.documentElement.dir, document.documentElement.lang]).toEqual(['rtl', 'ar'])
  setLocale('en')
  expect(document.documentElement.dir).toBe('ltr')
})

it('starts the week after the days off', () => {
  // 2026-12-23 is a Wednesday.
  const sunday = week('2026-12-23', [7, 1, 2, 3, 4])
  expect([sunday[0].date, sunday[0].day, sunday.filter((d) => d.works).length]).toEqual(['2026-12-20', 7, 5])
  expect(week('2026-12-23', [1, 2, 3, 4, 5])[0].date).toBe('2026-12-21')
  // No day off at all: Monday.
  expect(week('2026-12-23', [1, 2, 3, 4, 5, 6, 7])[0].date).toBe('2026-12-21')
})

it('reads and writes money without floats', () => {
  expect(['45.5', '45', '0.07', '1.005', '-1', 'x'].map((text) => toMinor(text, 2))).toEqual([4550, 4500, 7, -1, -1, -1])
  expect([fromMinor(7, 2), fromMinor(4550, 2), fromMinor(12, 0), fromMinor(1234, 3)]).toEqual(['0.07', '45.50', '12', '1.234'])
  expect(money(460000, 'EGP', 2, 'en')).toContain('4,600.00')
})
