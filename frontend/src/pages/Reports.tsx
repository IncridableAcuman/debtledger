import { useState } from 'react'
import { Link } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { download, get, qs } from '../lib/api'
import { methodLabel, phone, plainDate, som, todayYmd } from '../lib/format'
import type { PaymentMethod } from '../lib/types'
import { Icon } from '../components/icons'
import { Alert, Balance, Button, Card, Empty, Field, Input, PageHeader, PageLoader, cx } from '../components/ui'

interface Summary {
  from: string
  to: string
  group: string
  rows: { period: string; debt: number; paid: number; debt_count: number; payment_count: number }[]
  total_debt: number
  total_paid: number
  by_method: { method: PaymentMethod; amount: number }[]
  top_debtors: { id: string; full_name: string; phone: string | null; balance: number }[]
}

const presets = [
  { label: 'Bugun', from: 0, group: 'day' },
  { label: '7 kun', from: -6, group: 'day' },
  { label: '30 kun', from: -29, group: 'day' },
  { label: '12 hafta', from: -83, group: 'week' },
  { label: '12 oy', from: -364, group: 'month' },
] as const

const monthNames = ['yan', 'fev', 'mar', 'apr', 'may', 'iyn', 'iyl', 'avg', 'sen', 'okt', 'noy', 'dek']

function periodLabel(p: string, group: string) {
  if (group === 'month') {
    const [y, m] = p.split('-')
    return `${monthNames[Number(m) - 1]} ${y}`
  }
  return group === 'week' ? `${plainDate(p)} haftasi` : plainDate(p)
}

export function ReportsPage() {
  const [from, setFrom] = useState(todayYmd(-29))
  const [to, setTo] = useState(todayYmd())
  const [group, setGroup] = useState('day')
  const [preset, setPreset] = useState('30 kun')
  const [exporting, setExporting] = useState('')

  const q = useQuery({
    queryKey: ['reports', from, to, group],
    queryFn: () => get<Summary>(`/reports/summary${qs({ from, to, group })}`),
  })

  const exportFile = async (kind: 'transactions' | 'customers') => {
    setExporting(kind)
    try {
      if (kind === 'transactions') await download(`/reports/export/transactions.csv${qs({ from, to })}`, `operatsiyalar_${from}_${to}.csv`)
      else await download('/reports/export/customers.csv', 'xaridorlar.csv')
    } finally {
      setExporting('')
    }
  }

  const max = Math.max(1, ...(q.data?.rows.flatMap((r) => [r.debt, r.paid]) ?? [1]))

  return (
    <>
      <PageHeader title="Hisobotlar" subtitle="Kunlik, haftalik va oylik ko'rsatkichlar" />
      <Card className="mb-6 flex flex-wrap items-end gap-3 p-4">
        <div className="flex flex-wrap gap-2">
          {presets.map((p) => (
            <button
              key={p.label}
              onClick={() => {
                setFrom(todayYmd(p.from))
                setTo(todayYmd())
                setGroup(p.group)
                setPreset(p.label)
              }}
              className={cx('rounded-lg px-3 py-2 text-sm font-medium', preset === p.label ? 'bg-brand-700 text-white' : 'bg-slate-100 text-slate-600 hover:bg-slate-200')}
            >
              {p.label}
            </button>
          ))}
        </div>
        <Field label="Dan" className="w-40">
          <Input type="date" value={from} max={to} onChange={(e) => { setFrom(e.target.value); setPreset('') }} />
        </Field>
        <Field label="Gacha" className="w-40">
          <Input type="date" value={to} min={from} onChange={(e) => { setTo(e.target.value); setPreset('') }} />
        </Field>
      </Card>

      {q.isLoading && <PageLoader />}
      {q.error && <Alert>{q.error.message}</Alert>}
      {q.data && (
        <div className="grid gap-6 lg:grid-cols-3">
          <div className="space-y-6 lg:col-span-2">
            <div className="grid grid-cols-3 gap-3">
              <Card className="p-4">
                <p className="text-sm text-slate-500">Berilgan qarz</p>
                <p className="tabular mt-1 text-lg font-semibold text-debt sm:text-xl">{som(q.data.total_debt)}</p>
              </Card>
              <Card className="p-4">
                <p className="text-sm text-slate-500">Qaytarilgan</p>
                <p className="tabular mt-1 text-lg font-semibold text-paid sm:text-xl">{som(q.data.total_paid)}</p>
              </Card>
              <Card className="p-4">
                <p className="text-sm text-slate-500">Farq</p>
                <p className="tabular mt-1 text-lg font-semibold sm:text-xl">{som(q.data.total_debt - q.data.total_paid)}</p>
              </Card>
            </div>

            <Card>
              <div className="flex items-center justify-between border-b border-slate-100 px-4 py-3">
                <h2 className="font-semibold">Davr bo'yicha</h2>
                <div className="flex gap-3 text-xs text-slate-500">
                  <span className="flex items-center gap-1.5"><span className="size-2.5 rounded-sm bg-debt" /> Qarz</span>
                  <span className="flex items-center gap-1.5"><span className="size-2.5 rounded-sm bg-paid" /> To'lov</span>
                </div>
              </div>
              {q.data.rows.length === 0 ? (
                <Empty title="Bu davrda operatsiya yo'q" />
              ) : (
                <ul className="divide-y divide-slate-100">
                  {q.data.rows.map((r) => (
                    <li key={r.period} className="grid grid-cols-12 items-center gap-3 px-4 py-2.5 text-sm">
                      <span className="col-span-3 text-slate-600">{periodLabel(r.period, q.data.group)}</span>
                      <div className="col-span-5 space-y-1">
                        <div className="h-2 rounded-full bg-debt" style={{ width: `${(r.debt / max) * 100}%`, minWidth: r.debt ? 4 : 0 }} title={som(r.debt)} />
                        <div className="h-2 rounded-full bg-paid" style={{ width: `${(r.paid / max) * 100}%`, minWidth: r.paid ? 4 : 0 }} title={som(r.paid)} />
                      </div>
                      <span className="tabular col-span-2 text-right text-debt">{som(r.debt, false)}</span>
                      <span className="tabular col-span-2 text-right text-paid">{som(r.paid, false)}</span>
                    </li>
                  ))}
                </ul>
              )}
            </Card>
          </div>

          <div className="space-y-6">
            <Card className="p-5" >
              <h2 id="export" className="font-semibold">Eksport (Excel)</h2>
              <p className="mt-1 text-xs text-slate-500">CSV fayl — Excel va Google Sheets'da ochiladi.</p>
              <div className="mt-4 space-y-2">
                <Button variant="secondary" className="w-full" loading={exporting === 'transactions'} onClick={() => exportFile('transactions')}>
                  <Icon name="download" className="size-4" /> Operatsiyalar (tanlangan davr)
                </Button>
                <Button variant="secondary" className="w-full" loading={exporting === 'customers'} onClick={() => exportFile('customers')}>
                  <Icon name="download" className="size-4" /> Xaridorlar va qarzlar
                </Button>
              </div>
            </Card>

            <Card className="p-5">
              <h2 className="font-semibold">To'lov turlari</h2>
              {q.data.by_method.length === 0 ? (
                <p className="mt-3 text-sm text-slate-500">To'lovlar yo'q</p>
              ) : (
                <ul className="mt-3 space-y-2 text-sm">
                  {q.data.by_method.map((m) => (
                    <li key={m.method} className="flex justify-between">
                      <span className="text-slate-600">{methodLabel[m.method]}</span>
                      <span className="tabular font-medium">{som(m.amount)}</span>
                    </li>
                  ))}
                </ul>
              )}
            </Card>

            <Card>
              <h2 className="border-b border-slate-100 px-4 py-3 font-semibold">Eng katta qarzdorlar</h2>
              {q.data.top_debtors.length === 0 ? (
                <p className="p-4 text-sm text-slate-500">Qarzdorlar yo'q</p>
              ) : (
                <ul className="divide-y divide-slate-100">
                  {q.data.top_debtors.map((d) => (
                    <li key={d.id}>
                      <Link to={`/customers/${d.id}`} className="flex items-center justify-between gap-2 px-4 py-2.5 hover:bg-slate-50">
                        <span className="min-w-0">
                          <span className="block truncate text-sm font-medium">{d.full_name}</span>
                          <span className="block text-xs text-slate-500">{phone(d.phone)}</span>
                        </span>
                        <Balance value={d.balance} className="text-sm" />
                      </Link>
                    </li>
                  ))}
                </ul>
              )}
            </Card>
          </div>
        </div>
      )}
    </>
  )
}
