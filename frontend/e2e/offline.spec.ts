import { expect, test, type Page } from '@playwright/test'
import { addDebt, api, balance, createCustomer, registerShop, uniq } from './helpers'

const pendingBanner = (page: Page) => page.getByText(/ta operatsiya yuborilmagan/)

async function queueDebtOffline(page: Page, customerId: string, amount: number) {
  await page.goto(`/debt/new?customer=${customerId}`)
  // Wait until the preselected customer is loaded while still online.
  await expect(page.getByRole('button', { name: 'Qarzni yozish' })).toBeVisible()
  await page.getByLabel('Qarz summasi').fill(String(amount))
  await page.context().setOffline(true)
  await page.getByRole('button', { name: 'Qarzni yozish' }).click()
  await expect(page.getByRole('heading', { name: 'Qurilmada saqlandi' })).toBeVisible()
}

test.describe('offline rejim', () => {
  test('18. internet yo\'qligida qarz qurilmada saqlanadi', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Offline ${uniq()}`)
    await page.goto('/customers') // warm the customer cache
    await queueDebtOffline(page, c.id, 33000)

    await expect(page.getByText("Internet yo'q")).toBeVisible()
    await expect(pendingBanner(page)).toContainText('1 ta operatsiya yuborilmagan')
    const queue = await page.evaluate(() => JSON.parse(localStorage.getItem('qd.offlineQueue') || '[]'))
    expect(queue).toHaveLength(1)
    expect(queue[0]).toMatchObject({ kind: 'debt', amount: 33000 })
    expect(queue[0].client_id).toMatch(/^[0-9a-f-]{36}$/)
    await page.context().setOffline(false)
  })

  test('19. aloqa tiklanganda avtomatik sinxronlash', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Sinxron ${uniq()}`)
    await queueDebtOffline(page, c.id, 21000)
    expect(await balance(page.request, shop.token, c.id)).toBe(0)

    await page.context().setOffline(false)
    await expect(pendingBanner(page)).toHaveCount(0)
    await expect.poll(() => balance(page.request, shop.token, c.id)).toBe(21000)
    expect(await page.evaluate(() => localStorage.getItem('qd.offlineQueue'))).toBe('[]')
  })

  test('20. takroriy sinxronlash dublikat yaratmaydi (javob yo\'qolgan holat)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Dublikat ${uniq()}`)
    await addDebt(page.request, shop.token, c.id, 50000)
    await page.goto(`/payment/new?customer=${c.id}`)
    await expect(page.getByRole('button', { name: "To'lovni qabul qilish" })).toBeVisible()
    await page.getByLabel("To'lov summasi").fill('20000')

    // The request reaches the server and is recorded, but the response is lost on the way back
    // (connection dropped). The app sees a network error and queues the payment.
    let delivered = 0
    await page.route('**/api/transactions/payment', async (route) => {
      await route.fetch() // server processes it
      delivered++
      await page.context().setOffline(true)
      await route.abort('internetdisconnected')
    })
    await page.getByRole('button', { name: "To'lovni qabul qilish" }).click()
    await expect(page.getByRole('heading', { name: 'Qurilmada saqlandi' })).toBeVisible()
    expect(delivered).toBe(1)
    expect(await balance(page.request, shop.token, c.id)).toBe(30000)
    await page.unroute('**/api/transactions/payment')

    // Back online: the queued copy is replayed with the same client_id and deduplicated.
    await page.context().setOffline(false)
    await expect(pendingBanner(page)).toHaveCount(0)
    await expect.poll(() => page.evaluate(() => localStorage.getItem('qd.offlineQueue'))).toBe('[]')
    expect(await balance(page.request, shop.token, c.id)).toBe(30000)
    const history = await api(page.request, shop.token, 'GET', `/customers/${c.id}/transactions`)
    expect(history.filter((t: { kind: string }) => t.kind === 'payment')).toHaveLength(1)
  })
})

test('21. sessiya tugagan bo\'lsa navbat "rad etildi" deb belgilanmaydi va qayta kirgach yuboriladi', async ({ page }) => {
  const shop = await registerShop(page.request)
  const c = await createCustomer(page.request, shop.token, `Sessiya ${uniq()}`)
  await queueDebtOffline(page, c.id, 17000)

  // While offline the session dies (e.g. the password was changed on another device).
  // The sync request is answered 401 and the refresh cookie is revoked, then the network returns.
  let rejected = 0
  await page.route('**/api/transactions/debt', (route) => {
    rejected++
    return route.fulfill({ status: 401, json: { error: { code: 'unauthorized', message: 'x' } } })
  })
  expect((await page.request.post('/api/auth/logout')).ok()).toBeTruthy()
  await page.context().setOffline(false)
  await expect(page).toHaveURL(/\/login$/)
  expect(rejected).toBe(1)
  const queue = await page.evaluate(() => JSON.parse(localStorage.getItem('qd.offlineQueue') || '[]'))
  expect(queue).toHaveLength(1)
  expect(queue[0].error).toBeUndefined()
  await page.unroute('**/api/transactions/debt')

  // Logging in again sends it.
  await page.getByLabel('Telefon raqami').fill(shop.phone)
  await page.getByLabel('Parol').fill(shop.password)
  await page.getByRole('button', { name: 'Kirish' }).click()
  await expect.poll(() => balance(page.request, shop.token, c.id)).toBe(17000)
  await expect.poll(() => page.evaluate(() => localStorage.getItem('qd.offlineQueue'))).toBe('[]')
})
