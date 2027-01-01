import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { api } from '../lib/api'
import type { CustomerDetail } from '../lib/types'
import { Alert, Button, Field, Input, Modal, Textarea } from './ui'

export function CustomerFormModal({
  open,
  onClose,
  initial,
  onSaved,
}: {
  open: boolean
  onClose: () => void
  initial?: CustomerDetail
  onSaved?: (c: CustomerDetail) => void
}) {
  const [form, setForm] = useState({
    full_name: initial?.full_name ?? '',
    phone: initial?.phone ? `+${initial.phone}` : '',
    address: initial?.address ?? '',
    note: initial?.note ?? '',
  })
  const qc = useQueryClient()
  const m = useMutation({
    mutationFn: () =>
      initial ? api<CustomerDetail>('PATCH', `/customers/${initial.id}`, form) : api<CustomerDetail>('POST', '/customers', form),
    onSuccess: (c) => {
      qc.invalidateQueries({ queryKey: ['customers'] })
      qc.invalidateQueries({ queryKey: ['customer', c.id] })
      onSaved?.(c)
      onClose()
      if (!initial) setForm({ full_name: '', phone: '', address: '', note: '' })
    },
  })
  const set = (k: keyof typeof form) => (e: { target: { value: string } }) => setForm({ ...form, [k]: e.target.value })

  return (
    <Modal open={open} onClose={onClose} title={initial ? 'Xaridorni tahrirlash' : 'Yangi xaridor'}>
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault()
          m.mutate()
        }}
      >
        <Field label="Ism-familiya">
          <Input required autoFocus value={form.full_name} onChange={set('full_name')} placeholder="Aliyev Sardor" />
        </Field>
        <Field label="Telefon raqami" hint="Ixtiyoriy, lekin qidirish va eslatma uchun tavsiya etiladi">
          <Input type="tel" value={form.phone} onChange={set('phone')} placeholder="+998 90 123 45 67" />
        </Field>
        <Field label="Manzil">
          <Input value={form.address} onChange={set('address')} placeholder="Ixtiyoriy" />
        </Field>
        <Field label="Izoh">
          <Textarea rows={2} value={form.note} onChange={set('note')} placeholder="Ixtiyoriy" />
        </Field>
        {m.error && <Alert>{m.error.message}</Alert>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="secondary" onClick={onClose}>
            Bekor
          </Button>
          <Button type="submit" loading={m.isPending}>
            Saqlash
          </Button>
        </div>
      </form>
    </Modal>
  )
}
