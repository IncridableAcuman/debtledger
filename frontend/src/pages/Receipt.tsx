import { Link, useParams } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { get } from '../lib/api'
import { useAuth } from '../lib/auth'
import { dateTime, methodLabel, phone, qty, som } from '../lib/format'
import type { Transaction } from '../lib/types'
import { Icon } from '../components/icons'
import { Alert, Button, PageLoader } from '../components/ui'

/** Printable electronic receipt (58/80 mm thermal printers or "Save as PDF"). */
export function ReceiptPage() {
  const { id = '' } = useParams()
  const { session } = useAuth()
  const q = useQuery({ queryKey: ['tx', id], queryFn: () => get<Transaction>(`/transactions/${id}`) })
  if (q.isLoading) return <PageLoader />
  if (q.error) return <Alert>{q.error.message}</Alert>
  const t = q.data!
  const before = t.balance_after - t.delta

  return (
    <div className="mx-auto max-w-sm">
      <div className="no-print mb-4 flex justify-between">
        <Link to={`/customers/${t.customer_id}`} className="inline-flex items-center gap-1.5 text-sm text-slate-500 hover:text-slate-800">
          <Icon name="arrowLeft" className="size-4" /> Xaridor
        </Link>
        <Button size="sm" onClick={() => window.print()}>
          <Icon name="printer" className="size-4" /> Chop etish / PDF
        </Button>
      </div>
      <div className="print-area rounded-xl border border-slate-200 bg-white p-6 font-mono text-[13px] leading-relaxed shadow-sm">
        <div className="text-center">
          <div className="text-base font-bold">{session?.shop?.name}</div>
          {session?.shop?.address && <div>{session.shop.address}</div>}
          {session?.shop?.phone && <div>{phone(session.shop.phone)}</div>}
          <div className="my-3 border-t border-dashed border-slate-400" />
          <div className="font-bold">{t.kind === 'debt' ? 'QARZ CHEKI' : "TO'LOV CHEKI"}</div>
          <div>{dateTime(t.created_at)}</div>
          <div className="text-[11px] text-slate-500">№ {t.id.slice(0, 8).toUpperCase()}</div>
        </div>
        <div className="my-3 border-t border-dashed border-slate-400" />
        <div>Xaridor: {t.customer_name}</div>
        <div>Kassir: {t.created_by_name}</div>
        {t.items.length > 0 && (
          <>
            <div className="my-3 border-t border-dashed border-slate-400" />
            {t.items.map((i) => (
              <div key={i.id} className="mb-1">
                <div>{i.name}</div>
                <div className="flex justify-between">
                  <span>{qty(i.quantity)} {i.unit} × {som(i.unit_price, false)}</span>
                  <span>{som(i.total, false)}</span>
                </div>
              </div>
            ))}
          </>
        )}
        <div className="my-3 border-t border-dashed border-slate-400" />
        <div className="flex justify-between font-bold">
          <span>{t.kind === 'debt' ? 'QARZ:' : "TO'LANDI:"}</span>
          <span>{som(t.amount)}</span>
        </div>
        {t.payment_method && (
          <div className="flex justify-between">
            <span>To'lov turi:</span>
            <span>{methodLabel[t.payment_method]}</span>
          </div>
        )}
        <div className="flex justify-between">
          <span>Avvalgi qarz:</span>
          <span>{som(before, false)}</span>
        </div>
        <div className="flex justify-between font-bold">
          <span>Joriy qarz:</span>
          <span>{som(t.balance_after, false)}</span>
        </div>
        {t.reversed && <div className="mt-2 text-center font-bold text-debt">*** BEKOR QILINGAN ***</div>}
        <div className="my-3 border-t border-dashed border-slate-400" />
        <div className="text-center text-[11px] text-slate-500">QarzDaftar · elektron chek</div>
      </div>
    </div>
  )
}
