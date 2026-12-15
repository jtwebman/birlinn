import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// Keep the reference aligned with the public features and include the Rust source links.
export function reference(search) {
  const target = '../target/site-api'
  execFileSync(
    'cargo',
    [
      'doc',
      '--locked',
      '--manifest-path',
      '../Cargo.toml',
      '--no-deps',
      '--all-features',
      '--target-dir',
      target,
    ],
    { stdio: 'inherit' },
  )
  const dest = 'dist/api'
  cpSync(target + '/doc', dest, { recursive: true, filter: (file) => !file.endsWith('.lock') })
  const links =
    '<p style="display:flex;gap:1rem;flex-wrap:wrap;font-size:1rem;margin:1.5rem 0">' +
    '<a href="/docs/">Birlinn docs</a><a href="https://github.com/jtwebman/birlinn">GitHub</a>' +
    '<a href="/privacy/">Privacy policy</a><a href="/terms/">Terms of service</a></p>'
  for (const file of readdirSync(dest, { recursive: true })) {
    if (!file.endsWith('.html')) continue
    const path = join(dest, file)
    const html = readFileSync(path, 'utf8')
      .replace('</main>', links + '</main>')
      // Keep rustdoc font preloads and redirects working under the same script policy.
      .replace(/<script>([\s\S]+?)<\/script>/g, (_, body) => {
        const name = createHash('sha256').update(body).digest('hex').slice(0, 16) + '.js'
        writeFileSync(join(dest, name), body)
        return '<script src="/api/' + name + '"></script>'
      })
    writeFileSync(path, html)
    const url = '/api/' + file.replaceAll('\\', '/')
    const symbol = url.match(/\/(struct|trait|enum)\.(\w+)\.html$/)
    if (symbol && html.includes('<main')) {
      search.push({
        title: symbol[2],
        topic: 'API reference · ' + symbol[1],
        url,
        body: [...html.matchAll(/id="(?:method|tymethod)\.([^"]+)"/g)].map((m) => m[1]).join(' '),
      })
    }
  }
}
