import { expect, it } from 'vitest'
import { addMonths, halves, monthDays, weekday } from './month'

it('counts months and days as calendar dates', () => {
  expect([addMonths('2026-12', 1), addMonths('2027-01', -1), addMonths('2026-03', -15)]).toEqual(['2027-01', '2026-12', '2024-12'])
  expect(['2026-12', '2027-02', '2028-02'].map((month) => monthDays(month).length)).toEqual([31, 28, 29])
  expect([monthDays('2027-03')[0], monthDays('2027-03')[30]]).toEqual(['2027-03-01', '2027-03-31'])
  expect([weekday('2026-12-24'), weekday('2026-12-27')]).toEqual([4, 7])
  const leave = { start_date: '2027-03-01', end_date: '2027-03-03', starts_midday: true, ends_midday: true }
  expect(['2027-02-28', '2027-03-01', '2027-03-02', '2027-03-03', '2027-03-04'].map((day) => halves(leave, day))).toEqual([[false, false], [false, true], [true, true], [true, false], [false, false]])
})
