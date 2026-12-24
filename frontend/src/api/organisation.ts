import { useQuery } from '@tanstack/react-query'
import type { Locale } from '../i18n'
import { useAction } from './auth'
import { api, query, type Schemas } from './client'

export type Kind = 'departments' | 'positions'

const read = <T>(path: string) => ({ queryKey: [path], queryFn: () => api<T>('GET', path) })

export const useUnits = (kind: Kind) => useQuery(read<Schemas['OrgUnit'][]>(`/${kind}`))
export const useChart = () => useQuery(read<Schemas['DirectoryEntry'][]>('/org'))
export const useJobs = (employee: string) => useQuery(read<Schemas['JobChange'][]>(`/employees/${employee}/job-changes`))
export const useDocuments = (employee: string) => useQuery(read<Schemas['EmployeeDocument'][]>(`/employees/${employee}/documents`))

/** The name in the page's language; the first one when there is no Arabic. */
export const named = (locale: Locale, name?: string | null, arabic?: string | null) => (locale === 'ar' && arabic) || name || ''

/** What a job can be made of. Ready only when all three lists are, so nothing is left out by accident. */
export function useChoices() {
  const departments = useUnits('departments')
  const positions = useUnits('positions')
  const people = useChart()
  return {
    data: departments.data && positions.data && people.data && { departments: departments.data, positions: positions.data, people: people.data },
    error: departments.error ?? positions.error ?? people.error,
    refetch: () => Promise.all([departments.refetch(), positions.refetch(), people.refetch()]),
  }
}

/** Adds a department or position, or renames the one with an id. */
export const useSaveUnit = (kind: Kind, id?: string) =>
  useAction((input: Schemas['OrgUnitInput']) =>
    api<Schemas['OrgUnit']>(id ? 'PATCH' : 'POST', id ? `/${kind}/${id}` : `/${kind}`, input),
  )

export const useRemove = () => useAction((path: string) => api<void>('DELETE', path))

export const useAddJobChange = (employee: string) =>
  useAction((input: Schemas['JobChangeInput']) => api<void>('POST', `/employees/${employee}/job-changes`, input))

/** The file is the body itself; what is said about it goes in the address. */
export const useUpload = (employee: string) =>
  useAction(({ file, category, name, shared }: { file: File; category: string; name: string; shared: boolean }) =>
    api<Schemas['EmployeeDocument']>(
      'POST',
      `/employees/${employee}/documents${query({ category, name, shared: shared ? 'true' : undefined })}`,
      file,
    ),
  )
