import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { api, post } from '../lib/api'
import { useAuth } from '../lib/auth'
import type { Shop } from '../lib/types'
import { Alert, Badge, Button, Card, Field, Input, PageHeader } from '../components/ui'
import { TelegramSettings } from '../components/TelegramCard'
import { LOGIN_NOTICE_KEY } from '../lib/auth'

const planLabel: Record<string, string> = { free: 'Bepul', standard: 'Standart', pro: 'Pro' }

export function SettingsPage() {
  const { session, isOwner, setShop, logout } = useAuth()
  const shop = session?.shop
  const [form, setForm] = useState({ name: shop?.name ?? '', address: shop?.address ?? '', phone: shop?.phone ? `+${shop.phone}` : '' })
  const [pw, setPw] = useState({ current_password: '', new_password: '' })

  const saveShop = useMutation({
    mutationFn: () => api<Shop>('PUT', '/shop', form),
    onSuccess: (s) => setShop(s),
  })
  const changePw = useMutation({
    mutationFn: () => post('/shop/password', pw),
    // The server revokes every session on a password change: log in again with the new password.
    onSuccess: async () => {
      sessionStorage.setItem(LOGIN_NOTICE_KEY, "Parol o'zgartirildi. Yangi parol bilan qayta kiring.")
      await logout()
    },
  })

  return (
    <>
      <PageHeader title="Sozlamalar" />
      <div className="grid max-w-4xl gap-6 md:grid-cols-2">
        {shop && (
          <Card className="p-5">
            <div className="mb-4 flex items-center justify-between">
              <h2 className="font-semibold">Do'kon ma'lumotlari</h2>
              <Badge tone="brand">Tarif: {planLabel[shop.plan] ?? shop.plan}</Badge>
            </div>
            <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); saveShop.mutate() }}>
              <Field label="Do'kon nomi">
                <Input required disabled={!isOwner} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} />
              </Field>
              <Field label="Manzil">
                <Input disabled={!isOwner} value={form.address} onChange={(e) => setForm({ ...form, address: e.target.value })} />
              </Field>
              <Field label="Telefon" hint="Xaridorga yuboriladigan hisob varag'ida ko'rinadi">
                <Input type="tel" disabled={!isOwner} value={form.phone} onChange={(e) => setForm({ ...form, phone: e.target.value })} />
              </Field>
              {saveShop.error && <Alert>{saveShop.error.message}</Alert>}
              {saveShop.isSuccess && <Alert tone="green">Saqlandi</Alert>}
              {isOwner && <Button type="submit" loading={saveShop.isPending}>Saqlash</Button>}
            </form>
          </Card>
        )}
        <Card className="p-5">
          <h2 className="mb-4 font-semibold">Parolni o'zgartirish</h2>
          <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); changePw.mutate() }}>
            <Field label="Joriy parol">
              <Input type="password" required value={pw.current_password} onChange={(e) => setPw({ ...pw, current_password: e.target.value })} autoComplete="current-password" />
            </Field>
            <Field label="Yangi parol" hint="Kamida 8 belgi">
              <Input type="password" required minLength={8} value={pw.new_password} onChange={(e) => setPw({ ...pw, new_password: e.target.value })} autoComplete="new-password" />
            </Field>
            {changePw.error && <Alert>{changePw.error.message}</Alert>}
            {changePw.isSuccess && <Alert tone="green">Parol o'zgartirildi</Alert>}
            <Button type="submit" loading={changePw.isPending}>O'zgartirish</Button>
          </form>
        </Card>
        <TelegramSettings />
      </div>
    </>
  )
}
