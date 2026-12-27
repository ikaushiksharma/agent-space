// Small pixel pictures for buttons, one letter per pixel.
const pictures = {
  eye: ["..........", "...####...", ".##....##.", "#...##...#", "#...##...#", ".##....##.", "...####...", ".........."],
  "eye-off": ["#.........", ".#.####...", ".##....##.", "#..##....#", "#...##...#", ".##...#.#.", "...####.#.", ".........#"],
  pin: ["...####...", "....##....", "....##....", "...####...", "..######..", "....##....", "....##....", "....##...."],
};

export function Icon({ name }: { name: keyof typeof pictures }) {
  const rows = pictures[name];
  const path = rows.flatMap((row, y) => [...row].map((pixel, x) => (pixel === "#" ? `M${x} ${y}h1v1h-1z` : ""))).join("");
  return (
    <svg viewBox={`0 0 ${rows[0]!.length} ${rows.length}`} width="20" height="16" shapeRendering="crispEdges" aria-hidden="true">
      <path d={path} fill="currentColor" />
    </svg>
  );
}
