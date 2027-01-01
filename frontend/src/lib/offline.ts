// Offline support: debts/payments recorded without internet are queued in localStorage
// with a client-generated id (idempotency key) and replayed when the connection returns.
// The server deduplicates by client_id, so a replay after a lost response is safe.
//
// Integrity rules:
// - The queue in localStorage is the source of truth. Every change re-reads it first, and other
//   tabs' changes arrive via the `storage` event, so two open tabs never overwrite each other.
// - Only a definitive server rejection (4xx other than 401/408/429) marks an operation as rejected.
//   Network errors, an expired session and server errors leave it queued for the next attempt.
// - Each operation remembers who queued it; it is only sent with that user's session.
import { useEffect, useState, useSyncExternalStore } from 'react'
import { ApiError, post } from './api'
import type { Customer, Transaction } from './types'

export type OpKind = 'debt' | 'payment'

export interface QueuedOp {
  client_id: string
  kind: OpKind
  body: Record<string, unknown>
  customer_name: string
  amount: number
  queued_at: string
  /** User who queued it (absent in queues written by older app versions). */
  user_id?: string
  error?: string
}

const QUEUE_KEY = 'qd.offlineQueue'
const CUSTOMERS_KEY = 'qd.customersCache'
const listeners = new Set<() => void>()

let queue: QueuedOp[] = read()
let currentUser: string | null = null

/** Called by the auth layer whenever the logged-in user changes. */
export function setQueueUser(userId: string | null) {
  currentUser = userId
}

function read(): QueuedOp[] {
  try {
    return JSON.parse(localStorage.getItem(QUEUE_KEY) || '[]')
  } catch {
    return []
  }
}

function write(next: QueuedOp[]) {
  queue = next
  localStorage.setItem(QUEUE_KEY, JSON.stringify(next))
  listeners.forEach((l) => l())
}

/** Apply a change to the latest stored queue (another tab may have changed it meanwhile). */
function update(fn: (current: QueuedOp[]) => QueuedOp[]) {
  write(fn(read()))
}

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key !== QUEUE_KEY) return
    queue = read()
    listeners.forEach((l) => l())
  })
}

/** Failures worth retrying later rather than showing as "rejected". */
function isTransient(e: unknown) {
  if (!(e instanceof ApiError)) return false
  return e.status === 0 || e.status === 401 || e.status === 408 || e.status === 429 || e.status >= 500
}

export function subscribe(fn: () => void) {
  listeners.add(fn)
  return () => listeners.delete(fn)
}

export function useQueue() {
  return useSyncExternalStore(subscribe, () => queue)
}

export function discard(clientId: string) {
  update((q) => q.filter((op) => op.client_id !== clientId))
}

export function newClientId() {
  return crypto.randomUUID()
}

export type SubmitResult = { queued: false; tx: Transaction } | { queued: true }

/** Try to send now; on a network failure, queue it for later. */
export async function submitOrQueue(
  kind: OpKind,
  body: Record<string, unknown>,
  meta: { customer_name: string; amount: number },
): Promise<SubmitResult> {
  const withId = { ...body, client_id: (body.client_id as string) ?? newClientId() }
  try {
    const tx = await post<Transaction>(`/transactions/${kind}`, withId)
    return { queued: false, tx }
  } catch (e) {
    if (e instanceof ApiError && e.status === 0) {
      const op: QueuedOp = {
        client_id: withId.client_id,
        kind,
        body: withId,
        ...meta,
        queued_at: new Date().toISOString(),
        user_id: currentUser ?? undefined,
      }
      update((q) => (q.some((x) => x.client_id === op.client_id) ? q : [...q, op]))
      return { queued: true }
    }
    throw e
  }
}

let flushing = false

/** Replay queued operations in order. Stops at the first transient failure. */
export async function flush(): Promise<number> {
  const pending = read().filter((op) => !op.error && (!op.user_id || op.user_id === currentUser))
  if (flushing || pending.length === 0) return 0
  flushing = true
  let sent = 0
  try {
    for (const op of pending) {
      // Another tab may have sent or discarded it already.
      if (!read().some((q) => q.client_id === op.client_id && !q.error)) continue
      try {
        await post(`/transactions/${op.kind}`, op.body)
        update((q) => q.filter((x) => x.client_id !== op.client_id))
        sent++
      } catch (e) {
        if (isTransient(e)) break
        // Rejected by the server (e.g. payment exceeds debt): keep it visible for the user.
        const msg = e instanceof Error ? e.message : 'Xatolik'
        update((q) => q.map((x) => (x.client_id === op.client_id ? { ...x, error: msg } : x)))
      }
    }
  } finally {
    flushing = false
  }
  return sent
}

export function useOnline() {
  const [online, setOnline] = useState(navigator.onLine)
  useEffect(() => {
    const on = () => setOnline(true)
    const off = () => setOnline(false)
    window.addEventListener('online', on)
    window.addEventListener('offline', off)
    return () => {
      window.removeEventListener('online', on)
      window.removeEventListener('offline', off)
    }
  }, [])
  return online
}

export function saveCustomersCache(list: Customer[]) {
  try {
    localStorage.setItem(CUSTOMERS_KEY, JSON.stringify(list))
  } catch {
    /* storage full: ignore */
  }
}

export function loadCustomersCache(): Customer[] {
  try {
    return JSON.parse(localStorage.getItem(CUSTOMERS_KEY) || '[]')
  } catch {
    return []
  }
}

/** On logout: drop cached customer data. The queue is kept (logout warns if it is not empty). */
export function clearOfflineData() {
  localStorage.removeItem(CUSTOMERS_KEY)
}
