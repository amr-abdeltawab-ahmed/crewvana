import { expect, it } from 'vitest'
import { days, toHalfDays } from './leave'

it('turns days into half days and back, and refuses anything finer', () => {
  expect(['21', '1.5', '0.50', '0', '1.25', '1.55', '-1', '.5', ''].map(toHalfDays)).toEqual([42, 3, 1, 0, undefined, undefined, undefined, undefined, undefined])
  expect([42, 3, 1, -3, 0].map(days)).toEqual(['21', '1.5', '0.5', '-1.5', '0'])
})
