// Recreate the reduced-motion poster after changes to the 3D model.
import { chromium } from 'playwright-core'
import { build } from 'esbuild'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
const bundle = await build({
  entryPoints: ['src/scene.js'],
  write: false,
  bundle: true,
  format: 'iife',
  globalName: 'art',
})
const browser = await chromium.launch({
  channel: process.env.CHROME_CHANNEL || 'chrome',
  args: ['--enable-unsafe-swiftshader'],
})
try {
  const page = await browser.newPage({
    viewport: { width: 1600, height: 750 },
    deviceScaleFactor: 1.5,
    reducedMotion: 'reduce',
  })
  page.on('console', (msg) => {
    if (msg.type() === 'error') console.error(msg.text())
  })
  await page.setContent(
    '<style>*{margin:0}body{background-image:url("data:image/svg+xml;base64,' +
      readFileSync('public/coast.svg').toString('base64') +
      '")}canvas{width:1600px;height:750px}button{display:none}</style><canvas></canvas><button></button>',
  )
  await page.addScriptTag({ content: bundle.outputFiles[0].text })
  const image = await page.evaluate(() => {
    const canvas = document.querySelector('canvas')
    art.launch(canvas, document.querySelector('button'))
    return canvas.toDataURL('image/webp', 0.96).split(',')[1]
  })
  writeFileSync('public/galley.webp', Buffer.from(image, 'base64'))
  mkdirSync('.previews', { recursive: true })
  await page.screenshot({ path: '.previews/sea.png', scale: 'css' })
  // Social previews use the same composition as the live homepage.
  if (existsSync('dist/index.html')) {
    await page.setViewportSize({ width: 1440, height: 756 })
    await page.route('https://birlinn.dev/**', (route) => {
      const name = new URL(route.request().url()).pathname
      return route.fulfill({
        path: name === '/galley.webp' ? 'public/galley.webp' : 'dist' + (name === '/' ? '/index.html' : name),
      })
    })
    await page.goto('https://birlinn.dev/')
    await page.evaluate(() => document.fonts.ready)
    await page.addStyleTag({ content: '#motion{display:none!important}' })
    await page.screenshot({ type: 'jpeg', quality: 92, path: 'public/birlinn-card.jpg', scale: 'css' })
  }
} finally {
  await browser.close()
}
