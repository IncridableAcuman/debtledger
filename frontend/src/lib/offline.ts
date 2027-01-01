// Offline support: debts/payments recorded without internet are queued in localStorage
// with a client-generated id (idempotency key) and replayed when the connection returns.
// The server deduplicates by client_id, so a replay after a lost response is safe.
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
  error?: string
}

const QUEUE_KEY = 'qd.offlineQueue'
const CUSTOMERS_KEY = 'qd.customersCache'
const listeners = new Set<() => void>()

let queue: QueuedOp[] = read()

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

export function subscribe(fn: () => void) {
  listeners.add(fn)
  return () => listeners.delete(fn)
}

export function useQueue() {
  return useSyncExternalStore(subscribe, () => queue)
}

export function discard(clientId: string) {
  write(queue.filter((op) => op.client_id !== clientId))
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
      write([
        ...queue,
        { client_id: withId.client_id, kind, body: withId, ...meta, queued_at: new Date().toISOString() },
      ])
      return { queued: true }
    }
    throw e
  }
}

let flushing = false

/** Replay queued operations in order. Stops at the first network failure. */
export async function flush(): Promise<number> {
  if (flushing || queue.length === 0) return 0
  flushing = true
  let sent = 0
  try {
    for (const op of [...queue]) {
      if (op.error) continue
      try {
        await post(`/transactions/${op.kind}`, op.body)
        write(queue.filter((q) => q.client_id !== op.client_id))
        sent++
      } catch (e) {
        if (e instanceof ApiError && e.status === 0) break
        // Rejected by the server (e.g. payment exceeds debt): keep it visible for the user.
        const msg = e instanceof Error ? e.message : 'Xatolik'
        write(queue.map((q) => (q.client_id === op.client_id ? { ...q, error: msg } : q)))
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
