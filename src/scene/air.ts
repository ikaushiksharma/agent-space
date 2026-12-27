// Snow, leaves, petals and sparks over the garden. Each place follows from the time alone, so nothing is stored.
import type { Air } from "./theme";

const wrap = (value: number, length: number) => ((value % length) + length) % length;

export function drawAir(context: CanvasRenderingContext2D, air: Air, origin: { x: number; y: number }, seconds: number) {
  const { width, height } = context.canvas;
  const { colors, amount, fall, wind, sway = 0, size = [1, 1], blinks } = air;
  const count = Math.round((width * height * amount) / 10_000);
  for (let index = 0; index < count; index++) {
    // Spread evenly without a visible pattern. No two neighbours are equally fast.
    const speed = 0.7 + (index % 5) * 0.15;
    const phase = index * 2.4;
    if (blinks && Math.sin(seconds * 0.9 + phase) < 0.1) continue;
    const x = index * 0.7548777 * width + wind * speed * seconds + sway * Math.sin(seconds * 0.6 + phase);
    const y = index * 0.5698403 * height + fall * speed * seconds;
    const [w, h] = index % 3 ? [1, 1] : (size as [number, number]);
    context.fillStyle = colors[index % colors.length]!;
    context.fillRect(Math.floor(wrap(x + origin.x, width)), Math.floor(wrap(y + origin.y, height)), w, h);
  }
}
