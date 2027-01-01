import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, get, post } from '../lib/api'
import { date, phone } from '../lib/format'
import { Icon } from '../components/icons'
import { Alert, Badge, Button, Card, Field, Input, Modal, PageHeader, PageLoader } from '../components/ui'

interface Staff {
  user_id: string
  full_name: string
  phone: string
  role: 'owner' | 'seller'
  is_active: boolean
  created_at: string
  operations_count: number
}

export function StaffPage() {
  const qc = useQueryClient()
  const [adding, setAdding] = useState(false)
  const [resetFor, setResetFor] = useState<Staff | null>(null)
  const q = useQuery({ queryKey: ['staff'], queryFn: () => get<Staff[]>('/staff') })
  const deactivate = useMutation({
    mutationFn: (id: string) => api('DELETE', `/staff/${id}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['staff'] }),
  })

  return (
    <>
      <PageHeader
        title="Xodimlar"
        subtitle="Sotuvchilar xaridor qo'shishi, qarz yozishi va to'lov qabul qilishi mumkin"
        actions={
          <Button onClick={() => setAdding(true)}>
            <Icon name="plus" className="size-4" /> Sotuvchi qo'shish
          </Button>
        }
      />
      {q.isLoading && <PageLoader />}
      {q.error && <Alert>{q.error.message}</Alert>}
      {deactivate.error && <Alert>{deactivate.error.message}</Alert>}
      {q.data && (
        <Card>
          <ul className="divide-y divide-slate-100">
            {q.data.map((s) => (
              <li key={s.user_id} className="flex flex-wrap items-center gap-3 px-4 py-3">
                <span className="flex size-10 items-center justify-center rounded-full bg-slate-100 font-semibold text-slate-600">{s.full_name.charAt(0)}</span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="font-medium">{s.full_name}</span>
                    <Badge tone={s.role === 'owner' ? 'brand' : 'slate'}>{s.role === 'owner' ? 'Egasi' : 'Sotuvchi'}</Badge>
                    {!s.is_active && <Badge tone="red">Faol emas</Badge>}
                  </div>
                  <div className="text-xs text-slate-500">
                    {phone(s.phone)} · {s.operations_count} ta operatsiya · {date(s.created_at)} dan
                  </div>
                </div>
                {s.role === 'seller' && (
                  <div className="flex gap-2">
                    <Button size="sm" variant="secondary" onClick={() => setResetFor(s)}>
                      {s.is_active ? 'Parolni tiklash' : 'Faollashtirish'}
                    </Button>
                    {s.is_active && (
                      <Button size="sm" variant="ghost" className="text-debt" onClick={() => confirm(`${s.full_name} tizimga kira olmaydi. Davom etasizmi?`) && deactivate.mutate(s.user_id)}>
                        O'chirish
                      </Button>
                    )}
                  </div>
                )}
              </li>
            ))}
          </ul>
        </Card>
      )}
      <AddStaffModal open={adding} onClose={() => setAdding(false)} />
      {resetFor && <ResetPasswordModal staff={resetFor} onClose={() => setResetFor(null)} />}
    </>
  )
}

function AddStaffModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const qc = useQueryClient()
  const [form, setForm] = useState({ full_name: '', phone: '', password: '' })
  const m = useMutation({
    mutationFn: () => post('/staff', form),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['staff'] })
      setForm({ full_name: '', phone: '', password: '' })
      onClose()
    },
  })
  const set = (k: keyof typeof form) => (e: { target: { value: string } }) => setForm({ ...form, [k]: e.target.value })
  return (
    <Modal open={open} onClose={onClose} title="Yangi sotuvchi">
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); m.mutate() }}>
        <Field label="Ism-familiya">
          <Input required autoFocus value={form.full_name} onChange={set('full_name')} />
        </Field>
        <Field label="Telefon raqami" hint="Sotuvchi shu raqam bilan tizimga kiradi">
          <Input type="tel" required value={form.phone} onChange={set('phone')} placeholder="+998 90 123 45 67" />
        </Field>
        <Field label="Vaqtinchalik parol" hint="Kamida 8 belgi. Sotuvchiga bering — u keyin Sozlamalarda o'zgartira oladi">
          <Input required minLength={8} value={form.password} onChange={set('password')} />
        </Field>
        {m.error && <Alert>{m.error.message}</Alert>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="secondary" onClick={onClose}>Bekor</Button>
          <Button type="submit" loading={m.isPending}>Qo'shish</Button>
        </div>
      </form>
    </Modal>
  )
}

function ResetPasswordModal({ staff, onClose }: { staff: Staff; onClose: () => void }) {
  const qc = useQueryClient()
  const [password, setPassword] = useState('')
  const m = useMutation({
    mutationFn: () => post(`/staff/${staff.user_id}/password`, { password }),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['staff'] })
      onClose()
    },
  })
  return (
    <Modal open onClose={onClose} title={`${staff.full_name}: yangi parol`}>
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); m.mutate() }}>
        <Field label="Yangi parol" hint="Kamida 8 belgi. Hisob faollashtiriladi va barcha seanslar yopiladi">
          <Input required minLength={8} autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
        </Field>
        {m.error && <Alert>{m.error.message}</Alert>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="secondary" onClick={onClose}>Bekor</Button>
          <Button type="submit" loading={m.isPending}>Saqlash</Button>
        </div>
      </form>
    </Modal>
  )
}
