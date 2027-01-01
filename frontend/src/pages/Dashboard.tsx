import { Link } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { get } from '../lib/api'
import { som } from '../lib/format'
import { useAuth } from '../lib/auth'
import type { DashboardStats, Transaction } from '../lib/types'
import { Icon, type IconName } from '../components/icons'
import { TxList } from '../components/TxList'
import { Alert, Button, Card, Empty, PageHeader, PageLoader, cx } from '../components/ui'

function Stat({ label, value, icon, tone = 'slate', to }: { label: string; value: string; icon: IconName; tone?: 'red' | 'green' | 'amber' | 'slate' | 'brand'; to?: string }) {
  const tones = {
    red: 'bg-red-50 text-debt',
    green: 'bg-emerald-50 text-paid',
    amber: 'bg-amber-50 text-amber-600',
    slate: 'bg-slate-100 text-slate-600',
    brand: 'bg-brand-50 text-brand-700',
  }
  const body = (
    <Card className={cx('p-4 sm:p-5', to && 'transition hover:border-slate-300 hover:shadow')}>
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="text-sm text-slate-500">{label}</p>
          <p className="tabular mt-1 truncate text-xl font-semibold tracking-tight sm:text-2xl">{value}</p>
        </div>
        <span className={cx('flex size-10 shrink-0 items-center justify-center rounded-lg', tones[tone])}>
          <Icon name={icon} />
        </span>
      </div>
    </Card>
  )
  return to ? <Link to={to}>{body}</Link> : body
}

export function DashboardPage() {
  const { session } = useAuth()
  const q = useQuery({
    queryKey: ['dashboard'],
    queryFn: () => get<{ stats: DashboardStats; recent: Transaction[] }>('/dashboard'),
  })

  return (
    <>
      <PageHeader
        title={`Assalomu alaykum, ${session?.user.full_name.split(' ')[0] ?? ''}`}
        subtitle={session?.shop?.name}
        actions={
          <>
            <Link to="/payment/new">
              <Button variant="success">
                <Icon name="wallet" className="size-4" /> To'lov qabul qilish
              </Button>
            </Link>
            <Link to="/debt/new">
              <Button variant="danger">
                <Icon name="plus" className="size-4" /> Qarz yozish
              </Button>
            </Link>
          </>
        }
      />
      {q.isLoading && <PageLoader />}
      {q.error && <Alert>{q.error.message}</Alert>}
      {q.data && (
        <>
          <div className="grid grid-cols-2 gap-3 sm:gap-4 lg:grid-cols-4">
            <div className="col-span-2">
              <Stat label="Umumiy qarzdorlik" value={som(q.data.stats.total_debt)} icon="wallet" tone="red" to="/customers?filter=debtors" />
            </div>
            <Stat label="Bugun berilgan qarz" value={som(q.data.stats.today_debt)} icon="plus" tone="amber" />
            <Stat label="Bugun qaytarilgan" value={som(q.data.stats.today_paid)} icon="check" tone="green" />
            <Stat label="Qarzdor xaridorlar" value={`${q.data.stats.debtors_count} ta`} icon="users" tone="brand" to="/customers?filter=debtors" />
            <Stat label="Jami xaridorlar" value={`${q.data.stats.customers_total} ta`} icon="users" to="/customers" />
            <div className="col-span-2">
              <Stat
                label="Muddati o'tgan qarzlar"
                value={q.data.stats.overdue_count ? `${q.data.stats.overdue_count} ta · ${som(q.data.stats.overdue_amount)}` : "Yo'q"}
                icon="clock"
                tone={q.data.stats.overdue_count ? 'red' : 'slate'}
                to="/customers?filter=overdue"
              />
            </div>
          </div>

          <Card className="mt-6">
            <div className="flex items-center justify-between border-b border-slate-100 px-4 py-3">
              <h2 className="font-semibold">Oxirgi operatsiyalar</h2>
              <Link to="/transactions" className="text-sm font-medium text-brand-700 hover:underline">
                Barchasi
              </Link>
            </div>
            {q.data.recent.length === 0 ? (
              <Empty
                title="Hali operatsiyalar yo'q"
                hint="Birinchi xaridoringizni qo'shing va qarz yozing — hammasi shu yerda ko'rinadi."
                action={
                  <Link to="/customers">
                    <Button>Xaridor qo'shish</Button>
                  </Link>
                }
              />
            ) : (
              <TxList items={q.data.recent} />
            )}
          </Card>
        </>
      )}
    </>
  )
}
