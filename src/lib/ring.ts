// Geometria do menu, em pixels a partir do centro. A janela tem 560 px de lado (`SIZE` em menu.rs).

export interface Ring {
  /** Distância do centro até o meio dos ícones. */
  radius: number;
  /** Faixa do anel que responde ao mouse. */
  from: number;
  to: number;
}

export type Mode = 'tools' | 'apps';

export const RINGS: Record<Mode, Ring[]> = {
  tools: [{ radius: 138, from: 78, to: 194 }],
  apps: [
    { radius: 122, from: 78, to: 164 },
    { radius: 204, from: 164, to: 246 },
  ],
};

export interface Spot {
  ring: number;
  index: number;
}

export function discRadius(mode: Mode): number {
  return RINGS[mode].at(-1)!.to;
}

/** O primeiro item fica no topo e os outros seguem no sentido do relógio. */
export function position(index: number, count: number, radius: number): { x: number; y: number } {
  const angle = (index / count) * 2 * Math.PI;
  return { x: Math.sin(angle) * radius, y: -Math.cos(angle) * radius };
}

/** `loose`: com a tecla segurada, um gesto que passa do disco ainda vale para o anel de fora. */
export function hit(x: number, y: number, mode: Mode, counts: number[], loose: boolean): Spot | null {
  const distance = Math.hypot(x, y);
  const rings = RINGS[mode];
  let ring = rings.findIndex(({ from, to }) => distance >= from && distance < to);
  if (ring < 0 && loose && distance >= rings[0].from) ring = counts.findLastIndex((count) => count > 0);
  const count = counts[ring] ?? 0;
  if (!count) return null;
  const turn = Math.atan2(x, -y) / (2 * Math.PI);
  return { ring, index: Math.round((turn + 1) * count) % count };
}
