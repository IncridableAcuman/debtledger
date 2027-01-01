import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, get, post } from '../lib/api'
import { useAuth } from '../lib/auth'
import type { CustomerDetail, TelegramStatus } from '../lib/types'
import { Icon } from './icons'
import { Alert, Badge, Button, Card } from './ui'

export function useTelegramStatus() {
  return useQuery({ queryKey: ['telegram', 'status'], queryFn: () => get<TelegramStatus>('/telegram/status'), staleTime: 60_000 })
}

/** Telegram block on the customer profile: link, remind, unlink. */
export function CustomerTelegramCard({ customer }: { customer: CustomerDetail }) {
  const { isOwner } = useAuth()
  const status = useTelegramStatus()
  const qc = useQueryClient()
  const [copied, setCopied] = useState(false)

  const remind = useMutation({ mutationFn: () => post(`/customers/${customer.id}/telegram/remind`) })
  const unlink = useMutation({
    mutationFn: () => api('DELETE', `/customers/${customer.id}/telegram`),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['customer', customer.id] }),
  })

  if (!status.data) return null
  if (!status.data.enabled) {
    if (!isOwner) return null
    return (
      <Card className="no-print p-5">
        <h2 className="flex items-center gap-2 font-semibold">
          <Icon name="telegram" className="size-4 text-sky-500" /> Telegram
        </h2>
        <p className="mt-2 text-sm text-slate-500">Telegram bot hali sozlanmagan. Administrator serverda TELEGRAM_BOT_TOKEN ni kiritishi kerak.</p>
      </Card>
    )
  }

  const shareLink = async () => {
    if (!customer.telegram_url) return
    const text = `${customer.full_name}, qarzingiz haqida Telegram orqali xabar olish uchun havolani oching va «Start» tugmasini bosing: ${customer.telegram_url}`
    if (navigator.share) {
      try {
        await navigator.share({ text })
        return
      } catch {
        /* cancelled */
      }
    }
    await navigator.clipboard.writeText(customer.telegram_url)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  return (
    <Card className="no-print space-y-3 p-5">
      <div className="flex items-center justify-between">
        <h2 className="flex items-center gap-2 font-semibold">
          <Icon name="telegram" className="size-4 text-sky-500" /> Telegram
        </h2>
        {customer.telegram_linked ? <Badge tone="green">Ulangan</Badge> : <Badge>Ulanmagan</Badge>}
      </div>

      {customer.telegram_linked ? (
        <>
          <p className="text-sm text-slate-500">Xaridor har bir qarz va to'lov haqida Telegram'da xabar oladi.</p>
          {customer.balance > 0 && (
            <Button variant="secondary" className="w-full" loading={remind.isPending} onClick={() => remind.mutate()}>
              <Icon name="bell" className="size-4" /> Eslatma yuborish
            </Button>
          )}
          {remind.isSuccess && <Alert tone="green">Eslatma yuborildi</Alert>}
          {remind.error && <Alert>{remind.error.message}</Alert>}
          {isOwner && (
            <button
              className="text-xs text-slate-500 underline hover:text-slate-800"
              onClick={() => confirm("Xaridor Telegram xabarlarini olmaydi. Uzasizmi?") && unlink.mutate()}
            >
              Telegram'ni uzish
            </button>
          )}
        </>
      ) : customer.telegram_url ? (
        <>
          <p className="text-sm text-slate-500">
            Havolani xaridorga yuboring. U havolani ochib «Start» tugmasini bossa, qarz va to'lovlar haqida avtomatik xabar oladi.
          </p>
          <Button variant="secondary" className="w-full" onClick={shareLink}>
            <Icon name="telegram" className="size-4" /> {copied ? 'Nusxalandi!' : 'Telegram havolasini yuborish'}
          </Button>
          <a href={customer.telegram_url} target="_blank" rel="noreferrer" className="block break-all text-xs text-sky-600 hover:underline">
            {customer.telegram_url}
          </a>
        </>
      ) : (
        <p className="text-sm text-slate-500">Xaridor hali Telegram'ga ulanmagan. Ulash havolasini do'kon egasi yuboradi.</p>
      )}
    </Card>
  )
}

/** Settings block: shop notification preferences (owner) + linking own account. */
export function TelegramSettings() {
  const { session, setShop, isOwner } = useAuth()
  const status = useTelegramStatus()
  const qc = useQueryClient()
  const shop = session?.shop
  const [form, setForm] = useState({
    notify_transactions: shop?.tg_notify_transactions ?? true,
    reminders_enabled: shop?.tg_reminders_enabled ?? true,
    reminder_days: shop?.tg_reminder_days ?? 3,
    daily_summary: shop?.tg_daily_summary ?? true,
  })
  const save = useMutation({
    mutationFn: () => api<NonNullable<typeof shop>>('PUT', '/shop/telegram', form),
    onSuccess: (s) => setShop(s),
  })
  const link = useMutation({
    mutationFn: () => post<{ url: string }>('/telegram/link'),
    onSuccess: ({ url }) => window.open(url, '_blank', 'noopener'),
  })
  const linkUrl = link.data?.url
  const unlink = useMutation({
    mutationFn: () => api('DELETE', '/telegram/link'),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['telegram'] }),
  })

  if (!isOwner || !shop || !status.data) return null

  const toggle = (k: 'notify_transactions' | 'reminders_enabled' | 'daily_summary', label: string, hint: string) => (
    <label className="flex cursor-pointer items-start gap-3">
      <input type="checkbox" className="mt-0.5 size-4 accent-brand-700" checked={form[k]} onChange={(e) => setForm({ ...form, [k]: e.target.checked })} />
      <span>
        <span className="block text-sm font-medium">{label}</span>
        <span className="block text-xs text-slate-500">{hint}</span>
      </span>
    </label>
  )

  return (
    <Card className="p-5 md:col-span-2">
      <div className="mb-4 flex items-center justify-between">
        <h2 className="flex items-center gap-2 font-semibold">
          <Icon name="telegram" className="size-4 text-sky-500" /> Telegram bot
        </h2>
        {status.data.enabled ? (
          <a href={`https://t.me/${status.data.bot_username}`} target="_blank" rel="noreferrer" className="text-sm text-sky-600 hover:underline">
            @{status.data.bot_username}
          </a>
        ) : (
          <Badge tone="amber">Sozlanmagan</Badge>
        )}
      </div>

      {!status.data.enabled ? (
        <p className="text-sm text-slate-500">
          Botni yoqish uchun @BotFather'da bot yarating va uning tokenini serverdagi <code className="rounded bg-slate-100 px-1">TELEGRAM_BOT_TOKEN</code> ga
          yozing, so'ng serverni qayta ishga tushiring.
        </p>
      ) : (
        <div className="grid gap-6 md:grid-cols-2">
          <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); save.mutate() }}>
            <h3 className="text-sm font-semibold text-slate-700">Xaridorlarga xabarlar</h3>
            {toggle('notify_transactions', "Qarz va to'lov haqida xabar", 'Har bir operatsiyadan keyin xaridorga yangi qoldiq yuboriladi')}
            {toggle('reminders_enabled', "Muddati o'tgan qarz eslatmasi", "Kunduzi (10:00–20:00) avtomatik yuboriladi")}
            {form.reminders_enabled && (
              <label className="ml-7 flex items-center gap-2 text-sm">
                Har
                <input
                  type="number"
                  min={1}
                  max={30}
                  value={form.reminder_days}
                  onChange={(e) => setForm({ ...form, reminder_days: Math.min(30, Math.max(1, Number(e.target.value) || 1)) })}
                  className="h-8 w-16 rounded-lg border border-slate-300 px-2 text-center"
                />
                kunda bir marta
              </label>
            )}
            {toggle('daily_summary', 'Menga kunlik hisobot', "Har kuni 21:00 dan keyin bugungi qarz va to'lovlar")}
            {save.error && <Alert>{save.error.message}</Alert>}
            {save.isSuccess && <Alert tone="green">Saqlandi</Alert>}
            <Button type="submit" loading={save.isPending}>Saqlash</Button>
          </form>

          <div className="space-y-3 rounded-xl bg-slate-50 p-4">
            <h3 className="text-sm font-semibold text-slate-700">Mening Telegram hisobim</h3>
            {status.data.linked ? (
              <>
                <p className="text-sm text-slate-600">✅ Ulangan. Kunlik hisobot shu hisobga keladi.</p>
                <Button variant="ghost" size="sm" loading={unlink.isPending} onClick={() => unlink.mutate()}>
                  Uzish
                </Button>
              </>
            ) : (
              <>
                <p className="text-sm text-slate-600">Kunlik hisobot olish uchun Telegram hisobingizni ulang. Bot ochilgach «Start» ni bosing.</p>
                <Button variant="secondary" loading={link.isPending} onClick={() => link.mutate()}>
                  <Icon name="telegram" className="size-4" /> Telegram'ni ulash
                </Button>
                {linkUrl && (
                  <p className="text-xs text-slate-500">
                    Bot ochilmadimi?{' '}
                    <a href={linkUrl} target="_blank" rel="noreferrer" className="text-sky-600 underline">
                      Shu yerni bosing
                    </a>{' '}
                    (havola 15 daqiqa amal qiladi)
                  </p>
                )}
                <button className="block text-xs text-slate-500 underline" onClick={() => qc.invalidateQueries({ queryKey: ['telegram'] })}>
                  Uladim — holatni yangilash
                </button>
              </>
            )}
            {link.error && <Alert>{link.error.message}</Alert>}
          </div>
        </div>
      )}
    </Card>
  )
}
