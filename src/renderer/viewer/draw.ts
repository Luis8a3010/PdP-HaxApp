import { DISC_STRIDE, type Change, type Kit, type Match, type ReplayData, type StadiumShape } from '../../core/replay/types'
import type { Camera } from './camera'

const DEFAULT_KITS: Record<1 | 2, Kit> = {
  1: { angle: 0, text: 0xffffff, stripes: [0xe56e56] },
  2: { angle: 0, text: 0xffffff, stripes: [0x5689e5] }
}
const BACKGROUNDS: Record<number, { fill: string; line: string }> = {
  1: { fill: '#718c5a', line: '#c7e6bd' },
  2: { fill: '#555555', line: '#e9cc6e' }
}

const TRANSPARENT = -1
/** HaxBall guarda algunos colores con canal alfa: solo interesan los 24 bits bajos. */
const css = (color: number) => `#${(color & 0xffffff).toString(16).padStart(6, '0')}`

export function valueAt<T>(changes: Change<T>[], frame: number): T | undefined {
  let low = 0
  let high = changes.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (changes[middle]!.frame <= frame) low = middle + 1
    else high = middle
  }
  return changes[low - 1]?.value
}

export function kitAt(data: ReplayData, team: 1 | 2, frame: number): Kit {
  const kit = valueAt(team === 1 ? data.kits.red : data.kits.blue, frame)
  return kit && kit.stripes.length > 0 ? kit : DEFAULT_KITS[team]
}

export function drawFrame(
  ctx: CanvasRenderingContext2D, data: ReplayData, match: Match, frame: number, camera: Camera
): void {
  ctx.save()
  ctx.translate(camera.x, camera.y)
  ctx.scale(camera.scale, camera.scale)
  drawStadium(ctx, match.stadium)
  drawJoints(ctx, match, frame)
  drawDiscs(ctx, match, frame)
  drawPlayers(ctx, data, frame, camera.scale)
  ctx.restore()
}

function drawStadium(ctx: CanvasRenderingContext2D, stadium: StadiumShape): void {
  const { background: bg, width, height } = stadium
  const theme = BACKGROUNDS[bg.type]
  ctx.fillStyle = bg.color !== TRANSPARENT ? css(bg.color) : theme?.fill ?? '#718c5a'
  // El color de fondo sigue más allá del estadio, como en HaxBall.
  ctx.fillRect(-width * 10, -height * 10, width * 20, height * 20)

  if (theme && bg.width > 0 && bg.height > 0) {
    ctx.strokeStyle = theme.line
    ctx.lineWidth = 3
    ctx.beginPath()
    ctx.roundRect(-bg.width, -bg.height, bg.width * 2, bg.height * 2, Math.max(bg.cornerRadius, 0))
    ctx.fillStyle = 'rgba(0, 0, 0, 0.07)'
    ctx.fill()
    ctx.moveTo(0, -bg.height)
    ctx.lineTo(0, bg.height)
    ctx.stroke()
    if (bg.kickOffRadius > 0) {
      ctx.beginPath()
      ctx.arc(0, 0, bg.kickOffRadius, 0, Math.PI * 2)
      ctx.stroke()
    }
  }

  ctx.lineWidth = 3
  for (const s of stadium.segments) {
    ctx.strokeStyle = css(s.color)
    ctx.beginPath()
    if (s.arc) {
      const { x, y, radius } = s.arc
      ctx.arc(x, y, Math.max(radius, 0), Math.atan2(s.y0 - y, s.x0 - x), Math.atan2(s.y1 - y, s.x1 - x))
    } else {
      ctx.moveTo(s.x0, s.y0)
      ctx.lineTo(s.x1, s.y1)
    }
    ctx.stroke()
  }
}

function drawJoints(ctx: CanvasRenderingContext2D, match: Match, frame: number): void {
  const start = (frame - match.startFrame) * match.discCount * DISC_STRIDE
  ctx.lineWidth = 3
  for (const joint of match.stadium.joints) {
    const from = start + joint.from * DISC_STRIDE
    const to = start + joint.to * DISC_STRIDE
    ctx.strokeStyle = css(joint.color)
    ctx.beginPath()
    ctx.moveTo(match.discs[from]!, match.discs[from + 1]!)
    ctx.lineTo(match.discs[to]!, match.discs[to + 1]!)
    ctx.stroke()
  }
}

function drawDiscs(ctx: CanvasRenderingContext2D, match: Match, frame: number): void {
  const start = (frame - match.startFrame) * match.discCount * DISC_STRIDE
  ctx.lineWidth = 2
  ctx.strokeStyle = '#000000'
  // En orden, como HaxBall: algunos mapas decoran el balón con discos encima.
  for (let i = 0; i < match.discCount; i++) {
    const at = start + i * DISC_STRIDE
    const color = match.discs[at + 3]!
    ctx.beginPath()
    ctx.arc(match.discs[at]!, match.discs[at + 1]!, Math.max(match.discs[at + 2]!, 0), 0, Math.PI * 2)
    if (color !== TRANSPARENT) {
      ctx.fillStyle = css(color)
      ctx.fill()
    }
    ctx.stroke()
  }
}

function drawPlayers(ctx: CanvasRenderingContext2D, data: ReplayData, frame: number, scale: number): void {
  // El nick se mantiene legible aunque el mapa sea grande.
  const nameSize = Math.max(14, 11 / scale)
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'

  for (const player of data.players) {
    const team = player.team[frame]
    if (team !== 1 && team !== 2) continue
    const x = player.pos[frame * 2]!
    const y = player.pos[frame * 2 + 1]!
    const radius = Math.max(player.radius[frame]!, 0)
    const kit = kitAt(data, team, frame)

    ctx.save()
    ctx.beginPath()
    ctx.arc(x, y, radius, 0, Math.PI * 2)
    ctx.clip()
    ctx.translate(x, y)
    ctx.rotate((kit.angle * Math.PI) / 128)
    const stripe = (radius * 2) / kit.stripes.length
    kit.stripes.forEach((color, i) => {
      ctx.fillStyle = css(color)
      ctx.fillRect(-radius + i * stripe, -radius, stripe + 0.5, radius * 2)
    })
    ctx.restore()

    ctx.lineWidth = 2.5
    ctx.strokeStyle = player.kicking[frame] ? '#ffffff' : '#000000'
    ctx.beginPath()
    ctx.arc(x, y, radius, 0, Math.PI * 2)
    ctx.stroke()

    const avatar = valueAt(player.avatar, frame) ?? ''
    if (avatar) {
      ctx.fillStyle = css(kit.text)
      ctx.font = `900 ${radius * 1.05}px "Arial Black", Arial, sans-serif`
      ctx.fillText(avatar, x, y + 1)
    }
    ctx.fillStyle = '#ffffff'
    ctx.font = `600 ${nameSize}px "Segoe UI", sans-serif`
    ctx.fillText(player.name, x, y + radius + nameSize * 0.8)
  }
}
