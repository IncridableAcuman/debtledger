import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { dateTime, som } from '../lib/format'
import { discard, flush, useOnline, useQueue } from '../lib/offline'
import { Alert, Badge, Button, Card, Empty, PageHeader } from '../components/ui'

export function SyncPage() {
  const queue = useQueue()
  const online = useOnline()
  const qc = useQueryClient()
  const [busy, setBusy] = useState(false)

  const sync = async () => {
    setBusy(true)
    if ((await flush()) > 0) qc.invalidateQueries()
    setBusy(false)
  }

  return (
    <>
      <PageHeader
        title="Sinxronlash"
        subtitle="Internet yo'qligida kiritilgan operatsiyalar"
        actions={<Button onClick={sync} loading={busy} disabled={!online || queue.length === 0}>Hozir yuborish</Button>}
      />
      {!online && <div className="mb-4"><Alert tone="amber">Internet aloqasi yo'q. Aloqa tiklanganda operatsiyalar avtomatik yuboriladi.</Alert></div>}
      <Card>
        {queue.length === 0 ? (
          <Empty title="Hamma narsa yuborilgan" hint="Kutilayotgan operatsiyalar yo'q." />
        ) : (
          <ul className="divide-y divide-slate-100">
            {queue.map((op) => (
              <li key={op.client_id} className="flex flex-wrap items-center gap-3 px-4 py-3">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2 text-sm font-medium">
                    {op.customer_name}
                    <Badge tone={op.kind === 'debt' ? 'red' : 'green'}>{op.kind === 'debt' ? 'Qarz' : "To'lov"}</Badge>
                    {op.error ? <Badge tone="red">Rad etildi</Badge> : <Badge tone="amber">Kutilmoqda</Badge>}
                  </div>
                  <div className="text-xs text-slate-500">{dateTime(op.queued_at)}</div>
                  {op.error && <div className="mt-1 text-xs text-debt">{op.error}</div>}
                </div>
                <span className="tabular font-semibold">{som(op.amount)}</span>
                {op.error && (
                  <Button size="sm" variant="ghost" className="text-debt" onClick={() => confirm("Bu operatsiyani o'chirasizmi?") && discard(op.client_id)}>
                    Olib tashlash
                  </Button>
                )}
              </li>
            ))}
          </ul>
        )}
      </Card>
    </>
  )
}
