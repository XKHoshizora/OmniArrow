import { test as base, expect } from '@playwright/test'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { resolve } from 'node:path'

// Native builds run the Rust test harness directly. Cross builders can supply
// its path via OMNIARROW_TEST_BIN instead. All three input backends are inert.
base.use({ channel: process.env.OA_BROWSER || undefined, viewport: { width: 1536, height: 1024 } })
base.setTimeout(120000)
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

// Use a fresh server lifetime for each flow. A slow series of browser
// resizes must not consume the pairing fixture's two-minute lifetime.
const test = base.extend({
  desktops: async ({ context }, use) => {
    const { proc, urls } = await consoles()
    const errors = []
    try {
      const open = async (index) => {
        const page = await context.newPage()
        page.on('pageerror', (e) => errors.push(e.message))
        page.on('console', (m) => {
          if (['error', 'warning'].includes(m.type())) errors.push(m.text())
        })
        await page.goto(urls[index])
        return page
      }
      await use({ open, origin: new URL(urls[0]).origin })
      expect(errors).toEqual([])
    } finally {
      const url = new URL(urls[0])
      await context.request
        .post(url.origin + '/api/action', {
          headers: { Origin: url.origin, Authorization: 'Bearer ' + url.hash.slice(1) },
          data: { action: 'quit' },
          timeout: 5000,
        })
        .catch(() => proc.kill())
      if (proc.exitCode === null && proc.signalCode === null) {
        await new Promise((done) => {
          const timer = setTimeout(() => {
            proc.kill()
            done()
          }, 5000)
          proc.once('exit', () => {
            clearTimeout(timer)
            done()
          })
        })
      }
    }
  },
})

test('quick start switches languages, fits narrow windows and survives reload', async ({
  desktops,
}) => {
  const host = await desktops.open(0)
  await expect(host).toHaveTitle('Omni Arrow · 屏幕布局')
  await expect(host.getByRole('heading', { name: '屏幕布局' })).toBeVisible()
  await button(host, '查看连接引导').click()
  const dialog = host.getByRole('dialog')
  await expect(dialog).toContainText('键盘和鼠标接在哪台电脑上')
  for (const [label, lang, heading, choice] of [
    ['English', 'en', 'Quick start', 'On the other computer'],
    ['日本語', 'ja', '使い方', 'もう一台の端末にある'],
    ['简体中文', 'zh-CN', '使用引导', '接在另一台电脑上'],
  ]) {
    await button(host, label).click()
    await expect(host.locator('html')).toHaveAttribute('lang', lang)
    await expect(dialog.getByRole('heading', { name: heading })).toBeVisible()
    await host.evaluate(() => document.fonts.ready.then(() => true))
    await expect(dialog.locator('[lang="ja"]')).toHaveCSS('font-family', /OA JP/)
    await expect(dialog.locator('[lang="zh"]')).toHaveCSS('font-family', /OA SC/)
    for (const width of [320, 390, 800, 1536]) {
      await host.setViewportSize({ width, height: width < 500 ? 650 : 940 })
      await expect(dialog.getByRole('button', { name: new RegExp(choice) })).toBeVisible()
      expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1)
      expect(
        await host.locator('body').evaluate((el) => el.scrollWidth - el.clientWidth),
      ).toBeLessThanOrEqual(1)
    }
    if (lang === 'en') {
      await dialog.getByRole('button', { name: /On the other computer/ }).click()
      await expect(dialog.locator('form input')).toHaveValue('')
      await host.keyboard.press('Escape')
      await host.reload()
      await expect(host).toHaveTitle('Omni Arrow · Screen layout')
      await button(host, 'Open quick start').click()
    }
  }
  await button(host, '稍后设置').click()
  await host.setViewportSize({ width: 1536, height: 1024 })
  await expect(button(host, '启动共享')).toBeVisible()
  await expect(host).toHaveURL(desktops.origin + '/')
  await shot(host, 'idle')
  await host.locator('.screen.local').click()
  await button(host, '网络与信任').click()
  await expect(dialog).not.toContainText(/ML-KEM|X25519|ML-DSA|Noise XX/)
  await host.setViewportSize({ width: 390, height: 480 })
  const tabs = dialog.locator('.settings-pages')
  const refresh = button(host, '刷新网络地址')
  await expect(refresh).toBeInViewport()
  const before = [await tabs.boundingBox(), await refresh.boundingBox()]
  await dialog.locator('.settings-scroll').evaluate((node) => {
    node.scrollTop = node.scrollHeight
  })
  expect([await tabs.boundingBox(), await refresh.boundingBox()]).toEqual(before)
  await refresh.click()
  await host.keyboard.press('Escape')
})

test('pair two desktops, move them, split focus and return home', async ({ desktops }) => {
  const [host, mac, linux] = await Promise.all([0, 1, 2].map(desktops.open))
  // Each page stands for a separate physical desktop. Focus the one
  // being operated so inactive-tab frame throttling cannot stall clicks.
  async function connect(page, side, name) {
    await host.bringToFront()
    await button(host, '在' + side + '添加设备').click()
    await button(host, '创建邀请').click()
    await expect(host.getByRole('heading', { name: '等待设备连接' })).toBeVisible()
    await page.bringToFront()
    await button(page, '添加设备').click()
    await button(page, '连接主机').click()
    await page.getByLabel('连接码或主机地址').fill('127.0.0.1')
    await page.locator('form').getByRole('button', { name: '连接主机' }).click()
    // The receiver and host are separate desktops in the app, but these
    // test tabs share one foreground slot. Check the joining side first and
    // reactivate the host before waiting for its next state poll.
    await expect(page.getByRole('heading', { name: '核对配对码' })).toBeVisible()
    const receiverCode = await page.locator('.code').textContent()
    await host.bringToFront()
    await expect(host.getByRole('heading', { name: '核对配对码' })).toBeVisible()
    const hostCode = await host.locator('.code').textContent()
    // Read each code in its foreground tab. Keep both values out of failure reports.
    expect(!!receiverCode?.trim() && hostCode === receiverCode).toBe(true)
    const confirm = (p) => button(p, '配对码一致，确认')
    await expect(confirm(host)).toBeEnabled()
    await confirm(host).click()
    await expect(button(host, '等待对方确认')).toBeVisible()
    await page.bringToFront()
    await expect(confirm(page)).toBeEnabled()
    await confirm(page).click()
    await expect(page.getByRole('heading', { name: '正在接收键鼠输入' })).toBeVisible()
    const receiver = page.locator('.receiver-board')
    await expect(receiver.locator('.local')).toBeVisible()
    await expect(receiver.locator('.peer [aria-label="键盘"]')).toBeVisible()
    const own = await receiver.locator('.local').boundingBox()
    const controller = await receiver.locator('.peer').boundingBox()
    expect(own.x < controller.x).toBe(side === '左侧')
    expect(Math.abs(own.y - controller.y)).toBeLessThan(1)
    await host.bringToFront()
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
  await mac.bringToFront()
  await expect(mac.locator('.receiver-board .local [aria-label="鼠标"]')).toBeVisible()
  await expect(mac.locator('.receiver-board [aria-label="键盘"]')).toHaveCount(0)
  await expect(mac.getByText(/键盘已固定/)).toBeVisible()
  await linux.bringToFront()
  await expect(linux.locator('.receiver-board .local [aria-label="键盘"]')).toBeVisible()
  await expect(linux.locator('.receiver-board [aria-label="鼠标"]')).toHaveCount(0)
  await host.bringToFront()
  await button(host, '智能跟随').click()
  await expect(host.locator('.pin')).toHaveAttribute('aria-pressed', 'true')
  await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
  // Deliver the second click before the first response. Both are real
  // commands, even when a busy desktop delays a preferences write.
  let release
  const held = new Promise((resolve) => {
    release = resolve
  })
  const delayedMode = async (route) => {
    if (route.request().postDataJSON().action === 'mode') await held
    await route.continue()
  }
  await host.route('**/api/action', delayedMode)
  try {
    await button(host, '点击跟随').click()
    await host.locator('.pin').click()
  } finally {
    release()
  }
  await expect(button(host, '点击跟随')).toHaveAttribute('aria-pressed', 'true')
  await expect(host.locator('.left [aria-label="键盘"]')).toBeVisible()
  await host.unroute('**/api/action', delayedMode)
  await button(host, '始终同步').click()
  await expect(button(host, '始终同步')).toHaveAttribute('aria-pressed', 'true')
  await host.locator('.return').click()
  await expect(keyboard).toHaveAttribute('value', 'local')
  await expect(mouse).toHaveAttribute('value', 'local')
  // The host is a real tile. Swap it with DevBox and keep two neighbours
  // in the same direction after a full reload, then restore the original row.
  const local = host.locator('.screen.local')
  const devBox = host.locator('.peer').filter({ hasText: 'DevBox' })
  await local.dragTo(devBox)
  await expect(host.locator('.left .peer')).toHaveCount(2)
  await expect(host.locator('dialog')).not.toBeVisible()
  await host.reload()
  await expect(host.locator('.left .peer')).toHaveCount(2)
  expect((await local.boundingBox()).x).toBeGreaterThan((await devBox.boundingBox()).x)
  await local.dragTo(devBox)
  await expect(host.locator('.right .peer')).toContainText('DevBox')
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
  await mac.bringToFront()
  await expect(mac.locator('.receiving')).toContainText('主机再次共享时将自动连接')
  await linux.bringToFront()
  await expect(linux.locator('.receiving')).toContainText('主机再次共享时将自动连接')
  await linux.locator('.power').click()
  await expect(button(linux, '启动共享')).toBeVisible()
  await host.bringToFront()
  await button(host, '启动共享').click()
  await expect(host.locator('dialog')).not.toBeVisible()
  await mac.bringToFront()
  await expect(mac.locator('.receiver-board')).toBeVisible({ timeout: 12000 })
  await expect(mac.locator('dialog')).not.toBeVisible()
  await linux.bringToFront()
  await expect(button(linux, '启动共享')).toBeVisible()
  await mac.bringToFront()
  await mac.locator('.power').click()
  await expect(button(mac, '启动共享')).toBeVisible()
})
