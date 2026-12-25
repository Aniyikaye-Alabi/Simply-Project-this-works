/** A card's position on screen. */
export interface CardBox {
  id: string;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/**
 * The card that Up or Down should move to: the nearest row above or below, and in that
 * row the card closest to the current one sideways. Returns null at the top or bottom,
 * so the focus stays put. Native radio buttons would move along the reading order,
 * which is sideways in a grid.
 */
export function nextVertical(cards: readonly CardBox[], fromId: string, direction: "up" | "down"): string | null {
  const from = cards.find((c) => c.id === fromId);
  if (!from) return null;
  const centre = (c: CardBox) => (c.left + c.right) / 2;
  const beyond = cards.filter((c) => (direction === "down" ? c.top >= from.bottom - 1 : c.bottom <= from.top + 1));
  if (beyond.length === 0) return null;
  const rowEdge = (c: CardBox) => (direction === "down" ? c.top : -c.bottom);
  const nearestRow = Math.min(...beyond.map(rowEdge));
  const row = beyond.filter((c) => Math.abs(rowEdge(c) - nearestRow) < 4);
  let best: CardBox | undefined;
  for (const card of row) {
    if (!best || Math.abs(centre(card) - centre(from)) < Math.abs(centre(best) - centre(from))) best = card;
  }
  return best?.id ?? null;
}
