import { useEffect, useMemo, useState, type FormEvent } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { qty as fmtQty, som, todayYmd } from '../lib/format'
import { newClientId, submitOrQueue } from '../lib/offline'
import type { Customer } from '../lib/types'
import { CustomerFormModal } from '../components/CustomerForm'
import { CustomerPicker, useAllCustomers } from '../components/CustomerPicker'
import { Icon } from '../components/icons'
import { Alert, Button, Card, Field, Input, MoneyInput, PageHeader, Select, Textarea, cx } from '../components/ui'

interface Row {
  key: string
  name: string
  quantity: string
  unit: string
  unit_price: number
}

const UNITS = ['dona', 'kg', 'g', 'l', 'm', 'quti', 'qop', 'pachka']
const emptyRow = (): Row => ({ key: crypto.randomUUID(), name: '', quantity: '1', unit: 'dona', unit_price: 0 })

function lineTotal(r: Row) {
  const q = parseFloat(r.quantity.replace(',', '.'))
  return Number.isFinite(q) && q > 0 ? Math.round(q * r.unit_price) : 0
}

export function usePreselectedCustomer() {
  const [params] = useSearchParams()
  const { customers } = useAllCustomers()
  const [customer, setCustomer] = useState<Customer | null>(null)
  const wanted = params.get('customer')
  useEffect(() => {
    if (wanted && !customer) {
      const found = customers.find((c) => c.id === wanted)
      if (found) setCustomer(found)
    }
  }, [wanted, customers, customer])
  return [customer, setCustomer] as const
}

type Done = { customer: Customer; amount: number; txId?: string; queued: boolean }

export function NewDebtPage() {
  const qc = useQueryClient()
  const [customer, setCustomer] = usePreselectedCustomer()
  const [mode, setMode] = useState<'amount' | 'items'>('amount')
  const [amount, setAmount] = useState(0)
  const [rows, setRows] = useState<Row[]>([emptyRow()])
  const [note, setNote] = useState('')
  const [dueDate, setDueDate] = useState('')
  const [clientId, setClientId] = useState(newClientId)
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const [done, setDone] = useState<Done | null>(null)
  const [adding, setAdding] = useState(false)

  const itemsTotal = useMemo(() => rows.reduce((s, r) => s + lineTotal(r), 0), [rows])
  const total = mode === 'amount' ? amount : itemsTotal
  const updateRow = (key: string, patch: Partial<Row>) => setRows((rs) => rs.map((r) => (r.key === key ? { ...r, ...patch } : r)))

  const reset = () => {
    setAmount(0)
    setRows([emptyRow()])
    setNote('')
    setDueDate('')
    setClientId(newClientId())
    setDone(null)
    setError('')
  }

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!customer) return setError('Xaridorni tanlang')
    setError('')
    const body: Record<string, unknown> = { customer_id: customer.id, note: note || null, due_date: dueDate || null, client_id: clientId }
    if (mode === 'amount') {
      if (amount <= 0) return setError('Summani kiriting')
      body.amount = amount
    } else {
      const items = rows.filter((r) => r.name.trim())
      if (items.length === 0) return setError("Kamida bitta mahsulot qo'shing")
      if (items.some((r) => lineTotal(r) <= 0 && r.unit_price > 0)) return setError("Miqdorni to'g'ri kiriting")
      body.items = items.map((r) => ({ name: r.name.trim(), quantity: r.quantity.replace(',', '.'), unit: r.unit, unit_price: r.unit_price }))
      body.amount = itemsTotal
      if (itemsTotal <= 0) return setError('Jami summa noldan katta bo\'lishi kerak')
    }
    setSaving(true)
    try {
      const res = await submitOrQueue('debt', body, { customer_name: customer.full_name, amount: total })
      qc.invalidateQueries()
      setDone({ customer, amount: total, queued: res.queued, txId: res.queued ? undefined : res.tx.id })
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Xatolik')
    } finally {
      setSaving(false)
    }
  }

  if (done) {
    return (
      <Card className="mx-auto max-w-md p-8 text-center">
        <div className={cx('mx-auto flex size-14 items-center justify-center rounded-full', done.queued ? 'bg-amber-50 text-amber-600' : 'bg-emerald-50 text-paid')}>
          <Icon name={done.queued ? 'cloudOff' : 'check'} className="size-7" />
        </div>
        <h2 className="mt-4 text-xl font-semibold">{done.queued ? 'Qurilmada saqlandi' : 'Qarz yozildi'}</h2>
        <p className="mt-2 text-slate-600">
          {done.customer.full_name} hisobiga <b className="text-debt">{som(done.amount)}</b> qarz{' '}
          {done.queued ? "qo'shiladi. Internet qaytganda avtomatik yuboriladi." : "qo'shildi."}
        </p>
        <div className="mt-6 flex flex-wrap justify-center gap-2">
          {done.txId && (
            <Link to={`/receipt/${done.txId}`}>
              <Button variant="secondary">
                <Icon name="printer" className="size-4" /> Chek
              </Button>
            </Link>
          )}
          <Link to={`/customers/${done.customer.id}`}>
            <Button variant="secondary">Xaridor profili</Button>
          </Link>
          <Button onClick={reset}>Yana qarz yozish</Button>
        </div>
      </Card>
    )
  }

  return (
    <>
      <PageHeader title="Qarz yozish" subtitle="Xaridorni tanlang va summani yoki mahsulotlarni kiriting" />
      <form onSubmit={submit} className="grid gap-6 lg:grid-cols-3">
        <div className="space-y-6 lg:col-span-2">
          <Card className="p-5">
            <div className="mb-1.5 flex items-center justify-between">
              <span className="text-sm font-medium text-slate-700">Xaridor</span>
              <button type="button" onClick={() => setAdding(true)} className="text-sm font-medium text-brand-700 hover:underline">
                + Yangi xaridor
              </button>
            </div>
            <CustomerPicker value={customer} onChange={setCustomer} autoFocus={!customer} />
          </Card>

          <Card className="p-5">
            <div className="mb-4 inline-flex rounded-lg bg-slate-100 p-1">
              {(['amount', 'items'] as const).map((m) => (
                <button
                  type="button"
                  key={m}
                  onClick={() => setMode(m)}
                  className={cx('rounded-md px-4 py-1.5 text-sm font-medium', mode === m ? 'bg-white shadow-sm' : 'text-slate-600')}
                >
                  {m === 'amount' ? 'Umumiy summa' : 'Mahsulotlar bilan'}
                </button>
              ))}
            </div>

            {mode === 'amount' ? (
              <Field label="Qarz summasi">
                <MoneyInput value={amount} onChange={setAmount} placeholder="50 000" className="h-12 text-lg" />
              </Field>
            ) : (
              <div className="space-y-3">
                <div className="hidden grid-cols-12 gap-2 text-xs font-medium text-slate-500 sm:grid">
                  <span className="col-span-4">Mahsulot</span>
                  <span className="col-span-2">Miqdor</span>
                  <span className="col-span-2">Birlik</span>
                  <span className="col-span-2">Narx</span>
                  <span className="col-span-2 text-right">Jami</span>
                </div>
                {rows.map((r, i) => (
                  <div key={r.key} className="grid grid-cols-12 items-center gap-2 rounded-lg border border-slate-200 p-2 sm:border-0 sm:p-0">
                    <Input className="col-span-12 sm:col-span-4" placeholder={`Mahsulot ${i + 1}`} value={r.name} onChange={(e) => updateRow(r.key, { name: e.target.value })} />
                    <Input className="col-span-3 sm:col-span-2" inputMode="decimal" value={r.quantity} onChange={(e) => updateRow(r.key, { quantity: e.target.value.replace(/[^\d.,]/g, '') })} />
                    <Select className="col-span-3 sm:col-span-2" value={r.unit} onChange={(e) => updateRow(r.key, { unit: e.target.value })}>
                      {UNITS.map((u) => (
                        <option key={u}>{u}</option>
                      ))}
                    </Select>
                    <div className="col-span-6 sm:col-span-2">
                      <Input inputMode="numeric" placeholder="Narx" className="tabular" value={r.unit_price ? som(r.unit_price, false) : ''} onChange={(e) => updateRow(r.key, { unit_price: parseInt(e.target.value.replace(/\D/g, ''), 10) || 0 })} />
                    </div>
                    <div className="col-span-12 flex items-center justify-between gap-2 sm:col-span-2 sm:justify-end">
                      <span className="tabular text-sm font-medium">{som(lineTotal(r), false)}</span>
                      {rows.length > 1 && (
                        <button type="button" onClick={() => setRows((rs) => rs.filter((x) => x.key !== r.key))} className="rounded p-1 text-slate-400 hover:bg-red-50 hover:text-debt" aria-label="O'chirish">
                          <Icon name="x" className="size-4" />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
                <Button type="button" variant="secondary" size="sm" onClick={() => setRows((rs) => [...rs, emptyRow()])}>
                  <Icon name="plus" className="size-4" /> Mahsulot qo'shish
                </Button>
              </div>
            )}
          </Card>

          <Card className="space-y-4 p-5">
            <Field label="To'lash muddati" hint="Ixtiyoriy. Muddat o'tsa, xaridor «muddati o'tgan» ro'yxatiga tushadi">
              <div className="flex flex-wrap gap-2">
                <div className="w-44">
                  <Input type="date" min={todayYmd()} value={dueDate} onChange={(e) => setDueDate(e.target.value)} />
                </div>
                {[
                  ['1 hafta', 7],
                  ['2 hafta', 14],
                  ['1 oy', 30],
                ].map(([label, d]) => (
                  <Button type="button" key={label} size="sm" variant="secondary" className="h-10" onClick={() => setDueDate(todayYmd(d as number))}>
                    {label}
                  </Button>
                ))}
              </div>
            </Field>
            <Field label="Izoh">
              <Textarea rows={2} value={note} onChange={(e) => setNote(e.target.value)} placeholder="Ixtiyoriy" />
            </Field>
          </Card>
        </div>

        <div>
          <Card className="sticky top-20 p-5">
            <h3 className="font-semibold">Xulosa</h3>
            <dl className="mt-4 space-y-2 text-sm">
              <div className="flex justify-between">
                <dt className="text-slate-500">Xaridor</dt>
                <dd className="max-w-[60%] truncate font-medium">{customer?.full_name ?? '—'}</dd>
              </div>
              {mode === 'items' && (
                <div className="flex justify-between">
                  <dt className="text-slate-500">Mahsulotlar</dt>
                  <dd>{rows.filter((r) => r.name.trim()).length} ta</dd>
                </div>
              )}
              <div className="flex justify-between">
                <dt className="text-slate-500">Avvalgi qarz</dt>
                <dd className="tabular">{customer ? som(customer.balance) : '—'}</dd>
              </div>
              <div className="flex justify-between border-t border-slate-100 pt-2 text-base">
                <dt className="font-medium">Qarz summasi</dt>
                <dd className="tabular font-semibold text-debt">+{som(total)}</dd>
              </div>
              {customer && (
                <div className="flex justify-between">
                  <dt className="text-slate-500">Yangi qarz</dt>
                  <dd className="tabular font-semibold">{som(customer.balance + total)}</dd>
                </div>
              )}
            </dl>
            {error && (
              <div className="mt-4">
                <Alert>{error}</Alert>
              </div>
            )}
            <Button type="submit" variant="danger" size="lg" className="mt-5 w-full" loading={saving} disabled={!customer || total <= 0}>
              Qarzni yozish
            </Button>
            {mode === 'items' && rows.some((r) => r.name && fmtQty(r.quantity || '0') === '0') && (
              <p className="mt-2 text-xs text-amber-700">Ba'zi mahsulotlarda miqdor 0</p>
            )}
          </Card>
        </div>
      </form>
      <CustomerFormModal open={adding} onClose={() => setAdding(false)} onSaved={(c) => setCustomer(c)} />
    </>
  )
}
