import { expect, test } from '@playwright/test'
import { addDebt, addPayment, api, balance, createCustomer, registerShop, som, uniq } from './helpers'

test.describe('qarz va to\'lovlar', () => {
  test('6. umumiy summa bilan qarz yozish', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Summa ${uniq()}`)
    await page.goto(`/debt/new?customer=${c.id}`)
    await page.getByLabel('Qarz summasi').fill('75000')
    await page.getByRole('button', { name: 'Qarzni yozish' }).click()
    await expect(page.getByRole('heading', { name: 'Qarz yozildi' })).toBeVisible()
    await expect(page.getByText(som(75000)).first()).toBeVisible()
    expect(await balance(page.request, shop.token, c.id)).toBe(75000)
  })

  test('7. mahsulotlar bilan qarz yozish (jami serverda hisoblanadi)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Mahsulot ${uniq()}`)
    await page.goto(`/debt/new?customer=${c.id}`)
    await page.getByRole('button', { name: 'Mahsulotlar bilan' }).click()

    await page.getByPlaceholder('Mahsulot 1').fill('Un')
    const row1 = page.getByPlaceholder('Mahsulot 1').locator('..')
    await row1.locator('input[inputmode="decimal"]').fill('1,5')
    await row1.getByPlaceholder('Narx').fill('15000')

    await page.getByRole('button', { name: "Mahsulot qo'shish" }).click()
    await page.getByPlaceholder('Mahsulot 2').fill('Shakar')
    const row2 = page.getByPlaceholder('Mahsulot 2').locator('..')
    await row2.locator('input[inputmode="decimal"]').fill('2')
    await row2.getByPlaceholder('Narx').fill('12000')

    // 1.5 × 15 000 + 2 × 12 000 = 46 500
    await expect(page.getByText(`+${som(46500)}`)).toBeVisible()
    await page.getByRole('button', { name: 'Qarzni yozish' }).click()
    await expect(page.getByRole('heading', { name: 'Qarz yozildi' })).toBeVisible()

    const history = await api(page.request, shop.token, 'GET', `/customers/${c.id}/transactions`)
    expect(history).toHaveLength(1)
    expect(history[0].amount).toBe(46500)
    expect(history[0].items.map((i: { name: string; total: number }) => [i.name, i.total])).toEqual([
      ['Un', 22500],
      ['Shakar', 24000],
    ])
  })

  test('8. qisman to\'lov', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Qisman ${uniq()}`)
    await addDebt(page.request, shop.token, c.id, 100000)
    await page.goto(`/payment/new?customer=${c.id}`)
    await page.getByLabel("To'lov summasi").fill('40000')
    const card = page.getByRole('group', { name: "To'lov turi" }).getByRole('button', { name: 'Plastik karta' })
    await card.click()
    await expect(card).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByText('Qolgan qarz').locator('..')).toContainText('60 000')
    await page.getByRole('button', { name: "To'lovni qabul qilish" }).click()
    await expect(page.getByRole('heading', { name: "To'lov qabul qilindi" })).toBeVisible()
    expect(await balance(page.request, shop.token, c.id)).toBe(60000)
    const [payment] = await api(page.request, shop.token, 'GET', `/customers/${c.id}/transactions`)
    expect(payment).toMatchObject({ kind: 'payment', amount: 40000, payment_method: 'card' })
  })

  test('9. qarzdan oshgan to\'lov rad etiladi (UI va server)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Oshiqcha ${uniq()}`)
    await addDebt(page.request, shop.token, c.id, 50000)
    await page.goto(`/payment/new?customer=${c.id}`)

    // UI guard: more than the debt cannot be submitted.
    await page.getByLabel("To'lov summasi").fill('60000')
    await expect(page.getByRole('button', { name: "To'lovni qabul qilish" })).toBeDisabled()

    // Server guard: the debt shrinks elsewhere (another seller) after the page loaded;
    // the now-too-large payment is rejected by the server and shown to the user.
    await page.getByLabel("To'lov summasi").fill('30000')
    await addPayment(page.request, shop.token, c.id, 40000) // balance is now 10 000
    await page.getByRole('button', { name: "To'lovni qabul qilish" }).click()
    await expect(page.getByText("To'lov summasi qarzdan oshib ketdi")).toBeVisible()
    expect(await balance(page.request, shop.token, c.id)).toBe(10000)
  })

  test('10. operatsiyalar tarixi', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Tarix ${uniq()}`)
    await addDebt(page.request, shop.token, c.id, 30000, { note: 'Non va sut' })
    await addDebt(page.request, shop.token, c.id, 20000)
    await addPayment(page.request, shop.token, c.id, 15000)

    await page.goto(`/customers/${c.id}`)
    const history = page.locator('.print-area ul > li')
    await expect(history).toHaveCount(3)
    // Newest first, with running balance.
    await expect(history.nth(0)).toContainText("To'lov")
    await expect(history.nth(0)).toContainText('Qoldiq: 35 000')
    await expect(history.nth(2)).toContainText('Non va sut')
    await expect(history.nth(2)).toContainText('Qoldiq: 30 000')

    // Shop-wide journal shows them too.
    await page.goto('/transactions')
    await expect(page.locator('ul > li').filter({ hasText: 'Tarix' })).toHaveCount(3)
  })

  test('11. operatsiyani bekor qilish (teskari yozuv)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const c = await createCustomer(page.request, shop.token, `Bekor ${uniq()}`)
    await addDebt(page.request, shop.token, c.id, 45000)

    await page.goto(`/customers/${c.id}`)
    const row = page.locator('.print-area ul > li').first()
    await row.getByRole('button').first().click()
    await row.getByRole('button', { name: 'Bekor qilish' }).click()
    const dialog = page.getByRole('dialog', { name: 'Operatsiyani bekor qilish' })
    await dialog.getByLabel('Sabab').fill('Summa xato kiritildi')
    await dialog.getByRole('button', { name: 'Bekor qilish' }).click()
    await expect(dialog).toBeHidden()

    const history = page.locator('.print-area ul > li')
    await expect(history).toHaveCount(2)
    await expect(history.nth(1)).toContainText('Bekor qilingan')
    expect(await balance(page.request, shop.token, c.id)).toBe(0)

    // The original row is kept (immutable ledger) and flagged.
    const rows = await api(page.request, shop.token, 'GET', `/customers/${c.id}/transactions`)
    expect(rows.map((r: { kind: string; reversed: boolean }) => [r.kind, r.reversed])).toEqual([
      ['reversal', false],
      ['debt', true],
    ])
  })
})
