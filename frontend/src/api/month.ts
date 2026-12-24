/** Arithmetic on the API's "YYYY-MM-DD" and "YYYY-MM" strings. UTC only, so no time zone can move a day. */

export function addMonths(month: string, by: number) {
  const [year, number] = month.split('-').map(Number)
  return new Date(Date.UTC(year, number - 1 + by, 1)).toISOString().slice(0, 7)
}

export function monthDays(month: string) {
  const [year, number] = month.split('-').map(Number)
  const count = new Date(Date.UTC(year, number, 0)).getUTCDate()
  return Array.from({ length: count }, (_, i) => `${month}-${String(i + 1).padStart(2, '0')}`)
}

/** 1 is Monday, as the server counts. */
export const weekday = (date: string) => new Date(`${date}T00:00:00Z`).getUTCDay() || 7

export interface Span {
  start_date: string
  end_date: string
  starts_midday: boolean
  ends_midday: boolean
}

/** Which halves of a day the leave covers: before and after midday. */
export function halves(leave: Span, date: string): [boolean, boolean] {
  const inside = leave.start_date <= date && date <= leave.end_date
  return [inside && !(leave.starts_midday && date === leave.start_date), inside && !(leave.ends_midday && date === leave.end_date)]
}
