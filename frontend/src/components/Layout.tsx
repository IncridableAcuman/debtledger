import { useEffect, useState } from 'react'
import { NavLink, Outlet, useLocation, useNavigate } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { useAuth } from '../lib/auth'
import { flush, useOnline, useQueue } from '../lib/offline'
import { phone } from '../lib/format'
import { Icon, type IconName } from './icons'
import { Button, cx } from './ui'

interface NavItem {
  to: string
  label: string
  icon: IconName
  ownerOnly?: boolean
}

const nav: NavItem[] = [
  { to: '/', label: 'Bosh sahifa', icon: 'home' },
  { to: '/customers', label: 'Xaridorlar', icon: 'users' },
  { to: '/debt/new', label: 'Qarz yozish', icon: 'plus' },
  { to: '/payment/new', label: "To'lov qabul qilish", icon: 'wallet' },
  { to: '/transactions', label: 'Operatsiyalar', icon: 'list' },
  { to: '/reports', label: 'Hisobotlar', icon: 'chart', ownerOnly: true },
  { to: '/staff', label: 'Xodimlar', icon: 'team', ownerOnly: true },
  { to: '/audit', label: 'Audit', icon: 'shield', ownerOnly: true },
  { to: '/settings', label: 'Sozlamalar', icon: 'settings' },
]

function SyncBar() {
  const online = useOnline()
  const queue = useQueue()
  const qc = useQueryClient()
  const pending = queue.filter((q) => !q.error).length
  const failed = queue.filter((q) => q.error).length
  const [syncing, setSyncing] = useState(false)

  const sync = async () => {
    setSyncing(true)
    const sent = await flush()
    setSyncing(false)
    if (sent > 0) qc.invalidateQueries()
  }

  useEffect(() => {
    if (online && pending > 0) void sync()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [online])

  if (online && queue.length === 0) return null
  return (
    <div className={cx('no-print flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2 text-sm', online ? 'bg-amber-50 text-amber-900' : 'bg-slate-800 text-white')}>
      {!online && (
        <span className="flex items-center gap-2">
          <Icon name="cloudOff" className="size-4" /> Internet yo'q — yozuvlar qurilmada saqlanadi va keyin yuboriladi.
        </span>
      )}
      {pending > 0 && <span className="font-medium">{pending} ta operatsiya yuborilmagan</span>}
      {failed > 0 && (
        <NavLink to="/sync" className="font-medium text-red-600 underline">
          {failed} ta operatsiya rad etildi
        </NavLink>
      )}
      {online && pending > 0 && (
        <Button size="sm" variant="secondary" loading={syncing} onClick={sync}>
          <Icon name="refresh" className="size-4" /> Yuborish
        </Button>
      )}
      {queue.length > 0 && (
        <NavLink to="/sync" className="ml-auto underline opacity-80">
          Batafsil
        </NavLink>
      )}
    </div>
  )
}

export function Layout() {
  const { session, logout, isOwner } = useAuth()
  const queue = useQueue()
  const navigate = useNavigate()
  const location = useLocation()
  const [menuOpen, setMenuOpen] = useState(false)
  useEffect(() => setMenuOpen(false), [location.pathname])

  const items = nav.filter((n) => !n.ownerOnly || isOwner)

  const onLogout = async () => {
    if (queue.length > 0 && !confirm(`${queue.length} ta operatsiya hali serverga yuborilmagan. Baribir chiqasizmi?`)) return
    await logout()
    navigate('/login')
  }

  const sidebar = (
    <nav className="flex h-full flex-col">
      <div className="flex items-center gap-2.5 px-5 py-5">
        <img src="/favicon.svg" alt="" className="size-9" />
        <div className="min-w-0">
          <div className="font-semibold leading-tight">QarzDaftar</div>
          <div className="truncate text-xs text-slate-500">{session?.shop?.name}</div>
        </div>
      </div>
      <div className="flex-1 space-y-0.5 overflow-y-auto px-3">
        {items.map((n) => (
          <NavLink
            key={n.to}
            to={n.to}
            end={n.to === '/'}
            className={({ isActive }) =>
              cx(
                'flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors',
                isActive ? 'bg-brand-50 text-brand-800' : 'text-slate-600 hover:bg-slate-100 hover:text-slate-900',
              )
            }
          >
            <Icon name={n.icon} className="size-[18px]" />
            {n.label}
          </NavLink>
        ))}
        {session?.user.is_super_admin && (
          <NavLink to="/admin" className={({ isActive }) => cx('flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium', isActive ? 'bg-brand-50 text-brand-800' : 'text-slate-600 hover:bg-slate-100')}>
            <Icon name="shield" className="size-[18px]" /> Platforma
          </NavLink>
        )}
      </div>
      <div className="border-t border-slate-200 p-3">
        <div className="px-3 pb-2">
          <div className="truncate text-sm font-medium">{session?.user.full_name}</div>
          <div className="text-xs text-slate-500">
            {phone(session?.user.phone)} · {session?.role === 'owner' ? "Do'kon egasi" : session?.role === 'seller' ? 'Sotuvchi' : 'Admin'}
          </div>
        </div>
        <button onClick={onLogout} className="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium text-slate-600 hover:bg-slate-100">
          <Icon name="logout" className="size-[18px]" /> Chiqish
        </button>
      </div>
    </nav>
  )

  const mobileTabs: { to: string; label: string; icon: IconName }[] = [
    { to: '/', label: 'Asosiy', icon: 'home' },
    { to: '/customers', label: 'Xaridorlar', icon: 'users' },
    { to: '/debt/new', label: 'Qarz', icon: 'plus' },
    { to: '/payment/new', label: "To'lov", icon: 'wallet' },
  ]

  return (
    <div className="min-h-screen lg:pl-64">
      <aside className="no-print fixed inset-y-0 left-0 hidden w-64 border-r border-slate-200 bg-white lg:block">{sidebar}</aside>

      {menuOpen && (
        <div className="no-print fixed inset-0 z-40 lg:hidden" onClick={() => setMenuOpen(false)}>
          <div className="absolute inset-0 bg-slate-900/40" />
          <aside className="absolute inset-y-0 left-0 w-72 bg-white shadow-xl" onClick={(e) => e.stopPropagation()}>
            {sidebar}
          </aside>
        </div>
      )}

      <header className="no-print sticky top-0 z-30 flex items-center gap-3 border-b border-slate-200 bg-white/90 px-4 py-3 backdrop-blur lg:hidden">
        <button onClick={() => setMenuOpen(true)} className="rounded-md p-1.5 text-slate-600 hover:bg-slate-100" aria-label="Menyu">
          <Icon name="menu" />
        </button>
        <img src="/favicon.svg" alt="" className="size-7" />
        <span className="truncate font-semibold">{session?.shop?.name ?? 'QarzDaftar'}</span>
      </header>

      <div className="sticky top-[57px] z-20 lg:top-0">
        <SyncBar />
      </div>

      <main className="mx-auto max-w-6xl px-4 pb-24 pt-6 sm:px-6 lg:px-8 lg:pb-10">
        <Outlet />
      </main>

      <nav className="no-print fixed inset-x-0 bottom-0 z-30 grid grid-cols-4 border-t border-slate-200 bg-white pb-[env(safe-area-inset-bottom)] lg:hidden">
        {mobileTabs.map((t) => (
          <NavLink
            key={t.to}
            to={t.to}
            end={t.to === '/'}
            className={({ isActive }) => cx('flex flex-col items-center gap-0.5 py-2 text-[11px] font-medium', isActive ? 'text-brand-700' : 'text-slate-500')}
          >
            <Icon name={t.icon} className="size-5" />
            {t.label}
          </NavLink>
        ))}
      </nav>
    </div>
  )
}
