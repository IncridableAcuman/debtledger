import { expect, test } from '@playwright/test'
import { addDebt, addPayment, api, createCustomer, registerShop, uniq } from './helpers'

test.describe('xaridorlar', () => {
  test('3. yangi xaridor qo\'shish', async ({ page }) => {
    const shop = await registerShop(page.request)
    const name = `Aliyev Sardor ${uniq()}`
    await page.goto('/customers')
    await page.getByRole('button', { name: 'Yangi xaridor' }).click()
    const dialog = page.getByRole('dialog', { name: 'Yangi xaridor' })
    await dialog.getByLabel('Ism-familiya').fill(name)
    await dialog.getByLabel('Telefon raqami').fill('+998 91 234 56 78')
    await dialog.getByLabel('Manzil').fill('Chilonzor 5')
    await dialog.getByRole('button', { name: 'Saqlash' }).click()

    await expect(page).toHaveURL(/\/customers\/[0-9a-f-]{36}$/)
    await expect(page.getByRole('heading', { name })).toBeVisible()
    await expect(page.getByRole('link', { name: '+998 91 234 56 78' })).toBeVisible()

    const list = await api(page.request, shop.token, 'GET', `/customers?q=${encodeURIComponent(name)}`)
    expect(list.total).toBe(1)
    expect(list.items[0].phone).toBe('998912345678')
  })

  test('4. xaridorni ism va telefon bo\'yicha qidirish', async ({ page }) => {
    const shop = await registerShop(page.request)
    const tag = uniq()
    await createCustomer(page.request, shop.token, `Karimova Dilnoza ${tag}`, { phone: '+998 93 111 22 33' })
    await createCustomer(page.request, shop.token, `Toshmatov Bekzod ${tag}`, { phone: '+998 94 555 66 77' })

    await page.goto('/customers')
    const search = page.getByPlaceholder('Ism yoki telefon orqali qidirish')
    const rows = page.locator('ul li a[href^="/customers/"]')

    await search.fill('karimova')
    await expect(rows).toHaveCount(1)
    await expect(rows.first()).toContainText('Karimova Dilnoza')

    await search.fill('555 66')
    await expect(rows).toHaveCount(1)
    await expect(rows.first()).toContainText('Toshmatov Bekzod')

    await search.fill('mavjud-emas-xaridor')
    await expect(page.getByText('Hech narsa topilmadi')).toBeVisible()
  })

  test('5. xaridorni arxivlash (faqat qarz yopilgandan keyin)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const name = `Arxiv ${uniq()}`
    const c = await createCustomer(page.request, shop.token, name)
    await addDebt(page.request, shop.token, c.id, 20000)

    await page.goto(`/customers/${c.id}`)
    const archive = page.getByRole('button', { name: 'Arxivlash' })
    await expect(archive).toBeDisabled() // debt is open

    await addPayment(page.request, shop.token, c.id, 20000)
    await page.reload()
    page.once('dialog', (d) => d.accept())
    await page.getByRole('button', { name: 'Arxivlash' }).click()
    await expect(page.getByText('Arxivlangan')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Arxivdan chiqarish' })).toBeVisible()

    // Gone from the default list, present under «Arxiv».
    await page.goto('/customers')
    await page.getByPlaceholder('Ism yoki telefon orqali qidirish').fill(name)
    await expect(page.getByText('Hech narsa topilmadi')).toBeVisible()
    await page.getByRole('button', { name: 'Arxiv', exact: true }).click()
    await expect(page.locator('ul li a[href^="/customers/"]').filter({ hasText: name })).toHaveCount(1)
  })
})
