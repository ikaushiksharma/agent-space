// The active theme: its positions and images. Everything that looks like something lives there.
import pixel from "../../themes/pixel/theme.json";
import "../../themes/pixel/theme.css";
import { night } from "../appearance";

export type RoomName = keyof typeof pixel.rooms;
export type Pose = keyof typeof pixel.people.frames | "need";

export interface Spot {
  x: number;
  z: number;
  /** Walk down here first, to get around the furniture. */
  via?: number;
}

interface Room {
  name: string;
  x: number[];
  door: number;
  aisle: number;
  label: number[];
  spots: Spot[];
}

export const theme = { ...pixel, rooms: pixel.rooms as Record<RoomName, Room> };

const files = import.meta.glob<string>("../../themes/pixel/*.png", { eager: true, query: "?url", import: "default" });
const images = new Map<string, HTMLImageElement>();

// Only the images in use stay in memory.
night.addEventListener("change", () => images.clear());

/** Loads an image the first time it is needed. Returns nothing until it can be drawn. */
export function image(name: string, onLoad: () => void) {
  let found = images.get(name);
  if (!found) {
    found = new Image();
    found.onload = onLoad;
    found.src = files[`../../themes/pixel/${night.matches ? "night-" : ""}${name}.png`] ?? "";
    images.set(name, found);
  }
  return found.complete && found.naturalWidth > 0 ? found : undefined;
}
