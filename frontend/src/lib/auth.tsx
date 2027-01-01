import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { post, refreshSession, setAccessToken, setOnSessionLost } from './api'
import { clearOfflineData, setQueueUser } from './offline'
import type { Session, Shop } from './types'

interface AuthState {
  session: Session | null
  loading: boolean
  login: (phone: string, password: string) => Promise<void>
  register: (data: { shop_name: string; full_name: string; phone: string; password: string }) => Promise<void>
  logout: () => Promise<void>
  setShop: (shop: Shop) => void
  isOwner: boolean
}

const AuthContext = createContext<AuthState | null>(null)
const OFFLINE_SESSION_KEY = 'qd.lastSession'
/** One-time message shown on the login page (e.g. after a password change). */
export const LOGIN_NOTICE_KEY = 'qd.loginNotice'

export function AuthProvider({ children }: { children: ReactNode }) {
  const [session, setSession] = useState<Session | null>(null)
  const [loading, setLoading] = useState(true)
  const qc = useQueryClient()

  const apply = useCallback((s: (Session & { access_token?: string }) | null) => {
    if (s?.access_token) setAccessToken(s.access_token)
    const clean = s ? { user: s.user, shop: s.shop, role: s.role } : null
    setSession(clean)
    setQueueUser(clean?.user.id ?? null)
    if (clean) localStorage.setItem(OFFLINE_SESSION_KEY, JSON.stringify(clean))
  }, [])

  useEffect(() => {
    setOnSessionLost(() => {
      setAccessToken(null)
      setSession(null)
      localStorage.removeItem(OFFLINE_SESSION_KEY)
    })
    refreshSession().then((s) => {
      if (s) apply(s)
      else if (!navigator.onLine) {
        // Offline start: reuse the last known session so queued work can still be recorded.
        const cached = localStorage.getItem(OFFLINE_SESSION_KEY)
        if (cached) {
          const s = JSON.parse(cached) as Session
          setSession(s)
          setQueueUser(s.user.id)
        }
      }
      setLoading(false)
    })
  }, [apply])

  const login = async (phone: string, password: string) => {
    apply(await post<Session & { access_token: string }>('/auth/login', { phone, password }))
  }
  const register = async (data: { shop_name: string; full_name: string; phone: string; password: string }) => {
    apply(await post<Session & { access_token: string }>('/auth/register', data))
  }
  const logout = async () => {
    try {
      await post('/auth/logout')
    } finally {
      setAccessToken(null)
      setSession(null)
      localStorage.removeItem(OFFLINE_SESSION_KEY)
      clearOfflineData()
      qc.clear()
    }
  }
  const setShop = (shop: Shop) => session && apply({ ...session, shop })

  return (
    <AuthContext.Provider
      value={{ session, loading, login, register, logout, setShop, isOwner: session?.role === 'owner' }}
    >
      {children}
    </AuthContext.Provider>
  )
}

export function useAuth() {
  const ctx = useContext(AuthContext)
  if (!ctx) throw new Error('useAuth outside AuthProvider')
  return ctx
}

