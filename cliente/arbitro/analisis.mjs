// Escribe las cifras de cada replay según el analizador en TypeScript (`src/core`):
//   node cliente/arbitro/analisis.mjs <carpeta de salida> <replay.hbr2>...
// Con el mismo formato que `analisis/src/report.rs`.
import { readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { rolldown } from 'rolldown'

const root = fileURLToPath(new URL('../../', import.meta.url))
const core = (path) => JSON.stringify(join(root, 'src/core', path))

/** Node no resuelve los `import` sin extensión de TypeScript: se juntan antes en un solo archivo. */
async function loadCore() {
  const entry = '\0entrada'
  const source = ['replay/extract.ts', 'replay/summary.ts', 'stats/compute.ts', 'stats/heatmap.ts', 'tips/compute.ts', 'evolution/compute.ts']
    .map((path) => `export * from ${core(path)}`).join('\n')
  const bundle = await rolldown({
    input: entry, platform: 'node', external: [/^node-haxball/, 'json5', 'pako'],
    plugins: [{ name: 'entrada', resolveId: (id) => (id === entry ? id : null), load: (id) => (id === entry ? source : null) }]
  })
  // Dentro de node_modules para que encuentre node-haxball; git no lo mira.
  const file = join(root, 'node_modules', `.analisis-${process.pid}.mjs`)
  await bundle.write({ file, format: 'esm' })
  try {
    return await import(pathToFileURL(file))
  } finally {
    rmSync(file)
  }
}

const { extractReplay, summarize, computeStats, heatmap, computeTips, myMatches, modesOf, totalChecks, trend, METRICS } = await loadCore()

function report(bytes) {
  let data
  try {
    data = extractReplay(bytes)
  } catch (error) {
    return { error: error.message }
  }
  return { matches: data.matches.map((match) => matchReport(data, match)), summary: summarize(data) }
}

function matchReport(data, match) {
  const at = (match.endFrame - match.startFrame) * match.discCount * 4
  const stats = computeStats(data, match)
  return {
    start: match.startFrame, end: match.endFrame, red: match.red, blue: match.blue, partial: match.partial,
    active: match.activeFrames, ballCount: match.ballCount, clock: data.clock[match.endFrame],
    ball: [match.discs[at], match.discs[at + 1], match.discs[at + 3]],
    goals: match.goals.map((g) => [g.frame, g.team, g.red, g.blue]),
    touches: match.touches.map((t) => [t.frame, t.player, t.kind === 'kick' ? 1 : 0]),
    stats: stats.available ? statsReport(data, match, stats) : null
  }
}

function statsReport(data, match, stats) {
  const owner = []
  for (const team of stats.owner) {
    if (owner.at(-1)?.[0] === team) owner.at(-1)[1]++
    else owner.push([team, 1])
  }
  return {
    events: stats.events.map((e) => [e.type, e.frame, e.team, e.player,
      e.type === 'goal' ? [!!e.own, e.assist ?? null, e.touchFrame] : e.type === 'shot' ? e.onTarget : e.type === 'loss' ? e.touchFrame : null]),
    owner,
    players: stats.players.map((p, i) => playerReport(data, match, stats, p, i)),
    teams: [stats.teams.red, stats.teams.blue].map(({ goals, possession, touches, passes, losses, ...rest }) =>
      ({ goals, possession, touches, passes, losses, shooting: shooting(rest) }))
  }
}

const shooting = ({ shots, onTarget, saves }) => (shots === null ? null : [shots, onTarget, saves])

function playerReport(data, match, stats, p, index) {
  const { ids, name, team, minutes, goals, ownGoals, assists, touches, passes, losses } = p
  const { checks, tips } = computeTips(data, match, stats, index)
  const { columns, rows, cells } = heatmap(data, match, p)
  return {
    ids, name, team, minutes, goals, ownGoals, assists, touches, passes, losses, shooting: shooting(p),
    checks: checks.map((c) => [c.id, c.cases, c.chances, c.moments, c.conceded]),
    tips: tips.map((t) => [t.id, t.title, t.advice]),
    heat: { columns, rows, cells: [...cells.entries()].filter(([, share]) => share > 0) }
  }
}

function evolution(entries) {
  const nicks = new Set(entries.flatMap((e) => e.summary.matches.flatMap((m) => (m.players ?? []).map((p) => p.name))))
  return Object.fromEntries([...nicks].map((nick) => {
    const list = myMatches(entries, [nick])
    return [nick, {
      matches: list.map((m) => [m.entryId, m.match, m.stadium, m.size, m.partial, m.minutes, [m.score.own, m.score.rival],
        METRICS.map((metric) => m.values[metric]), m.checks]),
      modes: modesOf(list).map((m) => [m.stadium, m.size, m.count]),
      trends: METRICS.map((metric) => trend(list.map((m) => m.values[metric]).filter((v) => v !== null))),
      checks: totalChecks(list)
    }]
  }))
}

/** Los nicks cortados a medio emoji no caben en UTF-8: se escriben como lo hace Rust. */
const write = (file, value) => writeFileSync(file, JSON.stringify(value, (_, v) => {
  if (typeof v === 'string') return v.toWellFormed()
  if (v?.constructor !== Object) return v
  return Object.fromEntries(Object.entries(v).map(([key, inner]) => [key.toWellFormed(), inner]))
}))

const [out, ...files] = process.argv.slice(2)
const started = performance.now()
const entries = []
for (const [i, file] of files.entries()) {
  const id = basename(file).replace(/\.hbr2$/, '')
  const result = report(new Uint8Array(readFileSync(file)))
  write(join(out, `${id}.json`), result)
  // Fechas inventadas, en el orden en que se pasan los archivos.
  if (result.summary) entries.push({ id, name: id, addedAt: '', recordedAt: new Date(i * 1000).toISOString(), summary: result.summary })
}
write(join(out, 'evolucion.json'), evolution(entries))
console.log(`${files.length} replays en ${((performance.now() - started) / 1000).toFixed(1)} s`)
