import { useEffect, useState } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { get, qs } from '../lib/api'
import { date, phone, plainDate } from '../lib/format'
import { useAuth } from '../lib/auth'
import type { Customer, Page } from '../lib/types'
import { CustomerFormModal } from '../components/CustomerForm'
import { Icon } from '../components/icons'
import { Alert, Badge, Balance, Button, Card, Empty, Input, PageHeader, PageLoader, Pager, Select, cx } from '../components/ui'

const filters = [
  { key: 'all', label: 'Barchasi' },
  { key: 'debtors', label: 'Qarzdorlar' },
  { key: 'overdue', label: "Muddati o'tgan" },
  { key: 'archived', label: 'Arxiv' },
]

const LIMIT = 30

export function CustomersPage() {
  const [params, setParams] = useSearchParams()
  const navigate = useNavigate()
  const { isOwner } = useAuth()
  const filter = params.get('filter') ?? 'all'
  const sort = params.get('sort') ?? (filter === 'debtors' || filter === 'overdue' ? 'balance_desc' : 'recent')
  const [term, setTerm] = useState(params.get('q') ?? '')
  const [debounced, setDebounced] = useState(term)
  const [offset, setOffset] = useState(0)
  const [adding, setAdding] = useState(false)

  useEffect(() => {
    const t = setTimeout(() => setDebounced(term), 250)
    return () => clearTimeout(t)
  }, [term])
  useEffect(() => setOffset(0), [filter, sort, debounced])

  const q = useQuery({
    queryKey: ['customers', { filter, sort, debounced, offset }],
    queryFn: () => get<Page<Customer>>(`/customers${qs({ filter, sort, q: debounced, limit: LIMIT, offset })}`),
    placeholderData: keepPreviousData,
  })

  const setParam = (k: string, v: string) => {
    const next = new URLSearchParams(params)
    next.set(k, v)
    setParams(next, { replace: true })
  }

  return (
    <>
      <PageHeader
        title="Xaridorlar"
        subtitle={q.data ? `${q.data.total} ta xaridor` : undefined}
        actions={
          <>
            {isOwner && (
              <Link to="/reports#export">
                <Button variant="secondary">
                  <Icon name="download" className="size-4" /> Excel
                </Button>
              </Link>
            )}
            <Button onClick={() => setAdding(true)}>
              <Icon name="plus" className="size-4" /> Yangi xaridor
            </Button>
          </>
        }
      />

      <Card>
        <div className="flex flex-col gap-3 border-b border-slate-100 p-4 md:flex-row md:items-center">
          <div className="relative flex-1">
            <Icon name="search" className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
            <Input value={term} onChange={(e) => setTerm(e.target.value)} placeholder="Ism yoki telefon orqali qidirish" className="pl-9" />
          </div>
          <div className="flex gap-2 overflow-x-auto">
            {filters.map((f) => (
              <button
                key={f.key}
                onClick={() => setParam('filter', f.key)}
                className={cx(
                  'whitespace-nowrap rounded-lg px-3 py-2 text-sm font-medium',
                  filter === f.key ? 'bg-brand-700 text-white' : 'bg-slate-100 text-slate-600 hover:bg-slate-200',
                )}
              >
                {f.label}
              </button>
            ))}
          </div>
          <Select value={sort} onChange={(e) => setParam('sort', e.target.value)} className="md:w-52">
            <option value="recent">Oxirgi faollik</option>
            <option value="balance_desc">Qarz: ko'pdan kamga</option>
            <option value="balance_asc">Qarz: kamdan ko'pga</option>
            <option value="name">Ism bo'yicha</option>
          </Select>
        </div>

        {q.isLoading && <PageLoader />}
        {q.error && (
          <div className="p-4">
            <Alert>{q.error.message}</Alert>
          </div>
        )}
        {q.data && q.data.items.length === 0 && (
          <Empty
            title={debounced ? 'Hech narsa topilmadi' : "Xaridorlar yo'q"}
            hint={debounced ? "Boshqa so'z bilan qidirib ko'ring" : "Qarz yozish uchun avval xaridor qo'shing"}
            action={!debounced && <Button onClick={() => setAdding(true)}>Xaridor qo'shish</Button>}
          />
        )}
        {q.data && q.data.items.length > 0 && (
          <>
            <ul className="divide-y divide-slate-100">
              {q.data.items.map((c) => (
                <li key={c.id}>
                  <Link to={`/customers/${c.id}`} className="flex items-center gap-3 px-4 py-3 hover:bg-slate-50">
                    <span className="flex size-10 shrink-0 items-center justify-center rounded-full bg-brand-50 font-semibold text-brand-800">
                      {c.full_name.trim().charAt(0).toUpperCase()}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2">
                        <span className="truncate font-medium">{c.full_name}</span>
                        {c.telegram_linked && (
                          <span title="Telegram ulangan" className="text-sky-500">
                            <Icon name="telegram" className="size-3.5" />
                          </span>
                        )}
                        {c.overdue && c.balance > 0 && <Badge tone="red">Muddati o'tgan</Badge>}
                      </span>
                      <span className="block truncate text-xs text-slate-500">
                        {phone(c.phone) || 'Telefon yo\'q'}
                        {c.last_activity && ` · oxirgi: ${date(c.last_activity)}`}
                        {c.oldest_due_date && c.balance > 0 && ` · muddat: ${plainDate(c.oldest_due_date)}`}
                      </span>
                    </span>
                    <span className="text-right">
                      <Balance value={c.balance} />
                      {c.balance < 0 && <span className="block text-xs text-paid">ortiqcha to'lov</span>}
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
            <Pager total={q.data.total} limit={LIMIT} offset={offset} onChange={setOffset} />
          </>
        )}
      </Card>

      <CustomerFormModal open={adding} onClose={() => setAdding(false)} onSaved={(c) => navigate(`/customers/${c.id}`)} />
    </>
  )
}
