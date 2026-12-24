import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useI18n } from '../i18n'
import { api, query, type Schemas } from './client'

export type LeaveRequest = Schemas['LeaveRequest']
type Listed = { items: LeaveRequest[]; next?: string | null }

/** What waits for the viewer's decision, all of it. */
export const useApprovals = () =>
  useQuery({ queryKey: ['/leave-requests', 'approvals'], queryFn: () => api<Listed>('GET', '/leave-requests?view=approvals') })

/** One person's requests, newest first; one's own without an id. */
export const useHistory = (employee?: string) =>
  useInfiniteQuery({
    queryKey: ['/leave-requests', 'history', employee],
    queryFn: ({ pageParam }) => api<Listed>('GET', `/leave-requests${query({ employee_id: employee, cursor: pageParam })}`),
    initialPageParam: '',
    getNextPageParam: (page) => page.next ?? undefined,
  })

/** What a request would cost, or why it would be refused. Nothing is saved. */
export function usePreview(input: Schemas['LeaveInput'] | undefined) {
  const { locale } = useI18n()
  return useQuery({
    queryKey: ['leave-preview', locale, input],
    queryFn: () => api<Schemas['LeaveCost']>('POST', '/leave-requests/preview', input),
    enabled: !!input,
    gcTime: 0,
    retry: false,
  })
}

/** The preview is left alone: asked again after sending, it would answer that the days are already booked. */
export function useRequestLeave() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (input: Schemas['LeaveInput']) => api<LeaveRequest>('POST', '/leave-requests', input),
    onSuccess: () => client.invalidateQueries({ predicate: ({ queryKey }) => queryKey[0] !== 'leave-preview' }),
  })
}

/** Approves, rejects or cancels. Everything is read again also after a refusal: someone else may have been first. */
export function useChangeLeave(id: string) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: ({ to, note }: { to: 'approve' | 'reject' | 'cancel'; note: string }) =>
      api<void>('POST', `/leave-requests/${id}/${to}`, to === 'cancel' ? undefined : { note: note || null }),
    onSettled: () => client.invalidateQueries(),
  })
}

export const useAway = (from: string, to: string) => {
  const path = `/leave-calendar${query({ from, to })}`
  return useQuery({ queryKey: [path], queryFn: () => api<Schemas['Away'][]>('GET', path) })
}
