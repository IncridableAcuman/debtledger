import { useQuery } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { get } from '../lib/api'
import { dateTime, methodLabel, som } from '../lib/format'
import type { PaymentMethod } from '../lib/types'
import { Alert, Card, Empty, PageHeader, PageLoader } from '../components/ui'

interface AuditRow {
  id: string
  user_name: string | null
  action: string
  entity: string
  entity_id: string | null
  details: Record<string, unknown>
  created_at: string
}

const labels: Record<string, string> = {
  'shop.register': "Do'kon ro'yxatdan o'tdi",
  'shop.update': "Do'kon ma'lumotlari o'zgartirildi",
  'customer.create': "Xaridor qo'shildi",
  'customer.update': 'Xaridor tahrirlandi',
  'customer.archive': 'Xaridor arxivlandi',
  'customer.restore': 'Xaridor arxivdan chiqarildi',
  'customer.share_token_rotate': 'Xaridor havolasi yangilandi',
  'transaction.debt': 'Qarz yozildi',
  'transaction.payment': "To'lov qabul qilindi",
  'transaction.reverse': 'Operatsiya bekor qilindi',
  'staff.create': "Sotuvchi qo'shildi",
  'staff.deactivate': "Sotuvchi o'chirildi",
  'staff.password_reset': 'Sotuvchi paroli tiklandi',
  'user.password_change': "Parol o'zgartirildi",
  'admin.shop_update': "Administrator do'konni o'zgartirdi",
  'shop.telegram_settings': "Telegram sozlamalari o'zgartirildi",
  'customer.telegram_link': "Xaridor Telegram'ga ulandi",
  'customer.telegram_unlink': "Xaridor Telegram'dan uzildi",
  'customer.telegram_remind': 'Telegram eslatma yuborildi',
  'user.telegram_link': "Telegram hisobi ulandi",
  'user.telegram_unlink': "Telegram hisobi uzildi",
}

function describe(r: AuditRow) {
  const d = r.details
  const parts: string[] = []
  if (typeof d.full_name === 'string') parts.push(d.full_name)
  if (typeof d.name === 'string') parts.push(d.name)
  if (typeof d.amount === 'number') parts.push(som(d.amount))
  if (typeof d.method === 'string') parts.push(methodLabel[d.method as PaymentMethod] ?? d.method)
  if (typeof d.items === 'number' && d.items > 0) parts.push(`${d.items} ta mahsulot`)
  if (typeof d.reason === 'string') parts.push(`sabab: ${d.reason}`)
  return parts.join(' · ')
}

export function AuditPage() {
  const q = useQuery({ queryKey: ['audit'], queryFn: () => get<AuditRow[]>('/audit-logs?limit=300') })
  return (
    <>
      <PageHeader title="Audit jurnali" subtitle="Kim, qachon va qanday amal bajargani (oxirgi 300 ta)" />
      {q.isLoading && <PageLoader />}
      {q.error && <Alert>{q.error.message}</Alert>}
      {q.data && (
        <Card>
          {q.data.length === 0 ? (
            <Empty title="Yozuvlar yo'q" />
          ) : (
            <ul className="divide-y divide-slate-100">
              {q.data.map((r) => {
                const customerId = typeof r.details.customer_id === 'string' ? r.details.customer_id : r.entity === 'customer' ? r.entity_id : null
                return (
                  <li key={r.id} className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5 px-4 py-2.5 text-sm">
                    <span className="tabular w-32 shrink-0 text-xs text-slate-500">{dateTime(r.created_at)}</span>
                    <span className="font-medium">{r.user_name ?? '—'}</span>
                    <span className="text-slate-700">{labels[r.action] ?? r.action}</span>
                    <span className="text-slate-500">{describe(r)}</span>
                    {customerId && (
                      <Link to={`/customers/${customerId}`} className="text-xs text-brand-700 hover:underline">
                        xaridor →
                      </Link>
                    )}
                  </li>
                )
              })}
            </ul>
          )}
        </Card>
      )}
    </>
  )
}
