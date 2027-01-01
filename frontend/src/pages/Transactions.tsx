import { useState } from 'react'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { get, qs } from '../lib/api'
import { useAuth } from '../lib/auth'
import type { Page, Transaction } from '../lib/types'
import { TxList } from '../components/TxList'
import { Alert, Card, Empty, Field, Input, PageHeader, PageLoader, Pager, Select } from '../components/ui'

const LIMIT = 50

export function TransactionsPage() {
  const { isOwner } = useAuth()
  const [kind, setKind] = useState('')
  const [from, setFrom] = useState('')
  const [to, setTo] = useState('')
  const [createdBy, setCreatedBy] = useState('')
  const [offset, setOffset] = useState(0)

  const staff = useQuery({
    queryKey: ['staff'],
    queryFn: () => get<{ user_id: string; full_name: string }[]>('/staff'),
    enabled: isOwner,
  })
  const q = useQuery({
    queryKey: ['transactions', { kind, from, to, createdBy, offset }],
    queryFn: () => get<Page<Transaction>>(`/transactions${qs({ kind, from, to, created_by: createdBy, limit: LIMIT, offset })}`),
    placeholderData: keepPreviousData,
  })
  const change = (fn: (v: string) => void) => (e: { target: { value: string } }) => {
    fn(e.target.value)
    setOffset(0)
  }

  return (
    <>
      <PageHeader
        title="Operatsiyalar"
        subtitle={isOwner ? "Do'kondagi barcha qarz va to'lovlar" : 'Siz kiritgan operatsiyalar'}
      />
      <Card>
        <div className="grid grid-cols-2 gap-3 border-b border-slate-100 p-4 md:grid-cols-4">
          <Field label="Turi">
            <Select value={kind} onChange={change(setKind)}>
              <option value="">Barchasi</option>
              <option value="debt">Qarzlar</option>
              <option value="payment">To'lovlar</option>
              <option value="reversal">Bekor qilishlar</option>
            </Select>
          </Field>
          <Field label="Sanadan">
            <Input type="date" value={from} onChange={change(setFrom)} />
          </Field>
          <Field label="Sanagacha">
            <Input type="date" value={to} onChange={change(setTo)} />
          </Field>
          {isOwner && (
            <Field label="Xodim">
              <Select value={createdBy} onChange={change(setCreatedBy)}>
                <option value="">Barchasi</option>
                {staff.data?.map((s) => (
                  <option key={s.user_id} value={s.user_id}>
                    {s.full_name}
                  </option>
                ))}
              </Select>
            </Field>
          )}
        </div>
        {q.isLoading && <PageLoader />}
        {q.error && (
          <div className="p-4">
            <Alert>{q.error.message}</Alert>
          </div>
        )}
        {q.data && q.data.items.length === 0 && <Empty title="Operatsiyalar topilmadi" />}
        {q.data && q.data.items.length > 0 && (
          <>
            <TxList items={q.data.items} showBalance />
            <Pager total={q.data.total} limit={LIMIT} offset={offset} onChange={setOffset} />
          </>
        )}
      </Card>
    </>
  )
}
