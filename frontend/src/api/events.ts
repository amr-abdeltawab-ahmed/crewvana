import { useQuery } from '@tanstack/react-query'
import { useAction } from './auth'
import { api, type Schemas } from './client'

/** Asked again every minute while the page is in view. */
export const useNotifications = () =>
  useQuery({ queryKey: ['/notifications'], queryFn: () => api<Schemas['Notifications']>('GET', '/notifications'), refetchInterval: 60_000 })

export const useMarkRead = () => useAction((input: Schemas['ReadInput']) => api<void>('POST', '/notifications/read', input))
