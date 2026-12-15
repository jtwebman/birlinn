// Re-render native PNGs after editing the vector master. Requires Playwright.
const { chromium } = require("playwright-core")
const fs = require("node:fs")
const path = require("node:path")

async function render() {
  const dir = path.resolve(__dirname, "../../assets")
  const svg = fs.readFileSync(path.join(dir, "birlinn.svg")).toString("base64")
  const browser = await chromium.launch({ headless: true })
  try {
    const page = await browser.newPage({ colorScheme: "light" })
    for (const [name, size, inset] of [
      ["birlinn", 128, 11], ["tray", 32, 2], ["tray-small", 16, 1], ["template", 32, 0],
    ]) {
      const bg = name === "template" ? "transparent" : "#f4f3eb"
      const width = size - inset * 2
      await page.setViewportSize({ width: size, height: size })
      await page.setContent(`<body style="margin:0">
        <div style="display:grid;place-items:center;height:100vh;background:${bg};border-radius:23%">
          <img width="${width}" height="${width}" src="data:image/svg+xml;base64,${svg}">
        </div></body>`)
      await page.evaluate(() => document.images[0].decode())
      await page.screenshot({ path: path.join(dir, name + ".png"), omitBackground: true })
    }
  } finally {
    await browser.close()
  }
}

render().catch(error => {
  console.error(error)
  process.exitCode = 1
})
