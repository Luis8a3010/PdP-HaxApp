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

test('muestra resumen, jugadores y jugadas, y salta a ellas', async () => {
  await importFiles(replay)
  await page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ }).click()
  const summary = page.getByRole('table', { name: 'Comparación entre equipos' })
  await expect(summary).toBeVisible({ timeout: 20_000 })
  const possession = await summary.getByRole('row', { name: /Posesión/ }).getByRole('cell').allInnerTexts()
  expect(possession.map((t) => parseInt(t)).reduce((a, b) => a + b, 0)).toBe(100)
  await expect(page.getByRole('list', { name: 'Goles' }).getByRole('button').first()).toContainText(/\p{L}/u)
  await page.screenshot({ path: 'test-results/resumen.png' })

  await page.getByRole('button', { name: 'Jugadores', exact: true }).click()
  const table = page.getByRole('table', { name: 'Estadísticas por jugador' })
  const total = async () => (await table.locator('tbody td.passes').allInnerTexts()).map(Number)
  expect((await total()).reduce((a, b) => a + b, 0)).toBeGreaterThan(10)
  await table.getByRole('button').first().click()
  await expect(page.getByRole('img', { name: /Mapa de calor/ })).toBeVisible()
  await page.getByRole('img', { name: /Mapa de calor/ }).scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'test-results/jugadores.png' })

  await page.getByRole('button', { name: 'Jugadas', exact: true }).click()
  const plays = page.getByRole('list', { name: 'Jugadas' }).getByRole('button')
  const own = await plays.count()
  await page.getByLabel('Jugador').selectOption({ label: 'Todos los jugadores' })
  const all = await plays.count()
  expect(all).toBeGreaterThan(own)
  await page.screenshot({ path: 'test-results/jugadas.png' })
  await page.getByRole('button', { name: 'Pérdidas', exact: true }).click()
  expect(await plays.count()).toBeLessThan(all)
  await expect(page.locator('.marker')).toHaveCount(await plays.count())
  await plays.last().click()
  await expect(page.getByRole('timer')).not.toHaveText('00:00')
})

test('la casilla y los desplegables responden al teclado y al ratón', async () => {
  await importFiles(replay)
  await page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ }).click()
  await page.getByRole('button', { name: 'Jugadores', exact: true }).click({ timeout: 20_000 })
  const rate = page.getByLabel('Por cada 10 minutos jugados')
  await rate.focus()
  await page.keyboard.press('Space')
  await expect(rate).toBeChecked()
  await expect(page.getByRole('button', { name: 'Reproducir' })).toBeVisible()

  const player = page.getByLabel('Jugador', { exact: true })
  await player.click()
  await expect(player).toBeFocused()
})

test('da consejos con sus jugadas y recuerda quién eres', async () => {
  const mine = resolve(dir, 'HBReplay-2024-02-04-22h01m.hbr2')
  await importFiles(mine)
  const open = async () => {
    await page.getByRole('button', { name: /HBReplay-2024-02-04-22h01m/ }).click()
    await page.getByRole('button', { name: 'Consejos', exact: true }).click({ timeout: 20_000 })
  }
  await open()
  const who = page.getByLabel('¿Quién eres?')
  await expect(who).toHaveValue('')
  await expect(page.getByRole('list', { name: 'Consejos' })).toHaveCount(0)
  await who.selectOption({ label: 'Luih (rojo)' })
  await expect(page.getByText('Qué se revisó')).toBeVisible()
  await page.getByText('Qué se revisó').click()
  await page.screenshot({ path: 'test-results/consejos.png' })

  await page.getByRole('button', { name: 'Volver a partidas' }).click()
  await open()
  await expect(who.locator('option:checked')).toHaveText('Luih (rojo)')

  await who.selectOption({ label: 'Nadie' })
  await page.getByRole('button', { name: 'Volver a partidas' }).click()
  await open()
  await expect(who).toHaveValue('')
})

test('cada consejo lleva a sus jugadas', async () => {
  await importFiles(replay)
  await page.getByRole('button', { name: /HBReplay-2026-05-02-21h32m/ }).click()
  await page.getByRole('button', { name: 'Consejos', exact: true }).click({ timeout: 20_000 })
  const who = page.getByLabel('¿Quién eres?')
  const tips = page.getByRole('list', { name: 'Consejos' }).getByRole('listitem')
  for (const option of (await who.locator('option').allInnerTexts()).slice(1)) {
    await who.selectOption({ label: option })
    if (await tips.count() > 0) break
  }
  const moments = tips.first().getByRole('button')
  expect(await moments.count()).toBeGreaterThanOrEqual(3)
  await page.screenshot({ path: 'test-results/consejo.png' })
  await moments.first().click()
  await expect(page.getByRole('timer')).not.toHaveText('00:00')
})

test('muestra mi evolución, abre una partida desde ella y recuerda mis nicks al reiniciar', async () => {
  await importFiles(['2024-02-04-22h01m', '2024-02-04-22h43m', '2026-05-08-22h23m'].map((n) => resolve(dir, `HBReplay-${n}.hbr2`)))
  await expect(page.getByRole('list', { name: 'Replays' }).getByRole('listitem')).toHaveCount(3, { timeout: 30_000 })

  await page.getByRole('button', { name: 'Evolución' }).click()
  await page.getByRole('button', { name: 'Añadir mi nick' }).click()
  await page.getByLabel('Nick').fill('Luih')
  await page.getByRole('button', { name: 'Añadir', exact: true }).click()
  await expect(page.getByRole('list', { name: 'Mis nicks' })).toContainText('Luih')
  await page.screenshot({ path: 'test-results/ajustes.png' })

  await page.getByRole('button', { name: 'Evolución' }).click()
  const table = () => page.getByRole('table', { name: 'Mis partidas' })
  await expect(table().locator('tbody tr')).toHaveCount(2)
  await expect(page.getByText('Faltan partidas para ver una tendencia').first()).toBeVisible()
  await page.getByLabel(/Incluir partidas incompletas/).check()
  await expect(table().locator('tbody tr')).toHaveCount(3)
  await page.screenshot({ path: 'test-results/evolucion.png' })
  await table().scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'test-results/evolucion-tabla.png' })

  await table().getByRole('button').first().click()
  await expect(page.getByRole('timer')).toBeVisible({ timeout: 20_000 })
  await page.getByRole('button', { name: 'Volver a evolución' }).click()
  await expect(table()).toBeVisible()

  await app.close()
  await launch()
  await page.getByRole('button', { name: 'Evolución' }).click()
  await expect(table().locator('tbody tr')).toHaveCount(3)
  await page.getByRole('button', { name: 'Ajustes' }).click()
  await page.getByRole('button', { name: 'Quitar Luih' }).click()
  await page.getByRole('button', { name: 'Evolución' }).click()
  await expect(page.getByRole('button', { name: 'Añadir mi nick' })).toBeVisible()
})
