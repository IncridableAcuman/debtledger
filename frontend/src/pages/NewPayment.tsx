import { useState, type FormEvent } from 'react'
import { Link } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { methodLabel, som } from '../lib/format'
import { newClientId, submitOrQueue } from '../lib/offline'
import type { Customer, PaymentMethod } from '../lib/types'
import { CustomerPicker } from '../components/CustomerPicker'
import { Icon } from '../components/icons'
import { Alert, Button, Card, Field, MoneyInput, PageHeader, Textarea, cx } from '../components/ui'
import { usePreselectedCustomer } from './NewDebt'

type Done = { customer: Customer; amount: number; remaining: number; txId?: string; queued: boolean }

export function NewPaymentPage() {
  const qc = useQueryClient()
  const [customer, setCustomer] = usePreselectedCustomer()
  const [amount, setAmount] = useState(0)
  const [method, setMethod] = useState<PaymentMethod>('cash')
  const [note, setNote] = useState('')
  const [clientId, setClientId] = useState(newClientId)
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const [done, setDone] = useState<Done | null>(null)

  const balance = customer?.balance ?? 0
  const remaining = balance - amount

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!customer) return setError('Xaridorni tanlang')
    if (amount <= 0) return setError('Summani kiriting')
    if (amount > balance) return setError(`To'lov qarzdan oshib ketdi (joriy qarz: ${som(balance)})`)
    setError('')
    setSaving(true)
    try {
      const res = await submitOrQueue(
        'payment',
        { customer_id: customer.id, amount, method, note: note || null, client_id: clientId },
        { customer_name: customer.full_name, amount },
      )
      qc.invalidateQueries()
      setDone({
        customer,
        amount,
        remaining: res.queued ? remaining : res.tx.balance_after,
        queued: res.queued,
        txId: res.queued ? undefined : res.tx.id,
      })
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Xatolik')
    } finally {
      setSaving(false)
    }
  }

  const reset = () => {
    setCustomer(null)
    setAmount(0)
    setNote('')
    setClientId(newClientId())
    setDone(null)
  }

  if (done) {
    return (
      <Card className="mx-auto max-w-md p-8 text-center">
        <div className={cx('mx-auto flex size-14 items-center justify-center rounded-full', done.queued ? 'bg-amber-50 text-amber-600' : 'bg-emerald-50 text-paid')}>
          <Icon name={done.queued ? 'cloudOff' : 'check'} className="size-7" />
        </div>
        <h2 className="mt-4 text-xl font-semibold">{done.queued ? 'Qurilmada saqlandi' : "To'lov qabul qilindi"}</h2>
        <p className="mt-2 text-slate-600">
          {done.customer.full_name}: <b className="text-paid">{som(done.amount)}</b>
        </p>
        <p className="mt-1 text-slate-600">
          Qolgan qarz: <b>{som(done.remaining)}</b>
        </p>
        {done.queued && <p className="mt-2 text-sm text-amber-700">Internet qaytganda avtomatik yuboriladi.</p>}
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
          <Button onClick={reset}>Yana to'lov</Button>
        </div>
      </Card>
    )
  }

  return (
    <>
      <PageHeader title="To'lov qabul qilish" subtitle="Qarzning hammasi yoki bir qismi to'lanishi mumkin" />
      <form onSubmit={submit} className="mx-auto max-w-xl space-y-6">
        <Card className="space-y-5 p-5">
          <Field label="Xaridor">
            <CustomerPicker value={customer} onChange={(c) => { setCustomer(c); setAmount(0) }} autoFocus={!customer} />
          </Field>
          {customer && customer.balance <= 0 && <Alert tone="amber">Bu xaridorning qarzi yo'q.</Alert>}

          <Field label="To'lov summasi">
            <MoneyInput value={amount} onChange={setAmount} placeholder="100 000" className="h-12 text-lg" disabled={!customer || balance <= 0} />
          </Field>
          {customer && balance > 0 && (
            <div className="flex flex-wrap gap-2">
              <Button type="button" size="sm" variant="secondary" onClick={() => setAmount(balance)}>
                To'liq: {som(balance, false)}
              </Button>
              {balance >= 20000 && (
                <Button type="button" size="sm" variant="secondary" onClick={() => setAmount(Math.round(balance / 2))}>
                  Yarmi
                </Button>
              )}
            </div>
          )}

          {/* A button group, not a form control: a <label> here would give the first button the whole group's text as its name. */}
          <div role="group" aria-labelledby="payment-method-label">
            <span id="payment-method-label" className="mb-1.5 block text-sm font-medium text-slate-700">To'lov turi</span>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              {(Object.keys(methodLabel) as PaymentMethod[]).map((m) => (
                <button
                  type="button"
                  key={m}
                  aria-pressed={method === m}
                  onClick={() => setMethod(m)}
                  className={cx(
                    'rounded-lg border px-3 py-2.5 text-sm font-medium',
                    method === m ? 'border-paid bg-emerald-50 text-emerald-800' : 'border-slate-300 text-slate-600 hover:bg-slate-50',
                  )}
                >
                  {methodLabel[m]}
                </button>
              ))}
            </div>
          </div>
          <Field label="Izoh">
            <Textarea rows={2} value={note} onChange={(e) => setNote(e.target.value)} placeholder="Ixtiyoriy" />
          </Field>
        </Card>

        {customer && balance > 0 && (
          <Card className="grid grid-cols-3 divide-x divide-slate-100 text-center">
            <div className="p-4">
              <p className="text-xs text-slate-500">Avvalgi qarz</p>
              <p className="tabular mt-1 font-semibold">{som(balance, false)}</p>
            </div>
            <div className="p-4">
              <p className="text-xs text-slate-500">To'lov</p>
              <p className="tabular mt-1 font-semibold text-paid">−{som(amount, false)}</p>
            </div>
            <div className="p-4">
              <p className="text-xs text-slate-500">Qolgan qarz</p>
              <p className={cx('tabular mt-1 font-semibold', remaining < 0 ? 'text-debt' : '')}>{som(remaining, false)}</p>
            </div>
          </Card>
        )}

        {error && <Alert>{error}</Alert>}
        <Button type="submit" variant="success" size="lg" className="w-full" loading={saving} disabled={!customer || amount <= 0 || amount > balance}>
          To'lovni qabul qilish
        </Button>
      </form>
    </>
  )
}
