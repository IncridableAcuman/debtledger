export type Role = 'owner' | 'seller'

export interface User {
  id: string
  full_name: string
  phone: string
  is_super_admin: boolean
}

export interface Shop {
  id: string
  name: string
  address: string | null
  phone: string | null
  plan: string
  is_active: boolean
  tg_notify_transactions: boolean
  tg_reminders_enabled: boolean
  tg_reminder_days: number
  tg_daily_summary: boolean
}

export interface TelegramStatus {
  enabled: boolean
  bot_username: string | null
  linked: boolean
}

export interface Session {
  user: User
  shop: Shop | null
  role: Role | null
}

export interface Customer {
  id: string
  full_name: string
  phone: string | null
  address: string | null
  note: string | null
  balance: number
  archived: boolean
  overdue: boolean
  telegram_linked: boolean
  oldest_due_date: string | null
  last_activity: string | null
  created_at: string
}

export interface CustomerDetail extends Customer {
  share_token: string | null
  telegram_url: string | null
  total_debt: number
  total_paid: number
}

export type TxKind = 'debt' | 'payment' | 'reversal'
export type PaymentMethod = 'cash' | 'card' | 'transfer' | 'other'

export interface TxItem {
  id: string
  name: string
  quantity: string
  unit: string | null
  unit_price: number
  total: number
}

export interface Transaction {
  id: string
  customer_id: string
  customer_name: string
  kind: TxKind
  amount: number
  delta: number
  balance_after: number
  payment_method: PaymentMethod | null
  note: string | null
  due_date: string | null
  reverses_id: string | null
  reversed: boolean
  client_id: string | null
  created_by: string
  created_by_name: string
  created_at: string
  items: TxItem[]
}

export interface Page<T> {
  items: T[]
  total: number
}

export interface DashboardStats {
  total_debt: number
  today_debt: number
  today_paid: number
  customers_total: number
  debtors_count: number
  overdue_count: number
  overdue_amount: number
}
