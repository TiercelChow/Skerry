import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const frontendRoot = new URL('../', import.meta.url)
const projectRoot = new URL('../../', import.meta.url)

async function read(url: URL) {
  return readFile(url, 'utf8')
}

test('product app and website ship the same canonical brand icon', async () => {
  for (const size of [32, 64, 180, 192, 512]) {
    const [appIcon, websiteIcon] = await Promise.all([
      readFile(new URL(`public/skerry-icon-${size}.png`, frontendRoot)),
      readFile(new URL(`website/public/skerry-icon-${size}.png`, projectRoot)),
    ])
    assert.deepEqual(appIcon, websiteIcon)
    assert.equal(appIcon.readUInt32BE(16), size)
    assert.equal(appIcon.readUInt32BE(20), size)
  }
})

test('product favicon and sidebar render the canonical icon asset', async () => {
  const [indexHtml, sidebar] = await Promise.all([
    read(new URL('index.html', frontendRoot)),
    read(new URL('src/components/Sidebar.vue', frontendRoot)),
  ])

  assert.match(indexHtml, /<title>Skerry<\/title>/)
  assert.match(indexHtml, /<link rel="icon" type="image\/png" href="\/skerry-icon-64\.png" \/>/)
  assert.match(sidebar, /<img[^>]+class="logo-mark"[^>]+src="\/skerry-icon-64\.png"/)
  assert.match(sidebar, />Skerry<\/span>/)
  assert.doesNotMatch(indexHtml + sidebar, /ObsidianBrain|favicon\.svg/)
})

test('installed web apps use Skerry and resolve their reef icons from the manifest', async () => {
  for (const folder of ['frontend', 'website']) {
    const root = new URL(`${folder}/public/`, projectRoot)
    const manifest = JSON.parse(await read(new URL('site.webmanifest', root)))
    assert.equal(manifest.name, 'Skerry')
    assert.equal(manifest.start_url, './')
    assert.equal(manifest.scope, './')
    for (const icon of manifest.icons) {
      const image = await readFile(new URL(icon.src, root))
      assert.equal(icon.sizes, `${image.readUInt32BE(16)}x${image.readUInt32BE(20)}`)
    }
  }
})
