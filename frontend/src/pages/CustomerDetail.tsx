import { useState } from 'react'
import { Link, useParams } from 'react-router-dom'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { get, post } from '../lib/api'
import { date, phone, plainDate, som } from '../lib/format'
import { useAuth } from '../lib/auth'
import type { CustomerDetail, Transaction } from '../lib/types'
import { CustomerFormModal } from '../components/CustomerForm'
import { CustomerTelegramCard } from '../components/TelegramCard'
import { Icon } from '../components/icons'
import { TxList } from '../components/TxList'
import { Alert, Badge, Balance, Button, Card, Empty, PageLoader } from '../components/ui'

export function CustomerDetailPage() {
  const { id = '' } = useParams()
  const { isOwner } = useAuth()
  const qc = useQueryClient()
  const [editing, setEditing] = useState(false)
  const [copied, setCopied] = useState(false)

  const c = useQuery({ queryKey: ['customer', id], queryFn: () => get<CustomerDetail>(`/customers/${id}`) })
  const h = useQuery({ queryKey: ['customer', id, 'history'], queryFn: () => get<Transaction[]>(`/customers/${id}/transactions`) })

  const archive = useMutation({
    mutationFn: (archived: boolean) => post<CustomerDetail>(`/customers/${id}/${archived ? 'archive' : 'restore'}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['customer'] }).then(() => qc.invalidateQueries({ queryKey: ['customers'] })),
  })
  const rotate = useMutation({
    mutationFn: () => post<CustomerDetail>(`/customers/${id}/share-token`),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['customer', id] }),
  })

  if (c.isLoading) return <PageLoader />
  if (c.error) return <Alert>{c.error.message}</Alert>
  if (!c.data) return null
  const cu = c.data
  const shareUrl = cu.share_token ? `${location.origin}/s/${cu.share_token}` : null

  const copyLink = async () => {
    if (!shareUrl) return
    const text = `${cu.full_name}, do'kondagi qarzingiz va to'lovlar tarixi: ${shareUrl}`
    if (navigator.share) {
      try {
        await navigator.share({ title: 'Qarz hisob varag\'i', text, url: shareUrl })
        return
      } catch {
        /* cancelled: fall back to copy */
      }
    }
    await navigator.clipboard.writeText(shareUrl)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  return (
    <>
      <Link to="/customers" className="no-print mb-4 inline-flex items-center gap-1.5 text-sm text-slate-500 hover:text-slate-800">
        <Icon name="arrowLeft" className="size-4" /> Xaridorlar
      </Link>

      <div className="grid gap-6 lg:grid-cols-3">
        <div className="space-y-4 lg:col-span-1">
          <Card className="p-5">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <h1 className="text-xl font-semibold">{cu.full_name}</h1>
                {cu.phone && (
                  <a href={`tel:+${cu.phone}`} className="mt-1 inline-flex items-center gap-1.5 text-sm text-brand-700 hover:underline">
                    <Icon name="phone" className="size-3.5" /> {phone(cu.phone)}
                  </a>
                )}
                {cu.address && <p className="mt-1 text-sm text-slate-500">{cu.address}</p>}
              </div>
              <button onClick={() => setEditing(true)} className="no-print rounded-md p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700" aria-label="Tahrirlash">
                <Icon name="edit" className="size-4" />
              </button>
            </div>
            <div className="mt-3 flex flex-wrap gap-2">
              {cu.archived && <Badge>Arxivlangan</Badge>}
              {cu.overdue && cu.balance > 0 && <Badge tone="red">Muddati o'tgan ({cu.oldest_due_date && plainDate(cu.oldest_due_date)})</Badge>}
            </div>
            {cu.note && <p className="mt-3 rounded-lg bg-slate-50 p-3 text-sm text-slate-600">{cu.note}</p>}

            <div className="mt-5 rounded-xl bg-slate-50 p-4">
              <p className="text-sm text-slate-500">{cu.balance < 0 ? "Ortiqcha to'lov" : 'Joriy qarz'}</p>
              <Balance value={cu.balance} className="text-3xl" />
              <div className="mt-3 grid grid-cols-2 gap-2 text-xs text-slate-500">
                <div>
                  Jami qarz: <span className="tabular font-medium text-slate-700">{som(cu.total_debt, false)}</span>
                </div>
                <div>
                  Jami to'lov: <span className="tabular font-medium text-slate-700">{som(cu.total_paid, false)}</span>
                </div>
              </div>
            </div>

            {!cu.archived && (
              <div className="no-print mt-4 grid grid-cols-2 gap-2">
                <Link to={`/debt/new?customer=${cu.id}`}>
                  <Button variant="danger" className="w-full">
                    <Icon name="plus" className="size-4" /> Qarz
                  </Button>
                </Link>
                <Link to={`/payment/new?customer=${cu.id}`}>
                  <Button variant="success" className="w-full" disabled={cu.balance <= 0}>
                    <Icon name="wallet" className="size-4" /> To'lov
                  </Button>
                </Link>
              </div>
            )}
          </Card>

          <CustomerTelegramCard customer={cu} />

          <Card className="no-print space-y-3 p-5">
            <h2 className="font-semibold">Hujjatlar va ulashish</h2>
            <Button variant="secondary" className="w-full" onClick={() => window.print()}>
              <Icon name="printer" className="size-4" /> PDF / chop etish
            </Button>
            {shareUrl && (
              <>
                <Button variant="secondary" className="w-full" onClick={copyLink}>
                  <Icon name="link" className="size-4" /> {copied ? 'Nusxalandi!' : 'Xaridorga havola yuborish'}
                </Button>
                <p className="text-xs text-slate-500">
                  Xaridor havola orqali o'z qarzi va to'lovlar tarixini ko'ra oladi (faqat ko'rish). Telegram yoki SMS orqali yuboring.
                </p>
                <button className="text-xs text-slate-500 underline hover:text-slate-800" onClick={() => confirm('Eski havola ishlamay qoladi. Davom etasizmi?') && rotate.mutate()}>
                  Havolani yangilash
                </button>
              </>
            )}
            {isOwner &&
              (cu.archived ? (
                <Button variant="ghost" className="w-full" onClick={() => archive.mutate(false)} loading={archive.isPending}>
                  Arxivdan chiqarish
                </Button>
              ) : (
                <Button
                  variant="ghost"
                  className="w-full text-slate-500"
                  disabled={cu.balance !== 0}
                  title={cu.balance !== 0 ? 'Avval qarzni yoping' : undefined}
                  onClick={() => confirm('Xaridorni arxivlaysizmi? Tarix saqlanib qoladi.') && archive.mutate(true)}
                  loading={archive.isPending}
                >
                  <Icon name="trash" className="size-4" /> Arxivlash
                </Button>
              ))}
            {archive.error && <Alert>{archive.error.message}</Alert>}
            <p className="text-xs text-slate-400">Qo'shilgan: {date(cu.created_at)}</p>
          </Card>
        </div>

        <Card className="print-area lg:col-span-2">
          <div className="border-b border-slate-100 px-4 py-3">
            <h2 className="font-semibold">Operatsiyalar tarixi</h2>
            <p className="hidden text-sm print:block">
              {cu.full_name} · {phone(cu.phone)} · Joriy qarz: {som(cu.balance)} · {date(new Date().toISOString())}
            </p>
          </div>
          {h.isLoading && <PageLoader />}
          {h.data && h.data.length === 0 && <Empty title="Hali operatsiya yo'q" hint="Qarz yozilganda yoki to'lov qilinganda shu yerda ko'rinadi." />}
          {h.data && h.data.length > 0 && <TxList items={h.data} showCustomer={false} showBalance />}
        </Card>
      </div>

      {editing && <CustomerFormModal open onClose={() => setEditing(false)} initial={cu} />}
    </>
  )
}
