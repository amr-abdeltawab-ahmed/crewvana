import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { useRef } from 'react'
import { setLocale, type Locale } from '../i18n'
import { api, ApiError, type Schemas } from './client'

/** Who is signed in; null when nobody is. */
export function useMe() {
  const client = useQueryClient()
  return useQuery({
    queryKey: ['me'],
    queryFn: async () => {
      const me = await api<Schemas['Me']>('GET', '/me').catch((error: unknown) => {
        if (error instanceof ApiError && error.status === 401) return null
        throw error
      })
      // Someone else signed in from another tab: what is cached is not theirs to see.
      const before = client.getQueryData<Schemas['Me'] | null>(['me'])
      if (before !== undefined && before?.email !== me?.email) forget(client)
      return me
    },
  })
}

/**
 * For what is drawn behind sign-in. When a session ends, a page may be drawn once more before
 * it is taken down: it then still sees who was there.
 */
export function useSignedIn() {
  const me = useMe().data
  const last = useRef(me)
  if (me) last.current = me
  return last.current!
}

export function useSetupState(enabled: boolean) {
  return useQuery({ queryKey: ['setup'], queryFn: () => api<Schemas['SetupState']>('GET', '/setup'), enabled })
}

function forget(client: QueryClient) {
  client.removeQueries({ predicate: ({ queryKey }) => queryKey[0] !== 'me' && queryKey[0] !== 'setup' })
}

/** Forgets what the previous person could see, then says who is here now. */
export function become(client: QueryClient, me: Schemas['Me'] | null) {
  forget(client)
  client.setQueryData(['me'], me)
}

/** A change on the server, after which everything on screen is read again. */
export function useAction<Input, Output>(send: (input: Input) => Promise<Output>) {
  const client = useQueryClient()
  return useMutation({ mutationFn: send, onSuccess: () => client.invalidateQueries() })
}

/** Signs in by whichever way `send` takes. */
function useSession<Input>(send: (input: Input) => Promise<Schemas['Me']>) {
  const client = useQueryClient()
  return useMutation({ mutationFn: send, onSuccess: (me) => become(client, me) })
}

export const useSignIn = () => useSession((input: Schemas['Credentials']) => api<Schemas['Me']>('POST', '/auth/login', input))

export const useChangePassword = () =>
  useSession((input: Schemas['PasswordChange']) => api<Schemas['Me']>('POST', '/auth/password', input))

export const useLink = (token: string) =>
  useQuery({ queryKey: ['link', token], queryFn: () => api<Schemas['Link']>('GET', `/auth/tokens/${token}`), retry: false })

export const useUseLink = (token: string) =>
  useSession((input: Schemas['NewPassword']) => api<Schemas['Me']>('POST', `/auth/tokens/${token}`, input))

export const useForgot = () => useMutation({ mutationFn: (input: Schemas['Forgot']) => api<void>('POST', '/auth/forgot', input) })

export function useSetup() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (input: Schemas['Setup']) => api<Schemas['Me']>('POST', '/setup', input),
    onSuccess: (me) => {
      client.setQueryData(['setup'], (old: Schemas['SetupState']) => ({ ...old, needed: false }))
      become(client, me)
    },
    // Someone else set it up first: the sign-in page is what is left.
    onError: (error) => {
      if (error instanceof ApiError && error.code === 'already_set_up') void client.invalidateQueries({ queryKey: ['setup'] })
    },
  })
}

export function useSignOut() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: () => api<void>('POST', '/auth/logout'),
    onSuccess: () => become(client, null),
  })
}

/** Switches the page, and remembers it on the account when signed in. */
export function useSwitchLocale() {
  const client = useQueryClient()
  return (next: Locale) => {
    setLocale(next)
    if (client.getQueryData(['me'])) void api('PATCH', '/me', { locale: next }).catch(() => {})
  }
}
