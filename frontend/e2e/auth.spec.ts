import { expect, test } from '@playwright/test'
import { loginViaUi, registerShop } from './helpers'

test.describe('autentifikatsiya', () => {
  test('1. login: to\'g\'ri parol bilan kiradi, noto\'g\'risi rad etiladi', async ({ page, playwright, baseURL }) => {
    // Register with a separate request context, so the browser starts logged out.
    const ctx = await playwright.request.newContext({ baseURL })
    const shop = await registerShop(ctx)
    await ctx.dispose()

    await page.goto('/')
    await expect(page).toHaveURL(/\/login$/)

    await page.getByLabel('Telefon raqami').fill(shop.phone)
    await page.getByLabel('Parol').fill('notogri-parol')
    await page.getByRole('button', { name: 'Kirish' }).click()
    await expect(page.getByText("Telefon raqami yoki parol noto'g'ri")).toBeVisible()

    await loginViaUi(page, shop.phone, shop.password)
    await expect(page).toHaveURL(/\/$/)
    await expect(page.getByText(shop.shopName).first()).toBeVisible()
  })

  test('2. logout: sessiya yopiladi va sahifa yangilanganda qaytmaydi', async ({ page }) => {
    await registerShop(page.request)
    await page.goto('/')
    await expect(page.getByRole('button', { name: 'Chiqish' })).toBeVisible()

    await page.getByRole('button', { name: 'Chiqish' }).click()
    await expect(page).toHaveURL(/\/login$/)

    // The refresh cookie was revoked server-side: a reload must not restore the session.
    await page.reload()
    await expect(page).toHaveURL(/\/login$/)
    const refresh = await page.request.post('/api/auth/refresh')
    expect(refresh.status()).toBe(401)
  })
})
