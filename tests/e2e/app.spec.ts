import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { _electron, expect, test, type ElectronApplication, type Page } from '@playwright/test'

const dir = process.env.REPLAYS_DIR ?? 'replays-local'
const replay = resolve(dir, 'HBReplay-2026-05-02-21h32m.hbr2')
const empty = resolve(dir, 'HBReplay-2024-03-23-21h14m.hbr2')
test.skip(!existsSync(replay), 'Faltan los replays locales')

let app: ElectronApplication
let page: Page
let userData: string
const errors: string[] = []

async function launch() {
  app = await _electron.launch({
    ...(process.env.APP_PATH ? { executablePath: process.env.APP_PATH, args: [] } : { args: ['.'] }),
    env: { ...process.env, ANALIZADOR_DATOS: userData } as Record<string, string>
  })
  page = await app.firstWindow()
  page.on('pageerror', (error) => errors.push(String(error)))
  page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()) })
}

const importFiles = (files: Parameters<Page['setInputFiles']>[1]) =>
  page.getByLabel('Abrir replays').setInputFiles(files)

test.beforeEach(async () => {
  errors.length = 0
  userData = mkdtempSync(join(tmpdir(), 'analizador-'))
  await launch()
})
test.afterEach(async () => {
  await app.close()
  rmSync(userData, { recursive: true, force: true })
  expect(errors).toEqual([])
})

test('importa, reproduce y salta a un gol', async () => {
  await importFiles(replay)
  await page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ }).click()
  const clock = page.getByRole('timer')
  await expect(clock).toHaveText('00:00', { timeout: 20_000 })

  await page.getByRole('list', { name: 'Goles' }).getByRole('button').first().click()
  await expect(clock).not.toHaveText('00:00')
  await expect(page.getByRole('button', { name: 'Pausar' })).toBeVisible()
  await page.keyboard.press('Space')

  const colors = await page.locator('canvas').evaluate((canvas: HTMLCanvasElement) => {
    const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height)
    const seen = new Set<number>()
    for (let i = 0; i < data.length; i += 4) seen.add((data[i]! << 16) | (data[i + 1]! << 8) | data[i + 2]!)
    return seen.size
  })
  expect(colors).toBeGreaterThan(20)
  await page.screenshot({ path: 'test-results/partida.png' })

  await page.getByRole('button', { name: 'Seguir el balón' }).click()
  await page.waitForTimeout(200)
  await page.screenshot({ path: 'test-results/cerca.png' })

  await page.getByRole('button', { name: 'Volver a partidas' }).click()
  await expect(page.getByText('1 - 2').or(page.getByText('1 - 1')).first()).toBeVisible()
  await page.screenshot({ path: 'test-results/biblioteca.png' })
})

test('un archivo falso muestra el error y conserva la biblioteca', async () => {
  await importFiles(replay)
  const entry = page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ })
  await expect(entry).toBeVisible({ timeout: 20_000 })
  await importFiles({ name: 'falso.hbr2', mimeType: '', buffer: Buffer.from('no soy un replay') })
  await expect(page.getByRole('alert')).toContainText('No se pudo leer')
  await expect(page.getByRole('alert')).toContainText('falso.hbr2')
  await expect(entry).toBeVisible()
})

test('avisa si el replay no tiene partidas', async () => {
  await importFiles(empty)
  await page.getByRole('button', { name: /HBReplay-2024-03-23-21h14m/ }).click()
  await expect(page.getByText('Este replay no contiene ninguna partida')).toBeVisible()
})

test('recuerda la biblioteca al reiniciar', async () => {
  await importFiles(replay)
  await expect(page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ })).toBeVisible({ timeout: 20_000 })
  await app.close()
  await launch()
  await expect(page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ })).toBeVisible()
})

test('avisa si un replay ya estaba en la biblioteca', async () => {
  await importFiles(replay)
  await expect(page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ })).toBeVisible({ timeout: 20_000 })
  await expect(page.getByText('2 may 2026')).toBeVisible()
  await importFiles({ name: 'otro.hbr2', mimeType: '', buffer: readFileSync(replay) })
  await expect(page.getByText('otro.hbr2 ya estaba como HBReplay-2026-05-02-21h32m')).toBeVisible({ timeout: 20_000 })
})

test('la barra espaciadora pausa, salvo en un botón enfocado con el teclado', async () => {
  await importFiles(replay)
  await page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ }).click()
  await page.getByRole('list', { name: 'Goles' }).getByRole('button').first().click({ timeout: 20_000 })
  await page.keyboard.press('Space')
  await expect(page.getByRole('button', { name: 'Reproducir' })).toBeVisible()

  const follow = page.getByRole('button', { name: 'Seguir el balón' })
  await follow.focus()
  await page.keyboard.press('Space')
  await expect(follow).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByRole('button', { name: 'Reproducir' })).toBeVisible()
})
