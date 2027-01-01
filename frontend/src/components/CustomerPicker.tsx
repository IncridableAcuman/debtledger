import { useEffect, useMemo, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { get, qs } from '../lib/api'
import { loadCustomersCache, saveCustomersCache, useOnline } from '../lib/offline'
import { phone } from '../lib/format'
import type { Customer, Page } from '../lib/types'
import { Icon } from './icons'
import { Balance, Input, cx } from './ui'

/** Loads all active customers once (cached for offline use) and filters locally. */
export function useAllCustomers() {
  const online = useOnline()
  const q = useQuery({
    queryKey: ['customers', 'all'],
    queryFn: async () => {
      const page = await get<Page<Customer>>(`/customers${qs({ limit: 500, sort: 'recent' })}`)
      saveCustomersCache(page.items)
      return page.items
    },
    enabled: online,
    staleTime: 30_000,
  })
  return { customers: q.data ?? loadCustomersCache(), loading: q.isLoading && online }
}

export function CustomerPicker({ value, onChange, autoFocus }: { value: Customer | null; onChange: (c: Customer | null) => void; autoFocus?: boolean }) {
  const { customers } = useAllCustomers()
  const [term, setTerm] = useState('')
  const [open, setOpen] = useState(false)

  const filtered = useMemo(() => {
    const t = term.trim().toLowerCase()
    const digits = t.replace(/\D/g, '')
    const list = t
      ? customers.filter((c) => c.full_name.toLowerCase().includes(t) || (digits.length >= 3 && c.phone?.includes(digits)))
      : customers
    return list.slice(0, 8)
  }, [customers, term])

  useEffect(() => {
    if (!value) setTerm('')
  }, [value])

  if (value) {
    return (
      <div className="flex items-center justify-between rounded-lg border border-brand-600/40 bg-brand-50 px-3 py-2.5">
        <div className="min-w-0">
          <div className="truncate font-medium">{value.full_name}</div>
          <div className="text-xs text-slate-600">
            {phone(value.phone) || 'Telefon kiritilmagan'} · Joriy qarz: <Balance value={value.balance} className="text-xs" />
          </div>
        </div>
        <button type="button" onClick={() => onChange(null)} className="rounded-md p-1 text-slate-500 hover:bg-white" aria-label="Boshqa xaridor">
          <Icon name="x" className="size-4" />
        </button>
      </div>
    )
  }

  return (
    <div className="relative">
      <div className="relative">
        <Icon name="search" className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-slate-400" />
        <Input
          autoFocus={autoFocus}
          value={term}
          placeholder="Ism yoki telefon raqami bo'yicha qidiring"
          onChange={(e) => {
            setTerm(e.target.value)
            setOpen(true)
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => setTimeout(() => setOpen(false), 150)}
          className="pl-9"
        />
      </div>
      {open && (
        <div className="absolute z-20 mt-1 w-full overflow-hidden rounded-lg border border-slate-200 bg-white shadow-lg">
          {filtered.length === 0 && <div className="px-3 py-3 text-sm text-slate-500">Xaridor topilmadi</div>}
          {filtered.map((c) => (
            <button
              type="button"
              key={c.id}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                onChange(c)
                setOpen(false)
              }}
              className={cx('flex w-full items-center justify-between gap-3 px-3 py-2 text-left hover:bg-slate-50')}
            >
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{c.full_name}</span>
                <span className="block text-xs text-slate-500">{phone(c.phone)}</span>
              </span>
              <Balance value={c.balance} className="text-sm" />
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
