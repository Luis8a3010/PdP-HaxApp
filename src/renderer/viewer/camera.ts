interface Size { width: number; height: number }

/** Un punto del mapa (mx, my) se dibuja en (x + mx * scale, y + my * scale). */
export interface Camera { scale: number; x: number; y: number }

export function fitCamera(stadium: Size, width: number, height: number): Camera {
  const scale = Math.min(width / (stadium.width * 2), height / (stadium.height * 2))
  return { scale: Math.max(scale, 0.001), x: width / 2, y: height / 2 }
}

const FOLLOW_VIEW: Size = { width: 1000, height: 560 }

/** Encuadre cercano centrado en el balón, sin salirse del estadio. */
export function followCamera(stadium: Size, target: { x: number; y: number }, width: number, height: number): Camera {
  const fit = fitCamera(stadium, width, height)
  const scale = Math.max(width / FOLLOW_VIEW.width, height / FOLLOW_VIEW.height)
  if (scale <= fit.scale) return fit
  return {
    scale,
    x: clampAxis(width, stadium.width * scale, target.x * scale),
    y: clampAxis(height, stadium.height * scale, target.y * scale)
  }
}

function clampAxis(view: number, halfStadium: number, target: number): number {
  if (halfStadium * 2 <= view) return view / 2
  return Math.min(halfStadium, Math.max(view - halfStadium, view / 2 - target))
}
