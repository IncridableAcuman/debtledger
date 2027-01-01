import { readFile } from 'node:fs/promises'
import { expect, test } from '@playwright/test'
import { addDebt, addPayment, createCustomer, registerShop, som, uniq } from './helpers'

test.describe('hisobotlar', () => {
  test('12. hisobot jami ko\'rsatkichlari', async ({ page }) => {
    const shop = await registerShop(page.request)
    const a = await createCustomer(page.request, shop.token, `Katta qarzdor ${uniq()}`)
    const b = await createCustomer(page.request, shop.token, `Kichik qarzdor ${uniq()}`)
    await addDebt(page.request, shop.token, a.id, 120000)
    await addDebt(page.request, shop.token, b.id, 30000)
    await addPayment(page.request, shop.token, a.id, 20000)

    await page.goto('/reports')
    await expect(page.getByText('Berilgan qarz').locator('..')).toContainText(som(150000))
    await expect(page.getByText('Qaytarilgan').locator('..')).toContainText(som(20000))
    await expect(page.getByText('Farq').locator('..')).toContainText(som(130000))
    const top = page.getByRole('heading', { name: 'Eng katta qarzdorlar' }).locator('..')
    await expect(top).toContainText('Katta qarzdor')
    await expect(top).toContainText('Kichik qarzdor')
  })

  test('13. CSV eksport (operatsiyalar va xaridorlar)', async ({ page }) => {
    const shop = await registerShop(page.request)
    const name = `Eksport; "xaridor" ${uniq()}`
    const c = await createCustomer(page.request, shop.token, name)
    await addDebt(page.request, shop.token, c.id, 64000, { note: '=HYPERLINK("x")' })

    await page.goto('/reports')
    const [tx] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: 'Operatsiyalar (tanlangan davr)' }).click(),
    ])
    expect(tx.suggestedFilename()).toMatch(/^operatsiyalar_\d{4}-\d{2}-\d{2}_\d{4}-\d{2}-\d{2}\.csv$/)
    const txCsv = await readFile((await tx.path())!, 'utf8')
    expect(txCsv.charCodeAt(0)).toBe(0xfeff) // BOM for Excel
    expect(txCsv).toContain('Sana;Xaridor;Telefon;Operatsiya;Summa')
    expect(txCsv).toContain(`"Eksport; ""xaridor""`) // quoted + escaped
    expect(txCsv).toContain(';64000;')
    expect(txCsv).toContain(`"'=HYPERLINK(""x"")"`) // formula injection neutralised

    const [cu] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: 'Xaridorlar va qarzlar' }).click(),
    ])
    expect(cu.suggestedFilename()).toBe('xaridorlar.csv')
    const cuCsv = await readFile((await cu.path())!, 'utf8')
    expect(cuCsv).toContain('Xaridor;Telefon;Manzil;Qarz;Holat')
    expect(cuCsv).toContain(';64000;Faol')
  })
})
