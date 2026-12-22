import { test as base, expect } from '@playwright/test'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { resolve } from 'node:path'

// Native builds run the Rust test harness directly. Cross builders can supply
// its path via OMNIARROW_TEST_BIN instead. All three input backends are inert.
base.use({ channel: process.env.OA_BROWSER || undefined, viewport: { width: 1536, height: 1024 } })
base.setTimeout(120000)
const button = (p, name) => p.getByRole('button', { name, exact: true })
// Check rendered SVG properties, including interpolation between keyframes.
const wireCycle = (path) =>
  path.evaluate((el) => {
    const animation = el.getAnimations()[0]
    const duration = Number(animation.effect.getComputedTiming().duration)
    const previous = animation.currentTime
    try {
      animation.pause()
      return [0, 0.25, 0.5, 0.75, 1].map((phase) => {
        animation.currentTime = duration * phase
        const style = getComputedStyle(el)
        return {
          offset: parseFloat(style.strokeDashoffset),
          ink: parseFloat(style.strokeOpacity),
          width: parseFloat(style.strokeWidth),
          strokes: style.strokeDasharray.split(',').map(parseFloat),
        }
      })
    } finally {
      animation.currentTime = previous
      animation.play()
    }
  })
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
  const effects = dialog.getByRole('group', { name: '连线动效' })
  await expect(button(effects, '呼吸')).toHaveAttribute('aria-pressed', 'true')
  for (const label of ['静态', '传输方向', '呼吸']) {
    await button(effects, label).click()
    await expect(button(effects, label)).toHaveAttribute('aria-pressed', 'true')
  }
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
  const labels = () =>
    host
      .locator('.board.editable .tile-name')
      .evaluateAll((nodes) => nodes.map((el) => [el.textContent, el.getBoundingClientRect().top]))
  const fixedLabels = await labels()
  await keyboard.click()
  await host.locator('.picker-options').getByText('DevBox', { exact: true }).click()
  await expect(host.locator('.pin')).toHaveAttribute('aria-pressed', 'true')
  await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
  await mouse.click()
  await host.locator('.picker-options').getByText('MacBook Pro', { exact: true }).click()
  await expect(host.locator('.left [aria-label="鼠标"]')).toBeVisible()
  await expect(host.locator('.right [aria-label="键盘"]')).toBeVisible()
  expect(await labels()).toEqual(fixedLabels)
  await host.mouse.move(5, 5)
  await expect(button(host, '点击跟随')).toHaveCSS('background-color', 'rgb(7, 75, 239)')
  await shot(host, 'split')
  await mac.bringToFront()
  await expect(mac.locator('.receiver-board .wire .live')).toHaveCount(1)
  for (const layer of ['signal', 'crest']) {
    const band = mac.locator('.receiver-board .wire .' + layer)
    await expect(band).toHaveCSS('animation-name', 'route-breathe')
    const cycle = await wireCycle(band)
    for (const frame of cycle) {
      const [left, gap, right, outer] = frame.strokes
      expect(left).toBeCloseTo(right)
      expect(left + gap + right + outer).toBeCloseTo(100)
      // The two crests must remain centred through the whole breath.
      expect(frame.offset * -2 + left + gap + right).toBeCloseTo(100)
    }
    expect(cycle[0].ink).toBeGreaterThan(0)
    expect(cycle[2].ink).toBeGreaterThan(cycle[0].ink)
    expect(cycle[2].width).toBeGreaterThan(cycle[0].width)
    expect(cycle[2].offset - cycle[0].offset).toBeGreaterThan(25)
    expect(cycle[1].offset).toBeCloseTo(cycle[3].offset)
    expect(cycle[0]).toEqual(cycle[4])
  }
  await mac.emulateMedia({ reducedMotion: 'reduce' })
  await expect(mac.locator('.receiver-board .wire .crest')).toHaveCSS('animation-name', 'none')
  await mac.emulateMedia({ reducedMotion: 'no-preference' })
  await button(mac, '设置').click()
  await button(mac, '静态').click()
  await expect(button(mac, '静态')).toHaveAttribute('aria-pressed', 'true')
  await mac.keyboard.press('Escape')
  await expect(mac.locator('.receiver-board .wire.static .crest')).toHaveCSS(
    'animation-name',
    'none',
  )
  await button(mac, '设置').click()
  await button(mac, '传输方向').click()
  await expect(button(mac, '传输方向')).toHaveAttribute('aria-pressed', 'true')
  await mac.keyboard.press('Escape')
  await expect(mac.locator('.receiver-board .wire.traffic .live')).toHaveCount(1)
  await expect(mac.locator('.receiver-board .wire :is(.crest,.transfer)')).toHaveCount(0)
  // Only the UI fixture gets synthetic activity. The Rust loopback tests
  // cover the live event source with inert input and thumbnail backends.
  const stream = async (route) => {
    const response = await route.fetch()
    const state = await response.json()
    state.traffic = { [state.controller.id]: { input: true, sent: true, received: true } }
    await route.fulfill({ response, json: state })
  }
  await mac.route('**/api/state', stream)
  try {
    for (const [type, forward] of [
      ['input', true],
      ['sent', false],
      ['received', true],
    ]) {
      const flow = mac.locator(`.wire [data-flow="${type}"]`)
      await expect(flow).toHaveAttribute('data-forward', String(forward))
      const arrow = flow.locator('.transfer').first()
      await expect(arrow).toHaveCSS('animation-name', 'show-transfer')
      await expect(arrow).toHaveCSS('animation-direction', forward ? 'normal' : 'reverse')
      const travel = await arrow.evaluate((element, forward) => {
        const motion = element.getAnimations()[0]
        const at = (t) => {
          motion.currentTime = t * motion.effect.getTiming().duration
          return element.getBoundingClientRect().x
        }
        const ink = () => Number(getComputedStyle(element.querySelector('path')).strokeOpacity)
        motion.pause()
        const shift = at(0.75) - at(0.25)
        const middle = ink()
        at(forward ? 0.025 : 0.975)
        const edge = ink()
        motion.play()
        return { shift, middle, edge }
      }, forward)
      // Mac is left of the host in this fixture.
      expect(travel.shift * (forward ? -1 : 1)).toBeGreaterThan(3)
      expect(travel.middle).toBe(1)
      expect(travel.edge).toBeGreaterThan(0)
      expect(travel.edge).toBeLessThan(0.3)
    }
    await mac.emulateMedia({ reducedMotion: 'reduce' })
    await expect(mac.locator('.transfer').first()).toHaveCSS('animation-name', 'none')
    await expect(mac.locator('.transfer').first()).toBeVisible()
    await mac.emulateMedia({ reducedMotion: 'no-preference' })
  } finally {
    await mac.unroute('**/api/state', stream)
  }
  await expect(mac.locator('.wire .transfer')).toHaveCount(0)
  await button(mac, '设置').click()
  await button(mac, '呼吸').click()
  await mac.keyboard.press('Escape')
  await expect(mac.locator('.receiver-board .wire .crest')).toHaveCSS(
    'animation-name',
    'route-breathe',
  )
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
  // View changes must neither move devices nor create a history entry.
  const board = host.locator('.board.editable')
  const desk = host.locator('.screen.local')
  const left = host.locator('.left .peer')
  const percent = button(host, '原始大小 (100%)')
  const bounds = await board.boundingBox()
  const original = await desk.boundingBox()
  const arrow = /pointers\/arrow\.svg"\) 2 2, default$/
  const point = /pointers\/point\.svg"\) 9 2, pointer$/
  const hold = /pointers\/hold\.svg"\) 12 12, grabbing$/
  await expect(board).toHaveCSS('cursor', arrow)
  await expect(desk).toHaveCSS('cursor', point)
  await expect(left).toHaveCSS('cursor', point)
  // A valid computed cursor alone doesn't guarantee the embedded console
  // serves a decodable SVG under its real content security policy.
  for (const name of ['arrow', 'point', 'hold', 'blocked']) {
    const size = await board.evaluate(async (node, key) => {
      const value = getComputedStyle(node).getPropertyValue('--canvas-' + key)
      const img = new Image()
      img.src = value.match(/url\(["']?([^)"']+)["']?\)/)[1]
      await img.decode()
      return [img.naturalWidth, img.naturalHeight]
    }, name)
    expect(size).toEqual([24, 24])
  }
  await host.emulateMedia({ forcedColors: 'active' })
  await expect(desk).toHaveCSS('cursor', 'pointer')
  await expect(board).toHaveCSS('cursor', 'default')
  await host.emulateMedia({ forcedColors: 'none' })
  await host.mouse.move(bounds.x + 60, bounds.y + 44)
  await host.mouse.down()
  await expect(board).toHaveCSS('cursor', arrow)
  await host.mouse.move(bounds.x + 132, bounds.y + 72, { steps: 5 })
  await expect(board).toHaveCSS('cursor', hold)
  await host.mouse.up()
  await expect(board).toHaveCSS('cursor', arrow)
  expect(Math.abs((await desk.boundingBox()).x - original.x - 72)).toBeLessThan(1)
  await host.mouse.wheel(0, -100)
  await expect(percent).not.toHaveText('100%')
  await button(host, '显示全部屏幕 (F)').click()
  await expect(percent).toHaveText('100%')
  expect(await desk.boundingBox()).toEqual(original)
  await expect(button(host, '撤销上次移动')).toHaveCount(0)
  // Cancel a live preview without altering routing or opening a new menu.
  const before = await left.boundingBox()
  await host.mouse.move(before.x + before.width / 2, before.y + before.height / 2)
  await host.mouse.down()
  await host.mouse.move(before.x + 50, before.y + 10, { steps: 4 })
  await expect(left).toHaveCSS('cursor', hold)
  await expect(board.locator('.links .proposed')).toHaveCount(1)
  const crest = board.locator('.wire:has(.proposed) .crest')
  await expect(crest).toHaveCSS('animation-name', 'preview-sweep')
  // A running CSS animation can still snap at its midpoint if the SVG
  // keyframes cannot interpolate. Sample one cycle on the rendered path.
  const sweep = await wireCycle(crest)
  // At 100% the infinite animation has already wrapped to the next cycle.
  for (let i = 1; i < sweep.length - 1; i++) {
    expect(sweep[i - 1].offset - sweep[i].offset).toBeCloseTo(25, 1)
  }
  expect(sweep[4].offset).toBeCloseTo(sweep[0].offset)
  await expect(board.locator('.wire:has(.proposed) .entry')).toHaveCount(2)
  await host.emulateMedia({ reducedMotion: 'reduce' })
  await expect(crest).toHaveCSS('animation-name', 'none')
  await expect(board.locator('.links .proposed')).toBeVisible()
  await host.emulateMedia({ reducedMotion: 'no-preference' })
  await shot(host, 'dragging')
  await host.keyboard.press('Escape')
  await expect(left).toHaveCSS('cursor', point)
  await host.mouse.up()
  await expect(board.locator('.links .proposed')).toHaveCount(0)
  await expect(board.getByRole('menu')).toHaveCount(0)
  expect(await left.boundingBox()).toEqual(before)
  // The capturing card still owns the pointer outside the canvas. Re-entry
  // should resume the gesture. Releasing outside must never move the device.
  const blocked = /pointers\/blocked\.svg"\) 12 12, not-allowed$/
  await host.mouse.move(before.x + before.width / 2, before.y + before.height / 2)
  await host.mouse.down()
  await host.mouse.move(bounds.x + 20, bounds.y - 10)
  await expect(left).toHaveCSS('cursor', blocked)
  await host.mouse.move(before.x + 28, before.y + 18)
  await expect(left).toHaveCSS('cursor', hold)
  await host.mouse.move(bounds.x + 20, bounds.y - 10)
  await host.mouse.up()
  await expect(left).toHaveCSS('cursor', point)
  expect(await left.boundingBox()).toEqual(before)
  // Delay two consecutive planner responses. The first pointer move has
  // no result yet; the second has an up-to-date card and a provisional edge.
  let nextPlan
  const gate = () =>
    new Promise((resolve) => {
      nextPlan = resolve
    })
  let holdPlan = gate()
  const delayPlan = async (route) => {
    const response = await route.fetch()
    await holdPlan
    await route.fulfill({ response })
  }
  await host.route('**/api/placement', delayPlan)
  try {
    const x = before.x + before.width / 2,
      y = before.y + before.height / 2
    await host.mouse.move(x, y)
    await host.mouse.down()
    await host.mouse.move(x - 72, y)
    await expect(board.locator('.moving')).toHaveCount(1)
    await expect(board.locator('.links .proposed, .links .pending')).toHaveCount(0)
    nextPlan()
    await expect(board.locator('.links .proposed')).toHaveCount(1)
    holdPlan = gate()
    await host.mouse.move(x - 112, y + 15, { steps: 3 })
    await expect(board.locator('.links .pending')).toHaveCount(1)
    await expect(board.locator('.links .proposed')).toHaveCount(0)
    await shot(host, 'pending')
    // Cross the host and move below it. The old left edge must disappear.
    await host.mouse.move(original.x + original.width / 2, y + 172, { steps: 8 })
    await expect(board.locator('.links .pending, .links .proposed')).toHaveCount(0)
    nextPlan()
    const preview = board.locator('.links .proposed')
    await expect(preview).toHaveCount(1)
    const segment = await preview.evaluate((el) => [
      el.getPointAtLength(0).x,
      el.getPointAtLength(el.getTotalLength()).x,
    ])
    expect(Math.abs(segment[0] - segment[1])).toBeLessThan(1)
  } finally {
    nextPlan()
    await host.keyboard.press('Escape')
    await host.mouse.up()
    await host.unroute('**/api/placement', delayPlan)
  }
  expect(await left.boundingBox()).toEqual(before)
  // Move the left screen far enough to leave a gap, then verify the
  // authoritative live route, history and keyboard entry point.
  await left.focus()
  await host.keyboard.press('Shift+ArrowLeft')
  await expect(button(host, '撤销上次移动')).toBeEnabled()
  await expect(board.locator('.links path.live')).toHaveCount(2)
  expect((await left.boundingBox()).x).toBeLessThan(before.x)
  await board.press('Control+z')
  await expect(button(host, '重做移动')).toBeEnabled()
  expect(await left.boundingBox()).toEqual(before)
  await button(host, '重做移动').click()
  await expect(button(host, '撤销上次移动')).toBeEnabled()
  expect((await left.boundingBox()).x).toBeLessThan(before.x)
  await button(host, '撤销上次移动').click()
  await expect(button(host, '重做移动')).toBeEnabled()
  await left.click({ button: 'right' })
  const item = (name) => board.getByRole('menuitem', { name, exact: true })
  await expect(item('暂停键鼠')).toBeFocused()
  await host.keyboard.press('ArrowDown')
  await expect(item('位置与设备详情')).toBeFocused()
  await host.keyboard.press('Escape')
  await expect(left).toBeFocused()
  await left.click()
  await shot(host, 'menu')
  await item('暂停键鼠').click()
  await expect(board.locator('.links path.live')).toHaveCount(1)
  await expect(button(host, '恢复键鼠')).toBeVisible()
  await mouse.click()
  await expect(host.locator('.picker-options')).not.toContainText('MacBook Pro')
  await host.keyboard.press('Escape')
  await shot(host, 'suspended')
  await mac.bringToFront()
  await expect(mac.locator('.receiving')).toContainText('键鼠已暂停')
  await expect(mac.locator('.receiver-board .wire .inactive')).toHaveCount(1)
  await expect(mac.locator('.receiver-board .wire .crest')).toHaveCount(0)
  await expect(mac.locator('.receiver-board .local')).toBeVisible()
  await host.bringToFront()
  await button(host, '恢复键鼠').click()
  await expect(board.locator('.links path.live')).toHaveCount(2)
  await expect(mouse).toHaveAttribute('value', 'local')
  await expect(keyboard).toHaveAttribute('value', 'local')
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
  await host.getByRole('menuitem', { name: '位置与设备详情' }).click()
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
  await host.bringToFront()
  await host.locator('.right .peer').click()
  await item('断开此设备').click()
  await expect(host.locator('.right .peer.offline')).toBeVisible()
  await expect(button(host, '暂停共享')).toBeVisible()
  await mac.bringToFront()
  await expect(button(mac, '启动共享')).toBeVisible()
})
