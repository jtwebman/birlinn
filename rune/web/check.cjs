// Optional development check. The site build excludes this file and Playwright.
const { chromium } = require("playwright-core")
const assert = require("node:assert/strict")
const path = require("node:path")
const fs = require("node:fs")

const site = path.resolve(__dirname, "../target/site")
const origin = "https://signal.test/"
const types = {
  ".svg": "image/svg+xml", ".wasm": "application/wasm", ".html": "text/html", ".css": "text/css",
  ".js": "text/javascript", ".ttf": "font/ttf",
}

async function check() {
  const forceGl = process.argv.includes("--webgl")
  const browser = await chromium.launch({
    channel: process.env.CHROME_CHANNEL,
    args: forceGl ? ["--enable-unsafe-swiftshader"] : [],
  })
  try {
    const page = await browser.newPage({ viewport: { width: 1000, height: 850 } })
    // Fulfil every request from the built site. No server or internet required.
    const requests = []
    const errors = []
    page.on("pageerror", error => errors.push(error.message))
    await page.route("**/*", route => {
      const url = new URL(route.request().url())
      const name = url.pathname.slice(1) || "index.html"
      const file = path.resolve(site, name)
      const type = types[path.extname(file)]
      requests.push(name)
      if (url.origin + "/" !== origin || !file.startsWith(site + path.sep) || !type || !fs.existsSync(file)) {
        if (name !== "favicon.ico") errors.push(name)
        return route.abort()
      }
      return route.fulfill({ path: file, contentType: type })
    })
    await page.addInitScript(disableGpu => {
      if (disableGpu) Object.defineProperty(navigator, "gpu", { value: undefined })
      window.renderers = []
      const acquire = HTMLCanvasElement.prototype.getContext
      HTMLCanvasElement.prototype.getContext = function (kind, ...args) {
        const result = acquire.call(this, kind, ...args)
        if (result && !window.renderers.includes(kind)) window.renderers.push(kind)
        return result
      }
    }, forceGl)

    await page.goto(origin)
    assert.deepEqual([...new Set(requests)].sort(), ["birlinn.svg", "index.html", "signal.css"])
    await page.locator(".launch").click()
    const status = expected => page.waitForFunction(
      value => document.querySelector("#status")?.textContent === value, expected)
    await status("On air")
    const canvas = page.locator("#signal")
    await page.waitForFunction(() => document.querySelector("#signal")?.width > 300)
    const renderers = await page.evaluate(() => window.renderers)
    assert(renderers.includes("webgl2") || (!forceGl && renderers.includes("webgpu")))

    // The Rune field delegates typing to the active browser editing control.
    const first = await canvas.boundingBox()
    await page.mouse.click(first.x + first.width / 2 + 30, first.y + 75)
    await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label") === "Station name")
    assert(["INPUT", "TEXTAREA"].includes(await page.evaluate(() => document.activeElement.tagName)))
    await page.keyboard.press("ControlOrMeta+a")
    await page.keyboard.type("Radio One")
    await page.waitForFunction(() => document.activeElement.value === "Radio One")

    // The HTML number input must reject an invalid speed before Rust sees a submit.
    await page.evaluate(() => {
      window.submissions = 0
      document.querySelector("#speed").addEventListener("submit", () => window.submissions++)
    })
    const rate = page.locator("#rate")
    await rate.fill("9")
    await page.locator("#apply").click()
    assert.equal(await rate.evaluate(e => e.validity.valid), false)
    assert.equal(await page.evaluate(() => window.submissions), 0)
    await rate.fill("3")
    await rate.press("Enter")
    await page.waitForFunction(() => document.body.textContent.includes("3×"))
    assert.equal(await page.evaluate(() => window.submissions), 1)

    for (const width of [1000, 365]) {
      await page.setViewportSize({ width, height: 850 })
      await page.waitForFunction(() => document.documentElement.scrollWidth <= innerWidth)
      await page.locator("#control").focus()
      await page.keyboard.press("Enter")
      await status("Paused")
      const box = await canvas.boundingBox()
      await page.mouse.click(box.x + box.width / 2, box.y + 250)
      await status("On air")
    }
    assert.deepEqual(errors, [])
    console.log("Passed landing, editing, validation and control checks", renderers)
  } finally {
    await browser.close()
  }
}

check().catch(error => {
  console.error(error)
  process.exitCode = 1
})
