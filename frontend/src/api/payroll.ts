import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { fromMinor, locale } from '../i18n'
import { useAction } from './auth'
import { api, ApiError, query, type Schemas } from './client'

/** Basis points as a percentage: 850 is "8.5". Typed back with `toMinor(text, 2)`. */
export const percent = (bp: number) => fromMinor(bp, 2).replace(/\.?0+$/, '')

const read = <T>(path: string) => ({ queryKey: [path], queryFn: () => api<T>('GET', path) })

export const useComponents = () => useQuery(read<Schemas['PayComponent'][]>('/pay-components'))
export const useRules = () => useQuery(read<Schemas['PayRule'][]>('/pay-rules'))
export const useAssigned = (employee: string) => useQuery(read<Schemas['AssignedComponents']>(`/employees/${employee}/components`))
export const useRuns = () => useQuery(read<Schemas['PayrollRun'][]>('/payroll-runs'))
/** Each read is logged, so not again whenever the window gets the focus. */
export const useRun = (id: string) =>
  useQuery({ ...read<Schemas['PayrollRunDetail']>(`/payroll-runs/${id}`), refetchOnWindowFocus: false })

/** Adjustments or payslips, of one person when given. */
export const usePaged = <T>(path: string, employee?: string) =>
  useInfiniteQuery({
    queryKey: [path, employee],
    queryFn: ({ pageParam }) =>
      api<{ items: T[]; next?: string | null }>('GET', `${path}${query({ employee_id: employee, cursor: pageParam })}`),
    initialPageParam: '',
    getNextPageParam: (page) => page.next ?? undefined,
  })

/** Adds, or changes the one with an id. */
export const useSaveComponent = (id?: string) =>
  useAction((input: Schemas['PayComponentInput']) =>
    api<Schemas['PayComponent']>(id ? 'PATCH' : 'POST', id ? `/pay-components/${id}` : '/pay-components', input),
  )
export const useSaveRule = (id?: string) =>
  useAction((input: Schemas['PayRuleInput']) =>
    api<Schemas['PayRule']>(id ? 'PATCH' : 'POST', id ? `/pay-rules/${id}` : '/pay-rules', input),
  )
export const useAssign = (employee: string) =>
  useAction((input: Schemas['AssignedComponents']) => api<void>('PUT', `/employees/${employee}/components`, input))
export const useAddAdjustment = () =>
  useAction((input: Schemas['PayAdjustmentInput']) => api<Schemas['PayAdjustment']>('POST', '/pay-adjustments', input))

export const useStartRun = () =>
  useAction((input: Schemas['NewPayrollRun']) => api<Schemas['PayrollRunDetail']>('POST', '/payroll-runs', input))
export const useRecalculate = (id: string) => useAction(() => api<Schemas['PayrollRunDetail']>('POST', `/payroll-runs/${id}/recalculate`))
export const useFinalize = (id: string) => useAction(() => api<void>('POST', `/payroll-runs/${id}/finalize`))
/** Everything is read again but the run that is gone: its page must stay to leave for the list. */
export function useDeleteRun(id: string) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: () => api<void>('DELETE', `/payroll-runs/${id}`),
    onSuccess: () => client.invalidateQueries({ predicate: ({ queryKey }) => queryKey[0] !== `/payroll-runs/${id}` }),
  })
}

/** A plain link would send the browser's language, not the page's, so the PDF is fetched and saved from memory. */
export const usePayslipPdf = () =>
  useMutation({
    mutationFn: async ({ id, period }: { id: string; period: string }) => {
      const response = await fetch(`/api/payslips/${id}/pdf`, { headers: { 'Accept-Language': locale() } })
      if (!response.ok) throw new ApiError(response.status, (await response.json().catch(() => undefined))?.error)
      const url = URL.createObjectURL(await response.blob())
      Object.assign(document.createElement('a'), { href: url, download: `payslip-${period}.pdf` }).click()
      setTimeout(() => URL.revokeObjectURL(url), 60_000)
    },
  })
