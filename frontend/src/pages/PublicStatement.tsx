import { useParams } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { get } from '../lib/api'
import { dateTime, kindLabel, methodLabel, phone, plainDate, qty, signedSom, som } from '../lib/format'
import type { PaymentMethod, TxKind } from '../lib/types'
import { Alert, Badge, Card, PageLoader, cx } from '../components/ui'

interface Statement {
  shop_name: string
  shop_phone: string | null
  customer_name: string
  balance: number
  entries: {
    kind: TxKind
    amount: number
    delta: number
    balance_after: number
    payment_method: PaymentMethod | null
    due_date: string | null
    reversed: boolean
    created_at: string
    items: { name: string; quantity: string; unit: string | null; unit_price: number; total: number }[]
  }[]
}

/** Read-only statement the shop shares with a customer (no login). */
export function PublicStatementPage() {
  const { token = '' } = useParams()
  const q = useQuery({ queryKey: ['public', token], queryFn: () => get<Statement>(`/public/statement/${token}`), retry: false })

  return (
    <div className="mx-auto min-h-screen max-w-2xl px-4 py-8">
      <div className="mb-6 flex items-center gap-2 text-sm text-slate-500">
        <img src="/favicon.svg" alt="" className="size-6" /> QarzDaftar · hisob varag'i
      </div>
      {q.isLoading && <PageLoader />}
      {q.error && <Alert>Havola noto'g'ri yoki eskirgan. Do'kondan yangi havola so'rang.</Alert>}
      {q.data && (
        <>
          <Card className="p-6">
            <p className="text-sm text-slate-500">{q.data.shop_name}{q.data.shop_phone && ` · ${phone(q.data.shop_phone)}`}</p>
            <h1 className="mt-1 text-2xl font-semibold">{q.data.customer_name}</h1>
            <div className="mt-5 rounded-xl bg-slate-50 p-4">
              <p className="text-sm text-slate-500">{q.data.balance > 0 ? 'Sizning qarzingiz' : q.data.balance < 0 ? "Ortiqcha to'lov" : 'Qarzingiz yo\'q'}</p>
              <p className={cx('tabular text-3xl font-semibold', q.data.balance > 0 ? 'text-debt' : 'text-paid')}>{som(Math.abs(q.data.balance))}</p>
            </div>
          </Card>
          <Card className="mt-6">
            <h2 className="border-b border-slate-100 px-4 py-3 font-semibold">Operatsiyalar tarixi</h2>
            <ul className="divide-y divide-slate-100">
              {q.data.entries.map((e, i) => (
                <li key={i} className={cx('px-4 py-3', e.reversed && 'opacity-60')}>
                  <div className="flex items-start justify-between gap-3">
                    <div>
                      <div className="flex flex-wrap items-center gap-2 text-sm font-medium">
                        {kindLabel[e.kind]}
                        {e.reversed && <Badge>Bekor qilingan</Badge>}
                        {e.payment_method && <Badge tone="green">{methodLabel[e.payment_method]}</Badge>}
                        {e.due_date && !e.reversed && <Badge tone="amber">Muddat: {plainDate(e.due_date)}</Badge>}
                      </div>
                      <div className="text-xs text-slate-500">{dateTime(e.created_at)}</div>
                    </div>
                    <div className="text-right">
                      <div className={cx('tabular text-sm font-semibold', e.delta > 0 ? 'text-debt' : 'text-paid', e.reversed && 'line-through')}>{signedSom(e.delta)}</div>
                      <div className="tabular text-xs text-slate-500">Qoldiq: {som(e.balance_after, false)}</div>
                    </div>
                  </div>
                  {e.items.length > 0 && (
                    <ul className="mt-2 space-y-0.5 rounded-lg bg-slate-50 p-2 text-xs text-slate-600">
                      {e.items.map((it, j) => (
                        <li key={j} className="flex justify-between gap-2">
                          <span>{it.name} — {qty(it.quantity)} {it.unit} × {som(it.unit_price, false)}</span>
                          <span className="tabular">{som(it.total, false)}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              ))}
            </ul>
          </Card>
        </>
      )}
    </div>
  )
}
