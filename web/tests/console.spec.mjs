import { test, expect } from '@playwright/test'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { resolve } from 'node:path'

// Native builds run the Rust test harness directly. Cross builders can supply
// its path via OMNIARROW_TEST_BIN instead. All three input backends are inert.
test.use({ channel: process.env.OA_BROWSER || undefined, viewport: { width: 1536, height: 1024 } })
test.setTimeout(120000)
const button = (p, name) => p.getByRole('button', { name, exact: true })
const shot = async (p, name) => {
  if (process.env.OA_EVIDENCE)
    await p.screenshot({
      path: resolve(process.env.OA_EVIDENCE, name + '.png'),
      animations: 'disabled',
      fullPage: name === 'split',
    })
}
async function consoles() {
  const bin = process.env.OMNIARROW_TEST_BIN
  const cmd = bin
    ? [bin, 'browser_consoles', '--ignored', '--nocapture']
    : ['cargo', 'test', '--locked', 'browser_consoles', '--', '--ignored', '--nocapture']
  const proc = spawn(cmd[0], cmd.slice(1), {
    cwd: resolve('..'),
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const urls = []
  for await (const line of createInterface({ input: proc.stdout })) {
    const match = line.match(/CONSOLE (http:\/\/127\.0\.0\.1:\d+\/#\w+)/)
    if (match) urls.push(match[1])
    if (urls.length === 3) return { proc, urls }
  }
  throw Error('Missing Rust test consoles')
}

test('pair two desktops, move them, split focus and return home', async ({ context }) => {
  const { proc, urls } = await consoles()
  const pages = await Promise.all(urls.map(() => context.newPage()))
  const [host, mac, linux] = pages
  const errors = []
  for (const page of pages) {
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (m) => {
      if (['error', 'warning'].includes(m.type())) errors.push(m.text())
    })
  }
  try {
    await Promise.all(pages.map((p, i) => p.goto(urls[i])))
    await expect(host).toHaveTitle('Omni Arrow · 屏幕布局')
    await expect(host.getByRole('heading', { name: '屏幕布局' })).toBeVisible()
    await expect(host).toHaveURL(new URL(urls[0]).origin + '/')
    await shot(host, 'idle')
    async function connect(page, side, name) {
      await button(host, '在' + side + '添加设备').click()
      await button(host, '创建邀请').click()
      await expect(host.getByRole('heading', { name: '等待设备连接' })).toBeVisible()
      await button(page, '添加设备').click()
      await button(page, '连接主机').click()
      await page.getByLabel('连接码或主机地址').fill('127.0.0.1')
      await page.locator('form').getByRole('button', { name: '连接主机' }).click()
      await expect(host.getByRole('heading', { name: '核对配对码' })).toBeVisible()
      await expect(page.getByRole('heading', { name: '核对配对码' })).toBeVisible()
      expect(await host.locator('.code').textContent()).toBe(
        await page.locator('.code').textContent(),
      )
      await button(host, '配对码一致，确认').click()
      await expect(button(host, '等待对方确认')).toBeVisible()
      await button(page, '配对码一致，确认').click()
      await expect(page.getByRole('heading', { name: '正在接收键鼠输入' })).toBeVisible()
      await expect(host.locator('.peer').filter({ hasText: name })).toBeVisible()
    }
    await connect(mac, '左侧', 'MacBook Pro')
    await connect(linux, '右侧', 'DevBox')
    await host.mouse.move(5, 5)
    await shot(host, 'desktop')
    for (const [width, height] of [
      [1366, 768],
      [1024, 720],
      [768, 920],
      [390, 844],
      [320, 700],
    ]) {
      await host.setViewportSize({ width, height })
      expect(await host.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width,
      )
      if (width === 390) await shot(host, 'mobile')
    }
    await host.setViewportSize({ width: 1536, height: 1024 })
    const mouse = host.getByRole('button', { name: '鼠标', exact: true }),
      keyboard = host.getByRole('button', { name: '键盘', exact: true })
    await expect(button(host, '智能跟随')).toHaveAttribute('aria-pressed', 'true')
    await button(host, '点击跟随').click()
    await expect(button(host, '点击跟随')).toHaveAttribute('aria-pressed', 'true')
    await keyboard.click()
    await host.locator('.picker-options').getByText('DevBox', { exact: true }).click()
    await expect(host.locator('.pin')).toHaveAttribute('aria-pressed', 'true')
    await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
    await mouse.click()
    await host.locator('.picker-options').getByText('MacBook Pro', { exact: true }).click()
    await expect(host.locator('.left [aria-label="鼠标"]')).toBeVisible()
    await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
    await host.mouse.move(5, 5)
    await expect(button(host, '点击跟随')).toHaveCSS('background-color', 'rgb(7, 75, 239)')
    await shot(host, 'split')
    await button(host, '智能跟随').click()
    await expect(host.locator('.pin')).toHaveAttribute('aria-pressed', 'true')
    await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
    await button(host, '点击跟随').click()
    await host.locator('.pin').click()
    await expect(button(host, '点击跟随')).toHaveAttribute('aria-pressed', 'true')
    await expect(host.locator('.left [aria-label="键盘"]')).toBeVisible()
    await button(host, '始终同步').click()
    await expect(button(host, '始终同步')).toHaveAttribute('aria-pressed', 'true')
    await host.locator('.return').click()
    await expect(keyboard).toHaveAttribute('value', 'local')
    await expect(mouse).toHaveAttribute('value', 'local')
    await host.locator('.left .peer').dragTo(host.locator('.up .empty'))
    await expect(host.locator('.up .peer')).toContainText('MacBook Pro')
    await host.locator('.up .peer').click()
    await button(host, '右侧').click()
    await expect(host.locator('.up .peer')).toContainText('DevBox')
    await host.reload()
    await expect(host.locator('.right .peer')).toContainText('MacBook Pro')
    await expect(button(host, '始终同步')).toHaveAttribute('aria-pressed', 'true')
    await button(host, '暂停共享').click()
    await expect(button(host, '启动共享')).toBeVisible()
    await expect(button(mac, '启动共享')).toBeVisible()
    expect(errors).toEqual([])
  } finally {
    const url = new URL(urls[0])
    await context.request
      .post(url.origin + '/api/action', {
        headers: { Authorization: 'Bearer ' + url.hash.slice(1) },
        data: { action: 'quit' },
      })
      .catch(() => proc.kill())
  }
})
