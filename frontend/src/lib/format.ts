import type { PaymentMethod, TxKind } from './types'

const nf = new Intl.NumberFormat('uz-UZ', { maximumFractionDigits: 0 })

/** 12500000 -> "12 500 000 so'm" */
export function som(n: number, withUnit = true) {
  const s = nf.format(n).replace(/[\u00a0\u202f,]/g, ' ')
  return withUnit ? `${s} so'm` : s
}

export function signedSom(delta: number) {
  return `${delta > 0 ? '+' : delta < 0 ? '−' : ''}${som(Math.abs(delta), false)}`
}

const pad = (n: number) => String(n).padStart(2, '0')

export function date(iso: string) {
  const d = new Date(iso)
  return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`
}

export function dateTime(iso: string) {
  const d = new Date(iso)
  return `${date(iso)} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

/** "2027-01-05" (DATE from API) -> "05.01.2027" */
export function plainDate(ymd: string) {
  const [y, m, d] = ymd.split('-')
  return `${d}.${m}.${y}`
}

export function todayYmd(offsetDays = 0) {
  const d = new Date()
  d.setDate(d.getDate() + offsetDays)
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

export function phone(p: string | null | undefined) {
  if (!p) return ''
  const m = p.match(/^998(\d{2})(\d{3})(\d{2})(\d{2})$/)
  return m ? `+998 ${m[1]} ${m[2]} ${m[3]} ${m[4]}` : p
}

export const kindLabel: Record<TxKind, string> = {
  debt: 'Qarz yozildi',
  payment: "To'lov qilindi",
  reversal: 'Bekor qilindi',
}

export const methodLabel: Record<PaymentMethod, string> = {
  cash: 'Naqd pul',
  card: 'Plastik karta',
  transfer: "Bank o'tkazmasi",
  other: 'Boshqa',
}

export function qty(q: string | number) {
  const n = typeof q === 'number' ? q : parseFloat(q)
  return Number.isInteger(n) ? String(n) : String(Number(n.toFixed(3)))
}

/** Parse "12 500" / "12,500" typed by a user into an integer. */
export function parseAmount(s: string): number {
  const n = parseInt(s.replace(/[^\d]/g, ''), 10)
  return Number.isFinite(n) ? n : 0
}
