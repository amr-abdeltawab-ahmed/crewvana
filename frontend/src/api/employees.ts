import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { useAction } from './auth'
import { api, query, type Schemas } from './client'

/** A list that grows by a page at a time. */
export function usePages<T>(path: string, search = '') {
  return useInfiniteQuery({
    queryKey: [path, search],
    queryFn: ({ pageParam }) =>
      api<{ items: T[]; next?: string | null }>('GET', `${path}${query({ search, cursor: pageParam })}`),
    initialPageParam: '',
    getNextPageParam: (page) => page.next ?? undefined,
  })
}

const read = <T>(path: string) => ({ queryKey: [path], queryFn: () => api<T>('GET', path) })

export const useEmployee = (id: string) => useQuery(read<Schemas['Employee']>(`/employees/${id}`))
export const usePrivate = (id: string) => useQuery(read<Schemas['Private']>(`/employees/${id}/private`))
export const useContracts = (id: string) => useQuery(read<Schemas['Contract'][]>(`/employees/${id}/contracts`))

export const useAddEmployee = () =>
  useAction((input: Schemas['NewEmployee']) => api<Schemas['Employee']>('POST', '/employees', input))

export const useSaveEmployee = (id: string) =>
  useAction((input: Schemas['EmployeeInput']) => api<Schemas['Employee']>('PATCH', `/employees/${id}`, input))

export const useSavePrivate = (id: string) =>
  useAction((input: Schemas['Private']) => api<Schemas['Private']>('PUT', `/employees/${id}/private`, input))

/** Adds a contract, or changes the one with an id. */
export const useSaveContract = (employee: string, contract?: string) =>
  useAction((input: Schemas['ContractInput']) =>
    contract
      ? api<void>('PATCH', `/contracts/${contract}`, input)
      : api<void>('POST', `/employees/${employee}/contracts`, input),
  )

export const useInvite = (id: string) => useAction(() => api<Schemas['Invitation']>('POST', `/employees/${id}/invite`))

export const useSetAccess = (user: string) =>
  useAction((input: Schemas['Access']) => api<void>('PATCH', `/users/${user}`, input))
