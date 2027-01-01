import { useState } from 'react'
import { Link } from 'react-router-dom'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { post } from '../lib/api'
import { dateTime, kindLabel, methodLabel, plainDate, qty, signedSom, som } from '../lib/format'
import { useAuth } from '../lib/auth'
import type { Transaction } from '../lib/types'
import { Icon } from './icons'
import { Alert, Badge, Button, Field, Modal, Textarea, cx } from './ui'

export function TxList({ items, showCustomer = true, showBalance = false }: { items: Transaction[]; showCustomer?: boolean; showBalance?: boolean }) {
  return (
    <ul className="divide-y divide-slate-100">
      {items.map((t) => (
        <TxRow key={t.id} tx={t} showCustomer={showCustomer} showBalance={showBalance} />
      ))}
    </ul>
  )
}

function TxRow({ tx, showCustomer, showBalance }: { tx: Transaction; showCustomer: boolean; showBalance: boolean }) {
  const [open, setOpen] = useState(false)
  const [reversing, setReversing] = useState(false)
  const { isOwner } = useAuth()
  const tone = tx.kind === 'debt' ? 'text-debt' : tx.kind === 'payment' ? 'text-paid' : 'text-slate-500'
  const iconBg = tx.kind === 'debt' ? 'bg-red-50 text-debt' : tx.kind === 'payment' ? 'bg-emerald-50 text-paid' : 'bg-slate-100 text-slate-500'

  return (
    <li className={cx(tx.reversed && 'opacity-60')}>
      <button type="button" onClick={() => setOpen((o) => !o)} className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-slate-50">
        <span className={cx('flex size-9 shrink-0 items-center justify-center rounded-full', iconBg)}>
          <Icon name={tx.kind === 'debt' ? 'plus' : tx.kind === 'payment' ? 'minus' : 'undo'} className="size-4" />
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <span className="truncate text-sm font-medium">{showCustomer ? tx.customer_name : kindLabel[tx.kind]}</span>
            {tx.reversed && <Badge tone="slate">Bekor qilingan</Badge>}
            {tx.payment_method && <Badge tone="green">{methodLabel[tx.payment_method]}</Badge>}
            {tx.due_date && !tx.reversed && <Badge tone="amber">Muddat: {plainDate(tx.due_date)}</Badge>}
          </span>
          <span className="block truncate text-xs text-slate-500">
            {dateTime(tx.created_at)}
            {showCustomer && ` · ${kindLabel[tx.kind]}`}
            {tx.items.length > 0 && ` · ${tx.items.length} ta mahsulot`}
            {tx.note && ` · ${tx.note}`}
          </span>
        </span>
        <span className="text-right">
          <span className={cx('tabular block text-sm font-semibold', tone, tx.reversed && 'line-through')}>{signedSom(tx.delta)}</span>
          {showBalance && <span className="tabular block text-xs text-slate-500">Qoldiq: {som(tx.balance_after, false)}</span>}
        </span>
      </button>

      {open && (
        <div className="space-y-3 bg-slate-50/70 px-4 pb-4 pt-1 sm:pl-16">
          {tx.items.length > 0 && (
            <div className="overflow-x-auto rounded-lg border border-slate-200 bg-white">
              <table className="w-full text-sm">
                <thead className="bg-slate-50 text-left text-xs text-slate-500">
                  <tr>
                    <th className="px-3 py-2 font-medium">Mahsulot</th>
                    <th className="px-3 py-2 text-right font-medium">Miqdor</th>
                    <th className="px-3 py-2 text-right font-medium">Narx</th>
                    <th className="px-3 py-2 text-right font-medium">Jami</th>
                  </tr>
                </thead>
                <tbody className="tabular divide-y divide-slate-100">
                  {tx.items.map((i) => (
                    <tr key={i.id}>
                      <td className="px-3 py-1.5">{i.name}</td>
                      <td className="px-3 py-1.5 text-right">
                        {qty(i.quantity)} {i.unit}
                      </td>
                      <td className="px-3 py-1.5 text-right">{som(i.unit_price, false)}</td>
                      <td className="px-3 py-1.5 text-right font-medium">{som(i.total, false)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-slate-600">
            <span>Kiritdi: {tx.created_by_name}</span>
            <span>Keyingi qoldiq: {som(tx.balance_after)}</span>
            {tx.kind === 'reversal' && tx.note && <span>Sabab: {tx.note}</span>}
          </div>
          <div className="flex flex-wrap gap-2">
            {showCustomer && (
              <Link to={`/customers/${tx.customer_id}`}>
                <Button size="sm" variant="secondary">Xaridor profili</Button>
              </Link>
            )}
            {tx.kind !== 'reversal' && (
              <Link to={`/receipt/${tx.id}`}>
                <Button size="sm" variant="secondary">
                  <Icon name="printer" className="size-4" /> Chek
                </Button>
              </Link>
            )}
            {isOwner && tx.kind !== 'reversal' && !tx.reversed && (
              <Button size="sm" variant="ghost" className="text-debt" onClick={() => setReversing(true)}>
                <Icon name="undo" className="size-4" /> Bekor qilish
              </Button>
            )}
          </div>
        </div>
      )}
      <ReverseModal tx={tx} open={reversing} onClose={() => setReversing(false)} />
    </li>
  )
}

function ReverseModal({ tx, open, onClose }: { tx: Transaction; open: boolean; onClose: () => void }) {
  const [reason, setReason] = useState('')
  const qc = useQueryClient()
  const m = useMutation({
    mutationFn: () => post(`/transactions/${tx.id}/reverse`, { reason }),
    onSuccess: () => {
      qc.invalidateQueries()
      onClose()
    },
  })
  return (
    <Modal open={open} onClose={onClose} title="Operatsiyani bekor qilish">
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault()
          m.mutate()
        }}
      >
        <p className="text-sm text-slate-600">
          «{kindLabel[tx.kind]}» — <b>{som(tx.amount)}</b> ({tx.customer_name}). Operatsiya o'chirilmaydi: uning o'rniga teskari yozuv qo'shiladi va
          xaridor qarzi {tx.delta > 0 ? 'kamayadi' : 'oshadi'}.
        </p>
        <Field label="Sabab">
          <Textarea required rows={2} value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Masalan: summa xato kiritildi" />
        </Field>
        {m.error && <Alert>{m.error.message}</Alert>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="secondary" onClick={onClose}>
            Orqaga
          </Button>
          <Button type="submit" variant="danger" loading={m.isPending} disabled={!reason.trim()}>
            Bekor qilish
          </Button>
        </div>
      </form>
    </Modal>
  )
}
