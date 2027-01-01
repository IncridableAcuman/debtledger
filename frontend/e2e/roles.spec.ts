import { expect, test } from '@playwright/test'
import { addDebt, api, createCustomer, createSeller, loginViaUi, randomPhone, registerShop, uniq } from './helpers'

test.describe('rollar va huquqlar', () => {
  test('14. egasi sotuvchi qo\'shadi, u kiradi; o\'chirilgan sotuvchi kira olmaydi', async ({ page, browser }) => {
    await registerShop(page.request)
    const phone = randomPhone()
    const name = `Sotuvchi ${uniq()}`
    await page.goto('/staff')
    await page.getByRole('button', { name: "Sotuvchi qo'shish" }).click()
    const dialog = page.getByRole('dialog', { name: 'Yangi sotuvchi' })
    await dialog.getByLabel('Ism-familiya').fill(name)
    await dialog.getByLabel('Telefon raqami').fill(phone)
    await dialog.getByLabel('Vaqtinchalik parol').fill('sotuvchi123')
    await dialog.getByRole('button', { name: "Qo'shish" }).click()
    const row = page.locator('li').filter({ hasText: name })
    await expect(row).toContainText('Sotuvchi')

    // The seller logs in (own browser context).
    const sellerCtx = await browser.newContext()
    const sellerPage = await sellerCtx.newPage()
    await loginViaUi(sellerPage, phone, 'sotuvchi123')

    // Owner deactivates the seller: the seller's open session stops working immediately.
    page.once('dialog', (d) => d.accept())
    await row.getByRole('button', { name: "O'chirish", exact: true }).click()
    await expect(row).toContainText('Faol emas')
    await sellerPage.goto('/customers')
    await expect(sellerPage).toHaveURL(/\/login$/)
    await sellerPage.getByLabel('Telefon raqami').fill(phone)
    await sellerPage.getByLabel('Parol').fill('sotuvchi123')
    await sellerPage.getByRole('button', { name: 'Kirish' }).click()
    await expect(sellerPage.getByText('Hisobingiz bloklangan')).toBeVisible()
    await sellerCtx.close()
  })

  test('15. faqat egasi uchun sahifalar sotuvchiga ko\'rinmaydi', async ({ page, playwright, baseURL }) => {
    const ctx = await playwright.request.newContext({ baseURL })
    const shop = await registerShop(ctx)
    const seller = await createSeller(ctx, shop.token)
    await ctx.dispose()

    await loginViaUi(page, seller.phone, seller.password)
    const nav = page.getByRole('navigation').first()
    await expect(nav.getByRole('link', { name: 'Xaridorlar' })).toBeVisible()
    for (const label of ['Hisobotlar', 'Xodimlar', 'Audit']) {
      await expect(page.getByRole('link', { name: label })).toHaveCount(0)
    }
    for (const path of ['/reports', '/staff', '/audit']) {
      await page.goto(path)
      await expect(page).toHaveURL(/\/$/)
    }
  })

  test('16. sotuvchi cheklovlari: bekor qilish, arxiv, havola yo\'q; jurnalda faqat o\'zi', async ({ page, playwright, baseURL }) => {
    const ctx = await playwright.request.newContext({ baseURL })
    const shop = await registerShop(ctx)
    const seller = await createSeller(ctx, shop.token)
    const c = await createCustomer(ctx, shop.token, `Cheklov ${uniq()}`)
    await addDebt(ctx, shop.token, c.id, 10000, { note: 'egasi yozdi' })
    await ctx.dispose()

    await loginViaUi(page, seller.phone, seller.password)
    await page.goto(`/customers/${c.id}`)
    const row = page.locator('.print-area ul > li').first()
    await row.getByRole('button').first().click()
    await expect(row.getByRole('button', { name: 'Chek' })).toBeVisible()
    await expect(row.getByRole('button', { name: 'Bekor qilish' })).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Arxivlash' })).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Xaridorga havola yuborish' })).toHaveCount(0)

    // Journal: the owner's operation is not listed for the seller.
    await page.goto('/transactions')
    await expect(page.getByText('egasi yozdi')).toHaveCount(0)

    // The API enforces the same rules (not just hidden buttons).
    const sellerSession = await page.request.post('/api/auth/refresh')
    const token = (await sellerSession.json()).access_token as string
    const txs = await api(page.request, token, 'GET', `/customers/${c.id}/transactions`)
    const reverse = await page.request.post(`/api/transactions/${txs[0].id}/reverse`, {
      headers: { Authorization: `Bearer ${token}` },
      data: { reason: 'urinish' },
    })
    expect(reverse.status()).toBe(403)
    const report = await page.request.get('/api/reports/summary', { headers: { Authorization: `Bearer ${token}` } })
    expect(report.status()).toBe(403)
    const detail = await api(page.request, token, 'GET', `/customers/${c.id}`)
    expect(detail.share_token).toBeNull()
  })
})
