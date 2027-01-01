import { expect, type APIRequestContext, type Page } from '@playwright/test'

let seq = 0
/** Unique suffix so parallel tests never collide. */
export const uniq = () => `${Date.now().toString(36)}${(seq++).toString(36)}${Math.random().toString(36).slice(2, 6)}`

export function randomPhone() {
  return `99890${String(Math.floor(Math.random() * 1e7)).padStart(7, '0')}`
}

/** `50000` -> `50 000 so'm`, the way the UI renders money. */
export const som = (n: number) => `${n.toLocaleString('en-US').replace(/,/g, ' ')} so'm`

export interface Shop {
  phone: string
  password: string
  token: string
  shopName: string
}

/**
 * Registers a fresh shop through the API. With `page.request` the refresh cookie lands in the
 * browser context, so the next page load is already logged in.
 */
export async function registerShop(request: APIRequestContext): Promise<Shop> {
  const phone = randomPhone()
  const password = 'parol1234'
  const shopName = `E2E do'kon ${uniq()}`
  const res = await request.post('/api/auth/register', {
    data: { shop_name: shopName, full_name: 'Ega Egayev', phone, password },
  })
  expect(res.status(), await res.text()).toBe(200)
  const body = await res.json()
  return { phone, password, token: body.access_token, shopName }
}

export async function api<T = any>(
  request: APIRequestContext,
  token: string,
  method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE',
  path: string,
  data?: unknown,
): Promise<T> {
  const res = await request.fetch(`/api${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}` },
    data,
  })
  expect(res.ok(), `${method} ${path} -> ${res.status()} ${await res.text()}`).toBeTruthy()
  return res.json()
}

export async function createCustomer(request: APIRequestContext, token: string, name: string, extra: Record<string, unknown> = {}) {
  return api<{ id: string; share_token: string }>(request, token, 'POST', '/customers', { full_name: name, ...extra })
}

export async function addDebt(request: APIRequestContext, token: string, customerId: string, amount: number, extra: Record<string, unknown> = {}) {
  return api<{ id: string }>(request, token, 'POST', '/transactions/debt', { customer_id: customerId, amount, ...extra })
}

export async function addPayment(request: APIRequestContext, token: string, customerId: string, amount: number) {
  return api<{ id: string }>(request, token, 'POST', '/transactions/payment', { customer_id: customerId, amount, method: 'cash' })
}

/** Creates a seller in the shop; returns the seller's credentials. */
export async function createSeller(request: APIRequestContext, ownerToken: string) {
  const phone = randomPhone()
  const password = 'sotuvchi123'
  const name = `Sotuvchi ${uniq()}`
  await api(request, ownerToken, 'POST', '/staff', { full_name: name, phone, password })
  return { phone, password, name }
}

export async function loginViaUi(page: Page, phone: string, password: string) {
  await page.goto('/login')
  await page.getByLabel('Telefon raqami').fill(phone)
  await page.getByLabel('Parol').fill(password)
  await page.getByRole('button', { name: 'Kirish' }).click()
  await expect(page.getByRole('button', { name: 'Chiqish' })).toBeVisible()
}

/** Current balance as the server sees it (source of truth for assertions). */
export async function balance(request: APIRequestContext, token: string, customerId: string) {
  const c = await api<{ balance: number }>(request, token, 'GET', `/customers/${customerId}`)
  return c.balance
}
