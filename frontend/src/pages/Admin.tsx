import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, get } from '../lib/api'
import { date, phone, som } from '../lib/format'
import { Alert, Badge, Button, Card, PageHeader, PageLoader, Select } from '../components/ui'

interface Stats {
  shops: number
  active_shops: number
  users: number
  customers: number
  transactions: number
  total_outstanding: number
}

interface ShopRow {
  id: string
  name: string
  phone: string | null
  plan: string
  is_active: boolean
  created_at: string
  owner_name: string | null
  members: number
  customers: number
  outstanding: number
  last_activity: string | null
}

export function AdminPage() {
  const qc = useQueryClient()
  const stats = useQuery({ queryKey: ['admin', 'stats'], queryFn: () => get<Stats>('/admin/stats') })
  const shops = useQuery({ queryKey: ['admin', 'shops'], queryFn: () => get<ShopRow[]>('/admin/shops') })
  const update = useMutation({
    mutationFn: ({ id, ...body }: { id: string; is_active?: boolean; plan?: string }) => api('PATCH', `/admin/shops/${id}`, body),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin'] }),
  })

  return (
    <>
      <PageHeader title="Platforma boshqaruvi" subtitle="Super admin" />
      {stats.data && (
        <div className="mb-6 grid grid-cols-2 gap-3 md:grid-cols-5">
          {[
            ["Do'konlar", `${stats.data.active_shops} / ${stats.data.shops}`],
            ['Foydalanuvchilar', stats.data.users],
            ['Xaridorlar', stats.data.customers],
            ['Operatsiyalar', stats.data.transactions],
            ['Umumiy qarz', som(stats.data.total_outstanding)],
          ].map(([l, v]) => (
            <Card key={l} className="p-4">
              <p className="text-sm text-slate-500">{l}</p>
              <p className="tabular mt-1 text-lg font-semibold">{v}</p>
            </Card>
          ))}
        </div>
      )}
      {(shops.isLoading || stats.isLoading) && <PageLoader />}
      {(shops.error || update.error) && <Alert>{(shops.error || update.error)!.message}</Alert>}
      {shops.data && (
        <Card className="overflow-x-auto">
          <table className="w-full min-w-[800px] text-sm">
            <thead className="bg-slate-50 text-left text-xs text-slate-500">
              <tr>
                <th className="px-4 py-2.5 font-medium">Do'kon</th>
                <th className="px-4 py-2.5 font-medium">Egasi</th>
                <th className="px-4 py-2.5 text-right font-medium">Xaridorlar</th>
                <th className="px-4 py-2.5 text-right font-medium">Qarz</th>
                <th className="px-4 py-2.5 font-medium">Faollik</th>
                <th className="px-4 py-2.5 font-medium">Tarif</th>
                <th className="px-4 py-2.5 font-medium">Holat</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {shops.data.map((s) => (
                <tr key={s.id}>
                  <td className="px-4 py-2.5">
                    <div className="font-medium">{s.name}</div>
                    <div className="text-xs text-slate-500">{date(s.created_at)} · {s.members} xodim</div>
                  </td>
                  <td className="px-4 py-2.5">
                    <div>{s.owner_name}</div>
                    <div className="text-xs text-slate-500">{phone(s.phone)}</div>
                  </td>
                  <td className="tabular px-4 py-2.5 text-right">{s.customers}</td>
                  <td className="tabular px-4 py-2.5 text-right">{som(s.outstanding, false)}</td>
                  <td className="px-4 py-2.5 text-xs text-slate-500">{s.last_activity ? date(s.last_activity) : '—'}</td>
                  <td className="px-4 py-2.5">
                    <div className="w-28"><Select value={s.plan} onChange={(e) => update.mutate({ id: s.id, plan: e.target.value })} className="h-8">
                      <option value="free">Bepul</option>
                      <option value="standard">Standart</option>
                      <option value="pro">Pro</option>
                    </Select></div>
                  </td>
                  <td className="px-4 py-2.5">
                    <div className="flex items-center gap-2">
                      <Badge tone={s.is_active ? 'green' : 'red'}>{s.is_active ? 'Faol' : "To'xtatilgan"}</Badge>
                      <Button size="sm" variant="ghost" onClick={() => (s.is_active ? confirm(`${s.name} faoliyatini to'xtatasizmi?`) : true) && update.mutate({ id: s.id, is_active: !s.is_active })}>
                        {s.is_active ? "To'xtatish" : 'Yoqish'}
                      </Button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      )}
    </>
  )
}
