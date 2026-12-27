/** Un punto del mapa (mx, my) se dibuja en (x + mx * scale, y + my * scale). */
export interface Camera { scale: number; x: number; y: number }

export function fitCamera(stadium: { width: number; height: number }, width: number, height: number): Camera {
  const scale = Math.min(width / (stadium.width * 2), height / (stadium.height * 2))
  return { scale: Math.max(scale, 0.001), x: width / 2, y: height / 2 }
}
