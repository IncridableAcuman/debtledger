import { expect, test } from '@playwright/test'
import { addPayment, api, createCustomer, createSeller, registerShop, som, uniq } from './helpers'

test('17. xaridorning ochiq hisob varag\'i: izoh va xodim ismlari ko\'rinmaydi; havola yangilansa eskisi ishlamaydi', async ({
  page,
  playwright,
  baseURL,
}) => {
  const ctx = await playwright.request.newContext({ baseURL })
  const shop = await registerShop(ctx)
  const seller = await createSeller(ctx, shop.token)
  const name = `Ochiq ${uniq()}`
  const c = await createCustomer(ctx, shop.token, name, { note: 'MAXFIY-XARIDOR-IZOHI' })
  await api(ctx, shop.token, 'POST', '/transactions/debt', {
    customer_id: c.id,
    items: [{ name: 'Guruch', quantity: '3', unit: 'kg', unit_price: 14000 }],
    note: 'MAXFIY-OPERATSIYA-IZOHI',
  })
  await addPayment(ctx, shop.token, c.id, 12000)
  const detail = await api(ctx, shop.token, 'GET', `/customers/${c.id}`)
  const token = detail.share_token as string
  expect(token.length).toBeGreaterThanOrEqual(32)

  // Opened by the customer: not logged in at all.
  await page.goto(`/s/${token}`)
  await expect(page.getByRole('heading', { name })).toBeVisible()
  await expect(page.getByText(shop.shopName)).toBeVisible()
  await expect(page.getByText('Sizning qarzingiz')).toBeVisible()
  await expect(page.getByText(som(30000)).first()).toBeVisible()
  await expect(page.getByText('Guruch')).toBeVisible()
  const text = await page.locator('body').innerText()
  for (const secret of ['MAXFIY-XARIDOR-IZOHI', 'MAXFIY-OPERATSIYA-IZOHI', 'Ega Egayev', seller.name]) {
    expect(text).not.toContain(secret)
  }
  const raw = await (await page.request.get(`/api/public/statement/${token}`)).text()
  for (const secret of ['MAXFIY', 'Ega Egayev', 'created_by', 'note', '"id"']) {
    expect(raw).not.toContain(secret)
  }

  // The owner regenerates the link: the old one stops working.
  await api(ctx, shop.token, 'POST', `/customers/${c.id}/share-token`)
  expect((await page.request.get(`/api/public/statement/${token}`)).status()).toBe(404)
  await page.reload()
  await expect(page.getByRole('heading', { name })).toHaveCount(0)
  await ctx.dispose()
})
