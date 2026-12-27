// The office's layout, and the chosen theme's look. Everyone keeps their place when the theme changes.
import layout from "../../themes/layout.json";
import "../../themes/theme.css";
import { night } from "../appearance";

export type RoomName = keyof typeof layout.rooms;
export type Pose = keyof typeof layout.people.frames | "need";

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

export const theme = { ...layout, rooms: layout.rooms as Record<RoomName, Room> };

/** Small things in the air over the garden, such as snow. Speeds are in drawn pixels a second. */
export interface Air {
  colors: string[];
  /** How many there are in 100 by 100 pixels. */
  amount: number;
  /** Down, or up when negative. */
  fall: number;
  wind: number;
  sway?: number;
  /** Width and height of the larger ones. The others are one pixel. */
  size?: number[];
  blinks?: boolean;
}

/** What a theme changes. Made by `theme-studio`. */
interface Skin {
  name: string;
  /** Where each thing is in the image, its size, and where to draw it. */
  sprites: Record<string, number[]>;
  /** More things in the garden. */
  extras: { sprite: string; x: number; z: number }[];
  /** Half as wide as the shadow under a thing in the garden. */
  shadows: Record<string, number>;
  /** The light around a thing in the garden at night. */
  glow: Record<string, { reach: number; color: string; flickers?: boolean }>;
  air: { day: Air; night: Air };
}

const FIRST = "garden";
const KEY = "theme";
const idOf = (path: string) => path.split("/").at(-2)!;

const skins = new Map(
  Object.entries(import.meta.glob<Skin>("../../themes/*/skin.json", { eager: true, import: "default" })).map(
    ([path, found]) => [idOf(path), found],
  ),
);
/** Only their addresses. An image is loaded when it is drawn. */
const files = import.meta.glob<string>("../../themes/*/*.png", { eager: true, query: "?url", import: "default" });
const images = new Map<string, HTMLImageElement>();

export const themes = [...skins].map(([id, { name }]) => ({ id, name }));

const saved = localStorage.getItem(KEY);
let chosen = saved && skins.has(saved) ? saved : FIRST;
export let skin = skins.get(chosen)!;

export const chosenTheme = () => chosen;

export function chooseTheme(id: string) {
  const found = skins.get(id);
  if (!found) return;
  [chosen, skin] = [id, found];
  localStorage.setItem(KEY, id);
  images.clear();
}

// Only the images in use stay in memory.
night.addEventListener("change", () => images.clear());

/** Loads an image the first time it is needed. Returns nothing until it can be drawn. */
export function image(name: string, onLoad: () => void) {
  let found = images.get(name);
  if (!found) {
    const file = `${night.matches ? "night-" : ""}${name}.png`;
    found = new Image();
    found.onload = onLoad;
    // A theme that doesn't change how people look has no images of them.
    found.src = files[`../../themes/${chosen}/${file}`] ?? files[`../../themes/${FIRST}/${file}`] ?? "";
    images.set(name, found);
  }
  return found.complete && found.naturalWidth > 0 ? found : undefined;
}
