// Serve built artifacts directly to a browser, without a backend or external requests.
import assert from 'node:assert/strict'
import { readFileSync, existsSync } from 'node:fs'
import { resolve, sep } from 'node:path'
import { chromium } from 'playwright-core'
import { unzipSync } from 'fflate'
const root = resolve('dist')
const origin = 'https://birlinn.dev'
const paths = [...readFileSync('dist/sitemap.xml', 'utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map(
  (m) => new URL(m[1]).pathname,
)
const browser = await chromium.launch({
  channel: process.env.CHROME_CHANNEL || 'chrome',
  args: ['--enable-unsafe-swiftshader'],
})
const failures = []
const requests = []
const policy = readFileSync('public/_headers', 'utf8').match(/Content-Security-Policy: (.+)/)[1].trim()
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, reducedMotion: 'reduce' })
  page.setDefaultTimeout(15000)
  page.on('pageerror', (e) => failures.push(e.message))
  page.on('console', (msg) => {
    if (msg.type() === 'error') failures.push(msg.text().slice(0, 200))
  })
  await page.route('**/*', (route) => {
    const url = new URL(route.request().url())
    const path = decodeURIComponent(url.pathname)
    const file = resolve(root, '.' + path + (path.endsWith('/') ? 'index.html' : ''))
    requests.push(path)
    if (url.origin !== origin || !file.startsWith(root + sep) || !existsSync(file)) {
      failures.push('Unexpected request ' + url.href)
      return route.abort()
    }
    return route.fulfill({
      path: file,
      headers: { 'content-security-policy': policy },
      ...(file.endsWith('.wasm') ? { contentType: 'application/wasm' } : {}),
    })
  })
  const goto = (path) => page.goto(origin + path)
  await goto('/')
  await page.evaluate(() => document.fonts.ready)
  assert(!requests.includes('/assets/scene.js'), 'honor reduced motion')
  assert(!requests.some((path) => path.endsWith('.wasm')), 'keep the demo off the landing page')
  const platforms = page.getByRole('navigation', { name: 'Explore platform support' })
  const targets = ['Android', 'iOS', 'macOS', 'Windows', 'Linux', 'Web']
  assert.deepEqual(await platforms.getByRole('link').allTextContents(), targets)
  for (const [width, height] of [[320, 568], [375, 667], [390, 844], [768, 1024], [1280, 600], [1280, 650], [1440, 760], [1920, 900]]) {
    await page.setViewportSize({ width, height })
    for (const name of targets) {
      const link = platforms.getByRole('link', { name, exact: true })
      assert.equal(await link.getAttribute('href'), '/docs/platforms/#' + name.toLowerCase())
      assert(await link.evaluate((a) => {
        const box = a.getBoundingClientRect()
        const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)
        return box.bottom <= innerHeight && box.height >= 44 && hit && a.contains(hit)
      }), name + ' must be visible and clickable at ' + width + 'x' + height)
    }
  }
  await page.getByRole('button', { name: 'Plugins', exact: true }).click()
  assert.match(await page.locator('.showcase .sample:visible').innerText(), /registry\.start/)
  await page.keyboard.press('/')
  await page.locator('#query').fill('platform support')
  await page.locator('#matches a').first().waitFor()
  await page.keyboard.press('Enter')
  await page.waitForURL('**/docs/platforms/')
  await page.getByRole('navigation', { name: 'Main' }).getByText('Downloads').click()
  await page.waitForURL('**/downloads/')
  const release = await page.getByRole('link', { name: 'Release notes' }).getAttribute('href')
  const assets = release.replace('/releases/tag/', '/releases/download/') + '/'
  const downloads = await page.locator('.packages a').evaluateAll(links => links.map(a => a.href))
  const expected = ['windows-x64.zip', 'linux-x64.tar.gz', 'macos-arm64.tar.gz']
    .flatMap(file => ['lab-', 'cli-'].map(kind => assets + 'birlinn-' + kind + file))
  expected.push(assets + 'birlinn-lab-android-arm64.apk', assets + 'birlinn-lab-android-arm64-probes.apk')
  assert.deepEqual(downloads.sort(), expected.sort())
  assert.equal(await page.getByText('SHA-256 checksums').getAttribute('href'), assets + 'SHA256SUMS')
  await goto('/docs/')
  await page.getByRole('button', { name: 'Copy', exact: true }).first().click()
  await page
    .getByText(/Copied|Selected/)
    .first()
    .waitFor()
  for (const width of [1366, 390, 320]) {
    await page.setViewportSize({ width, height: 850 })
    for (const path of paths) {
      if (path === '/examples/') continue
      await goto(path)
      const overflow = await page.evaluate(async () => {
        await document.fonts.ready
        return document.documentElement.scrollWidth - innerWidth
      })
      assert(overflow <= 1, path + ' overflows by ' + overflow + ' at ' + width)
      assert.equal(await page.locator('h1').count(), 1, path)
      assert.equal(await page.locator('footer a[href="/privacy/"]').count(), 1)
      assert.equal(await page.locator('footer a[href="/terms/"]').count(), 1)
      assert.equal(await page.locator('footer a[href="https://github.com/jtwebman/birlinn"]').count(), 1)
    }
  }
  await goto('/')
  await page.locator('#menu').click()
  await page.locator('#nav').getByText('Docs', { exact: true }).click()
  await page.waitForURL('**/docs/')
  await page.setViewportSize({ width: 1360, height: 820 })
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await goto('/')
  await page.locator('#sea.rendering').waitFor()
  await page.getByRole('button', { name: 'Pause animation' }).click()
  await page.getByRole('button', { name: 'Play animation' }).click()
  await goto('/api/birlinn/plugins/struct.Registry.html')
  await page.locator('[id="method.start"]').waitFor({ state: 'attached' })
  assert.equal(await page.locator('main a[href="/docs/"]').count(), 1)
  await goto('/examples/')
  await page.waitForFunction(() => document.getElementById('status').textContent === 'On air')
  await page.locator('#control').click()
  await page.waitForFunction(() => document.getElementById('status').textContent === 'Paused')
  await page.locator('#rate').fill('6')
  assert.equal(await page.locator('#speed').evaluate((form) => form.checkValidity()), false)
  await page.locator('#rate').fill('3')
  await page.locator('#apply').click()
  await page.locator('#control').click()
  await page.waitForFunction(() => document.getElementById('status').textContent === 'On air')
  assert(requests.includes('/signal/browser_bg.wasm'))
  const files = unzipSync(readFileSync('dist/first-birlinn.zip'))
  for (const name of ['Cargo.toml', 'Cargo.lock', 'src/main.rs', 'LICENSE'])
    assert(files['first-birlinn/' + name])
  assert.deepEqual([...new Set(failures)], [])
  console.log('Passed responsive layout, search, docs, navigation, downloads, motion and live WASM checks.')
} finally {
  await browser.close()
}
