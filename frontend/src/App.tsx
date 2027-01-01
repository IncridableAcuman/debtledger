import type { ReactNode } from 'react'
import { Navigate, Route, Routes } from 'react-router-dom'
import { useAuth } from './lib/auth'
import { Layout } from './components/Layout'
import { Empty, PageLoader } from './components/ui'
import { LoginPage, RegisterPage } from './pages/Auth'
import { DashboardPage } from './pages/Dashboard'
import { CustomersPage } from './pages/Customers'
import { CustomerDetailPage } from './pages/CustomerDetail'
import { NewDebtPage } from './pages/NewDebt'
import { NewPaymentPage } from './pages/NewPayment'
import { TransactionsPage } from './pages/Transactions'
import { ReportsPage } from './pages/Reports'
import { StaffPage } from './pages/Staff'
import { AuditPage } from './pages/Audit'
import { SettingsPage } from './pages/Settings'
import { AdminPage } from './pages/Admin'
import { PublicStatementPage } from './pages/PublicStatement'
import { ReceiptPage } from './pages/Receipt'
import { SyncPage } from './pages/Sync'

function RequireAuth({ children }: { children: ReactNode }) {
  const { session, loading } = useAuth()
  if (loading) return <PageLoader />
  if (!session) return <Navigate to="/login" replace />
  return <>{children}</>
}

function GuestOnly({ children }: { children: ReactNode }) {
  const { session, loading } = useAuth()
  if (loading) return <PageLoader />
  if (session) return <Navigate to="/" replace />
  return <>{children}</>
}

function OwnerOnly({ children }: { children: ReactNode }) {
  const { isOwner } = useAuth()
  return isOwner ? <>{children}</> : <Navigate to="/" replace />
}

function SuperAdminOnly({ children }: { children: ReactNode }) {
  const { session } = useAuth()
  return session?.user.is_super_admin ? <>{children}</> : <Navigate to="/" replace />
}

/** Shop pages need a shop; a platform admin without one lands on /admin. */
function ShopHome() {
  const { session } = useAuth()
  if (!session?.shop) return session?.user.is_super_admin ? <Navigate to="/admin" replace /> : <Empty title="Siz hech qaysi do'konga biriktirilmagansiz" />
  return <DashboardPage />
}

export default function App() {
  return (
    <Routes>
      <Route path="/login" element={<GuestOnly><LoginPage /></GuestOnly>} />
      <Route path="/register" element={<GuestOnly><RegisterPage /></GuestOnly>} />
      <Route path="/s/:token" element={<PublicStatementPage />} />
      <Route element={<RequireAuth><Layout /></RequireAuth>}>
        <Route index element={<ShopHome />} />
        <Route path="customers" element={<CustomersPage />} />
        <Route path="customers/:id" element={<CustomerDetailPage />} />
        <Route path="debt/new" element={<NewDebtPage />} />
        <Route path="payment/new" element={<NewPaymentPage />} />
        <Route path="transactions" element={<TransactionsPage />} />
        <Route path="receipt/:id" element={<ReceiptPage />} />
        <Route path="sync" element={<SyncPage />} />
        <Route path="settings" element={<SettingsPage />} />
        <Route path="reports" element={<OwnerOnly><ReportsPage /></OwnerOnly>} />
        <Route path="staff" element={<OwnerOnly><StaffPage /></OwnerOnly>} />
        <Route path="audit" element={<OwnerOnly><AuditPage /></OwnerOnly>} />
        <Route path="admin" element={<SuperAdminOnly><AdminPage /></SuperAdminOnly>} />
        <Route path="*" element={<Empty title="Sahifa topilmadi" />} />
      </Route>
    </Routes>
  )
}
