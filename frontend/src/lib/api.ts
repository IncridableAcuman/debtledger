// All HTTP goes through here. The access token lives in memory only; the refresh token
// is an httpOnly cookie, so a 401 triggers one shared refresh attempt and a retry.
import type { Session } from './types'

export class ApiError extends Error {
  status: number
  code: string
  constructor(status: number, code: string, message: string) {
    super(message)
    this.status = status
    this.code = code
  }
}

let accessToken: string | null = null
let refreshing: Promise<(Session & { access_token: string }) | null> | null = null
let onSessionLost: () => void = () => {}

export function setAccessToken(token: string | null) {
  accessToken = token
}

export function setOnSessionLost(fn: () => void) {
  onSessionLost = fn
}

async function doRefresh() {
  const res = await fetch('/api/auth/refresh', { method: 'POST', credentials: 'same-origin' })
  if (!res.ok) return null
  const data = await res.json()
  accessToken = data.access_token
  return data
}

/**
 * One refresh at a time, across all open tabs. The refresh token rotates on every use and all tabs
 * share the cookie, so two tabs refreshing concurrently would present the same (soon revoked) token.
 * The Web Locks API serializes them; the second tab then sends the already-rotated cookie.
 */
export function refreshSession() {
  if (!refreshing) {
    const run = () => doRefresh()
    refreshing = (navigator.locks ? navigator.locks.request('qd-auth-refresh', run) : run())
      .catch(() => null)
      .finally(() => {
        refreshing = null
      })
  }
  return refreshing
}

async function parseError(res: Response): Promise<ApiError> {
  try {
    const body = await res.json()
    return new ApiError(res.status, body?.error?.code ?? 'error', body?.error?.message ?? 'Xatolik yuz berdi')
  } catch {
    return new ApiError(res.status, 'error', `Xatolik yuz berdi (${res.status})`)
  }
}

async function raw(method: string, path: string, body?: unknown, retry = true): Promise<Response> {
  const headers: Record<string, string> = {}
  if (accessToken) headers.Authorization = `Bearer ${accessToken}`
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  let res: Response
  try {
    res = await fetch(`/api${path}`, {
      method,
      headers,
      credentials: 'same-origin',
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch {
    throw new ApiError(0, 'network', "Internet aloqasi yo'q")
  }
  if (res.status === 401 && retry && !path.startsWith('/auth/')) {
    const s = await refreshSession()
    if (s) return raw(method, path, body, false)
    onSessionLost()
  }
  if (!res.ok) throw await parseError(res)
  return res
}

export async function api<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await raw(method, path, body)
  return res.json() as Promise<T>
}

export const get = <T>(path: string) => api<T>('GET', path)
export const post = <T>(path: string, body?: unknown) => api<T>('POST', path, body ?? {})

/** Download an authenticated file (CSV export) via a blob link. */
export async function download(path: string, filename: string) {
  const res = await raw('GET', path)
  const blob = await res.blob()
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  URL.revokeObjectURL(url)
}

export function qs(params: Record<string, string | number | undefined | null>) {
  const p = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') p.set(k, String(v))
  const s = p.toString()
  return s ? `?${s}` : ''
}
