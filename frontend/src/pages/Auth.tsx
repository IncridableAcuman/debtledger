import { useState, type FormEvent, type ReactNode } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { LOGIN_NOTICE_KEY, useAuth } from '../lib/auth'
import { Alert, Button, Field, Input } from '../components/ui'

function AuthShell({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <div className="flex min-h-screen">
      <div className="hidden flex-1 flex-col justify-between bg-brand-800 p-10 text-white lg:flex">
        <div className="flex items-center gap-3">
          <img src="/favicon.svg" alt="" className="size-10 rounded-xl ring-2 ring-white/20" />
          <span className="text-xl font-semibold">QarzDaftar</span>
        </div>
        <div className="max-w-md">
          <h2 className="text-3xl font-semibold leading-tight">Qog'oz daftar o'rniga — aniq va xavfsiz elektron hisob</h2>
          <ul className="mt-6 space-y-3 text-brand-100">
            <li>• Har bir xaridorning alohida hisob varag'i</li>
            <li>• Qarz va to'lovlar avtomatik hisoblanadi</li>
            <li>• Hech bir yozuv yo'qolmaydi yoki o'chirilmaydi</li>
            <li>• Internet bo'lmasa ham ishlaydi</li>
          </ul>
        </div>
        <p className="text-sm text-brand-100/70">© {new Date().getFullYear()} QarzDaftar</p>
      </div>
      <div className="flex flex-1 items-center justify-center p-6">
        <div className="w-full max-w-sm">
          <div className="mb-8 flex items-center gap-3 lg:hidden">
            <img src="/favicon.svg" alt="" className="size-10" />
            <span className="text-xl font-semibold">QarzDaftar</span>
          </div>
          <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
          <p className="mb-6 mt-1 text-sm text-slate-500">{subtitle}</p>
          {children}
        </div>
      </div>
    </div>
  )
}

export function LoginPage() {
  const { login } = useAuth()
  const navigate = useNavigate()
  const [phone, setPhone] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)
  const [notice] = useState(() => {
    const n = sessionStorage.getItem(LOGIN_NOTICE_KEY)
    sessionStorage.removeItem(LOGIN_NOTICE_KEY)
    return n
  })

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError('')
    setLoading(true)
    try {
      await login(phone, password)
      navigate('/')
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Xatolik')
    } finally {
      setLoading(false)
    }
  }

  return (
    <AuthShell title="Tizimga kirish" subtitle="Telefon raqamingiz va parolingizni kiriting">
      <form onSubmit={submit} className="space-y-4">
        {notice && <Alert tone="green">{notice}</Alert>}
        <Field label="Telefon raqami">
          <Input type="tel" required autoFocus value={phone} onChange={(e) => setPhone(e.target.value)} placeholder="+998 90 123 45 67" autoComplete="username" />
        </Field>
        <Field label="Parol">
          <Input type="password" required value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" />
        </Field>
        {error && <Alert>{error}</Alert>}
        <Button type="submit" size="lg" className="w-full" loading={loading}>
          Kirish
        </Button>
      </form>
      <p className="mt-6 text-center text-sm text-slate-600">
        Do'koningiz hali ro'yxatdan o'tmaganmi?{' '}
        <Link to="/register" className="font-medium text-brand-700 hover:underline">
          Ro'yxatdan o'tish
        </Link>
      </p>
    </AuthShell>
  )
}

export function RegisterPage() {
  const { register } = useAuth()
  const navigate = useNavigate()
  const [form, setForm] = useState({ shop_name: '', full_name: '', phone: '', password: '' })
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)
  const set = (k: keyof typeof form) => (e: { target: { value: string } }) => setForm({ ...form, [k]: e.target.value })

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError('')
    setLoading(true)
    try {
      await register(form)
      navigate('/')
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Xatolik')
    } finally {
      setLoading(false)
    }
  }

  return (
    <AuthShell title="Do'konni ro'yxatdan o'tkazish" subtitle="Bir daqiqada elektron qarz daftaringizni yarating">
      <form onSubmit={submit} className="space-y-4">
        <Field label="Do'kon nomi">
          <Input required autoFocus value={form.shop_name} onChange={set('shop_name')} placeholder="Baraka oziq-ovqat" />
        </Field>
        <Field label="Ism-familiyangiz">
          <Input required value={form.full_name} onChange={set('full_name')} placeholder="Valiyev Ali" />
        </Field>
        <Field label="Telefon raqami">
          <Input type="tel" required value={form.phone} onChange={set('phone')} placeholder="+998 90 123 45 67" autoComplete="username" />
        </Field>
        <Field label="Parol" hint="Kamida 8 ta belgi">
          <Input type="password" required minLength={8} value={form.password} onChange={set('password')} autoComplete="new-password" />
        </Field>
        {error && <Alert>{error}</Alert>}
        <Button type="submit" size="lg" className="w-full" loading={loading}>
          Ro'yxatdan o'tish
        </Button>
      </form>
      <p className="mt-6 text-center text-sm text-slate-600">
        Hisobingiz bormi?{' '}
        <Link to="/login" className="font-medium text-brand-700 hover:underline">
          Kirish
        </Link>
      </p>
    </AuthShell>
  )
}
