import { readFile } from 'node:fs/promises'
import { expect, test, type Browser, type Page } from '@playwright/test'

// HR's account from `crewvana seed`. The server must send no email, so the invitation link is shown.
const hrEmail = 'hr@example.com'
const password = process.env.E2E_PASSWORD ?? ''

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })

/** A person in a browser of their own. */
const visitor = async (browser: Browser) => (await browser.newContext()).newPage()

async function signIn(page: Page) {
  expect(password, 'set E2E_PASSWORD to the seed\'s password').toBeTruthy()
  await page.goto('/login')
  await page.getByLabel('Email').fill(hrEmail)
  await page.getByLabel('Password', { exact: true }).fill(password)
  await button(page, 'Sign in').click()
  await expect(page.getByRole('navigation')).toBeVisible()
}

test('invite, request leave, approve, finalize payroll, download the payslip', async ({ browser }) => {
  const run = Date.now()
  const name = `Flow Person ${run}`
  const [hr, person] = [await visitor(browser), await visitor(browser)]

  await signIn(hr)
  await hr.goto('/people/new')
  await hr.getByLabel('Full name').fill(name)
  await hr.getByLabel('Work email').fill(`flow-${run}@example.com`)
  // Filled in with today, as the company counts it.
  const today = await hr.getByLabel('Hire date').inputValue()
  await hr.getByLabel(/^Monthly salary/).fill('12000')
  await button(hr, 'Save').click()
  await hr.waitForURL(/\/people\/[0-9a-f-]{36}$/)
  await button(hr, 'Invite').click()
  const link = (await hr.getByRole('dialog').getByText(/\/accept\//).textContent()) ?? ''

  // The link starts with APP_URL, which need not be how this browser reaches the server.
  await person.goto(new URL(link).pathname)
  await person.getByLabel('New password').fill('flow-password-1')
  await button(person, 'Set password and sign in').click()
  await expect(person.getByRole('navigation')).toBeVisible()

  // The next working day of the seeded week, Sunday to Thursday.
  const day = new Date(`${today}T00:00:00Z`)
  do day.setUTCDate(day.getUTCDate() + 1)
  while (day.getUTCDay() > 4)
  const off = day.toISOString().slice(0, 10)
  await person.goto('/leave')
  await button(person, 'Request leave').click()
  await person.getByLabel('Leave type').selectOption({ label: 'Sick leave' })
  await person.getByLabel('First day').fill(off)
  await person.getByLabel('Last day').fill(off)
  await button(person, 'Send request').click()
  // The balances above the requests use the same words, so look at the request.
  const request = person.getByRole('listitem').filter({ hasText: 'Sick leave' })
  await expect(request.getByText('Waiting for approval')).toBeVisible()

  await hr.goto('/leave')
  await hr.getByRole('button', { name: new RegExp(`^Approve: ${name},`) }).click()
  await hr.getByRole('dialog').getByRole('button', { name: 'Approve', exact: true }).click()
  await expect(hr.getByRole('button', { name: new RegExp(`^Approve: ${name},`) })).toHaveCount(0)
  await person.reload()
  await expect(request.getByText('Approved', { exact: true })).toBeVisible()

  // The seed's draft, calculated again so that the newcomer is in it.
  await hr.goto('/payroll')
  await hr.getByRole('link', { name: /Draft/ }).click()
  await button(hr, 'Recalculate').click()
  await expect(hr.getByText(name)).toBeVisible()
  await button(hr, 'Finalize').click()
  await hr.getByRole('dialog').getByRole('button', { name: 'Finalize', exact: true }).click()
  await expect(hr.getByText('Finalized', { exact: true })).toBeVisible()

  await person.goto('/payslips')
  await person.locator('summary').first().click()
  const downloading = person.waitForEvent('download')
  await person.getByRole('button', { name: /^Download PDF/ }).click()
  const download = await downloading
  expect(download.suggestedFilename()).toMatch(/^payslip-\d{4}-\d{2}\.pdf$/)
  const file = await readFile(await download.path())
  expect(file.subarray(0, 5).toString()).toBe('%PDF-')
})

test('the home page in Arabic', async ({ page }) => {
  await signIn(page)
  await button(page, 'العربية').click()
  await expect(page.locator('html')).toHaveAttribute('dir', 'rtl')
  await expect(page.locator('html')).toHaveAttribute('lang', 'ar')
  await expect(page.getByRole('heading', { name: 'هذا الأسبوع' })).toBeVisible()
  // The seed leaves requests waiting, so the list of approvals is on the page too.
  await expect(page.getByRole('heading', { name: 'بانتظار قرارك' })).toBeVisible()
  // No key shown in place of its translation, and no unfilled {value}.
  await expect(page.locator('body')).not.toContainText(/[a-z]_[a-z]|\{\w+\}/)
})

test('another person signs in from a second tab', async ({ context }) => {
  const [first, second] = [await context.newPage(), await context.newPage()]
  await signIn(first)
  await first.getByRole('link', { name: 'My record' }).click()
  await expect(first.getByLabel('National ID')).toHaveValue('DEMO-0001')

  await second.goto('/')
  await button(second, 'Sign out').click()
  await second.getByLabel('Email').fill('manager@example.com')
  await second.getByLabel('Password', { exact: true }).fill(password)
  await button(second, 'Sign in').click()
  await expect(second.getByRole('navigation')).toBeVisible()

  // The first tab learns only who is signed in now: what it shows of anyone else, it kept.
  await first.route((url) => url.pathname.startsWith('/api/') && url.pathname !== '/api/me', () => {})
  await first.bringToFront()
  await first.evaluate(() => window.dispatchEvent(new Event('visibilitychange')))
  await expect(first.getByRole('link', { name: 'Payroll' })).toHaveCount(0)
  await expect(first.getByLabel('National ID')).toHaveCount(0)
})
