import { useQuery } from '@tanstack/react-query'
import { useAction } from './auth'
import { api, query, type Schemas } from './client'

/** The API counts in half days, people in days. */
export const days = (halfDays: number) => String(halfDays / 2)

/** "1.5" typed by a person, as 3. Nothing when it is not a whole or half number of days. */
export function toHalfDays(text: string) {
  const found = /^(\d+)(?:\.(0|5)0*)?$/.exec(text.trim())
  return found ? Number(found[1]) * 2 + (found[2] === '5' ? 1 : 0) : undefined
}

const read = <T>(path: string) => ({ queryKey: [path], queryFn: () => api<T>('GET', path) })

export const useLeaveTypes = () => useQuery(read<Schemas['LeaveType'][]>('/leave-types'))
export const useHolidays = (year: number) => useQuery(read<Schemas['Holiday'][]>(`/holidays${query({ year: String(year) })}`))
export const useBalances = (employee: string, year: number) =>
  useQuery(read<Schemas['Balance'][]>(`/employees/${employee}/balances${query({ year: String(year) })}`))

/** Adds a leave type, or changes the one with an id. */
export const useSaveLeaveType = (id?: string) =>
  useAction((input: Schemas['LeaveTypeInput']) =>
    api<Schemas['LeaveType']>(id ? 'PATCH' : 'POST', id ? `/leave-types/${id}` : '/leave-types', input),
  )

export const useAddHoliday = () => useAction((input: Schemas['Holiday']) => api<Schemas['Holiday']>('POST', '/holidays', input))

export const useAdjust = (employee: string) =>
  useAction((input: Schemas['AdjustmentInput']) => api<void>('POST', `/employees/${employee}/balances/adjust`, input))

/**
 * The server refuses a change to a field that is not the person's, so only theirs are given here
 * and the others go back as the server has them now.
 */
export const useSaveCompany = () =>
  useAction(async (change: Partial<Schemas['CompanyInput']>) => {
    const { company } = await api<Schemas['Me']>('GET', '/me')
    const { name, time_zone, work_days } = company
    return api<Schemas['Company']>('PUT', '/company', { name, time_zone, work_days, ...change })
  })
