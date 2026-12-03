import { randomUUID } from 'node:crypto'

import { test as base, expect, type Page } from '@playwright/test'

// Fails a test when the page throws, such as a component that can't read what Laravel Rust sent.
const test = base.extend<{ pageErrors: void }>({
    pageErrors: [
        async ({ page }, use) => {
            const errors: Error[] = []
            page.on('pageerror', (error) => errors.push(error))
            await use()
            expect(errors).toEqual([])
        },
        { auto: true },
    ],
})

const notification = 'Your Laravel notification arrived'

async function signUp(page: Page) {
    await page.goto('/')
    await page.getByRole('button', { name: 'Create a new account' }).click()
    await page.getByLabel('Email').fill(`reader-${randomUUID()}@example.test`)
    await page.getByLabel('Password').fill('demo-password')
    await page.getByRole('button', { name: 'Create account' }).click()
    await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
}

function toast(page: Page, title: string) {
    return page.getByRole('region', { name: 'Notifications (F8)' }).getByRole('listitem').filter({ hasText: title })
}

test('signing in shares the inbox with the page, and signing out removes it', async ({ page }) => {
    await page.goto('/')
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Notifications' })).toHaveCount(0)

    await signUp(page)
    await expect(page.getByRole('button', { name: 'Notifications' })).toBeVisible()
    await expect(page.getByRole('switch', { name: 'Updates: In the app' })).toBeChecked()

    await page.getByRole('button', { name: 'Sign out' }).click()
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Notifications' })).toHaveCount(0)
})

test("a notification's toast shows after the redirect, next to the notification in the inbox", async ({ page }) => {
    await signUp(page)
    await page.getByRole('button', { name: 'Send notification' }).click()

    await expect(page).toHaveURL('/notifications')
    await expect(toast(page, notification)).toBeVisible()
    await expect(page.getByRole('main').getByText(notification)).toBeVisible()
    await expect(page.getByRole('link', { name: 'Unread 1' })).toBeVisible()
})

test('a toast flashed before a redirect shows once, on the next full page load', async ({ page }) => {
    await page.goto('/toast')

    await expect(page).toHaveURL('/')
    await expect(toast(page, 'Welcome back')).toBeVisible()

    await page.reload()
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
    await expect(toast(page, 'Welcome back')).toHaveCount(0)
})

test('notifications marked as read in the panel stay read', async ({ page }) => {
    await signUp(page)
    await page.getByRole('button', { name: 'Send notification' }).click()
    await expect(page).toHaveURL('/notifications')
    await page.getByRole('link', { name: 'Inertia Notifications for Laravel Rust' }).click()
    await expect(page).toHaveURL('/')

    await page.getByRole('button', { name: 'Notifications' }).click()
    await expect(page.getByRole('tab', { name: 'Unread 1' })).toBeVisible()
    await page.getByRole('button', { name: 'Mark all as read' }).click()
    await expect(page.getByRole('button', { name: `Mark as unread: ${notification}` })).toBeVisible()

    await page.reload()
    await page.getByRole('button', { name: 'Notifications' }).click()
    await expect(page.getByRole('button', { name: `Mark as unread: ${notification}` })).toBeVisible()
    await expect(page.getByRole('tab', { name: 'Unread 1' })).toHaveCount(0)
})

test('turning a category off in the preferences stops its notifications', async ({ page }) => {
    await signUp(page)
    const updates = page.getByRole('switch', { name: 'Updates: In the app' })
    const saved = page.waitForResponse((response) => response.url().endsWith('/_inertia-notifications/preferences') && response.request().method() === 'POST')
    await updates.click()
    expect((await saved).ok()).toBe(true)

    await page.getByRole('button', { name: 'Send notification' }).click()
    await expect(page).toHaveURL('/notifications')
    await expect(page.getByRole('main').getByText('You have no notifications.')).toBeVisible()
    await expect(toast(page, notification)).toHaveCount(0)

    await page.goto('/')
    await expect(updates).not.toBeChecked()
})
