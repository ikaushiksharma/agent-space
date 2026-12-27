// Where everything stands, in metres or so. x runs along the corridor and z towards the viewer.
// The same numbers place the models here and the agents in the app.

/** Pixels per unit, before the angled view shortens them. */
export const SCALE = 12;
/** One studio's width. */
export const PITCH = 11;

// The view is chosen so that the next studio is exactly 112 pixels right and 38 down.
// Whole numbers let the same image repeat without a visible seam.
const right = 112 / PITCH;
const down = 38 / PITCH;
const turn = Math.acos(right / SCALE);
const tilt = Math.asin(down / (SCALE * Math.sin(turn)));

/** Direction from the floor to the camera. */
export const camera = [Math.sin(turn) * Math.cos(tilt), Math.sin(tilt), Math.cos(turn) * Math.cos(tilt)] as const;

/** How many pixels right and down one unit goes. */
export const view = {
  x: [right, down],
  y: [0, -SCALE * Math.cos(tilt)],
  z: [-SCALE * Math.sin(turn), SCALE * Math.cos(turn) * Math.sin(tilt)],
};

export const projectColors = [
  { floor: "#6f9c98", cloth: "#3f7f7c" },
  { floor: "#d3ab64", cloth: "#b07f2e" },
  { floor: "#a586a0", cloth: "#7a5576" },
  { floor: "#8f9fc0", cloth: "#4c5f8f" },
  { floor: "#9db37c", cloth: "#5d7a3c" },
  { floor: "#c79a86", cloth: "#8a5a48" },
];

export const studio = {
  door: 5.5,
  /** Agents walk along this line inside a studio. */
  aisle: -5.9,
  desks: [2.05, 5.55, 9.05],
  seat: -8.3,
  /** Where an agent stands when it needs you. */
  front: -7.1,
  label: [0.7, -4.6],
};

export interface Spot {
  x: number;
  z: number;
  /** Walk down here first, to get around the furniture. */
  via?: number;
}

export const rooms = {
  kitchen: {
    name: "Kitchen",
    x: [0, 10],
    door: 8.3,
    aisle: 4.8,
    label: [3.6, 10.3],
    spots: [
      { x: 6.9, z: 7.4 },
      { x: 2.1, z: 7.2 },
      { x: 4.5, z: 9.3, via: 6.9 },
      { x: 8.6, z: 9.2 },
      { x: 1.6, z: 9.7, via: 2.1 },
      { x: 4.5, z: 5.2 },
    ] as Spot[],
  },
  review: {
    name: "Review room",
    x: [10, 20],
    door: 15,
    aisle: 4,
    label: [11, 10.3],
    spots: [
      { x: 13.2, z: 6.3 },
      { x: 15.6, z: 6.3 },
      { x: 18.2, z: 6.6 },
      { x: 12, z: 5.6 },
      { x: 14.4, z: 5.2 },
      { x: 18.4, z: 9 },
    ] as Spot[],
  },
  library: { name: "Library", x: [20, 26.5], door: 23.2, aisle: 4, label: [23.2, 10.3], spots: [] as Spot[] },
  entrance: { name: "Front door", x: [26.5, 33], door: 30.6, aisle: 4, label: [30.2, 5.6], spots: [] as Spot[] },
};

/** New agents appear here and leaving ones disappear. */
export const outside = { x: 30.6, z: 10.4 };
