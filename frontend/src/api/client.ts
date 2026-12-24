import { locale } from '../i18n'
import type { components } from './schema'

export type Schemas = components['schemas']
type Problem = Schemas['ErrorBody']['error']

/** "?search=a&cursor=b" from the filled-in values, or nothing. */
export function query(values: Record<string, string | undefined>) {
  const filled = Object.entries(values).filter((pair): pair is [string, string] => !!pair[1])
  return filled.length ? `?${new URLSearchParams(filled)}` : ''
}

export class ApiError extends Error {
  status: number
  code: string
  fields: Problem['fields']

  constructor(status: number, problem?: Problem) {
    super(problem?.message)
    this.status = status
    this.code = problem?.code ?? ''
    this.fields = problem?.fields ?? {}
  }
}

export async function api<T>(method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE', path: string, body?: unknown): Promise<T> {
  // A file goes as it is; everything else as JSON.
  const file = body instanceof Blob
  const response = await fetch(`/api${path}`, {
    method,
    headers: {
      'Accept-Language': locale(),
      ...(body !== undefined && { 'Content-Type': file ? 'application/octet-stream' : 'application/json' }),
    },
    body: file ? body : body === undefined ? undefined : JSON.stringify(body),
  })
  if (response.status === 204) return undefined as T
  const data = await response.json().catch(() => undefined)
  if (!response.ok || data === undefined) throw new ApiError(response.status, data?.error)
  return data as T
}
