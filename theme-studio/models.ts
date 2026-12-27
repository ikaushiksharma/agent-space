// Our own furniture, rooms and people, built from simple shapes.
import * as THREE from "three";

import { PITCH, projectColors, rooms, studio } from "./layout";

export const INK = "#2c2a33";
const NEED = "#cf3a26";
const CREAM = "#f6efe2";
const WOOD = "#caa27a";
const DARK_WOOD = "#8d6a4c";
const PAPER = "#fffdf8";
const SLAB = "#b9a88f";
const RIM = "#d8cab2";

type Color = string;

const shades = new THREE.DataTexture(new Uint8Array([120, 190, 255]), 3, 1, THREE.RedFormat);
shades.minFilter = shades.magFilter = THREE.NearestFilter;
shades.needsUpdate = true;

const SKY = "#bfe0e4";
const NIGHT_SKY = "#33457a";

let isNight = false;
const materials = new Map<Color, THREE.Material>();

/** Everything built after this belongs to the day or the night. */
export function setNight(night: boolean) {
  isNight = night;
  materials.clear();
}

function material(color: Color) {
  let found = materials.get(color);
  const seen = isNight && color === SKY ? NIGHT_SKY : color;
  if (!found) materials.set(color, (found = new THREE.MeshToonMaterial({ color: seen, gradientMap: shades })));
  return found;
}

const cube = new THREE.BoxGeometry(1, 1, 1);

/** Adds shapes to a group. Boxes and cylinders stand on their `y`. */
class Builder {
  constructor(readonly group: THREE.Object3D = new THREE.Group()) {}

  add(geometry: THREE.BufferGeometry, color: Color, x: number, y: number, z: number) {
    const mesh = new THREE.Mesh(geometry, material(color));
    mesh.position.set(x, y, z);
    mesh.castShadow = mesh.receiveShadow = true;
    this.group.add(mesh);
    return mesh;
  }
  box(color: Color, w: number, h: number, d: number, x: number, y: number, z: number) {
    const mesh = this.add(cube, color, x, y + h / 2, z);
    mesh.scale.set(w, h, d);
    return mesh;
  }
  ball(color: Color, radius: number, x: number, y: number, z: number) {
    return this.add(new THREE.SphereGeometry(radius, 14, 10), color, x, y, z);
  }
  can(color: Color, radius: number, h: number, x: number, y: number, z: number, top = radius) {
    return this.add(new THREE.CylinderGeometry(top, radius, h, 14), color, x, y + h / 2, z);
  }
  pill(color: Color, radius: number, length: number, x: number, y: number, z: number) {
    return this.add(new THREE.CapsuleGeometry(radius, length, 4, 10), color, x, y, z);
  }
  part(x: number, y: number, z: number) {
    const group = new THREE.Group();
    group.position.set(x, y, z);
    this.group.add(group);
    return new Builder(group);
  }
  wall(w: number, d: number, x: number, z: number, h: number) {
    this.box(CREAM, w, h, d, x, 0, z);
    this.box(INK, w + 0.04, 0.14, d + 0.04, x, h, z);
  }
  /** A wall along the corridor with an opening. */
  wallWithDoor(from: number, to: number, door: number, z: number, h: number) {
    const [left, right] = [door - 1.1 - from, to - door - 1.1];
    this.wall(left, 0.3, from + left / 2, z, h);
    this.wall(right, 0.3, to - right / 2, z, h);
  }
  floor(color: Color, [x1, x2]: number[], [z1, z2]: number[], tiles?: Color) {
    const [width, depth] = [x2! - x1!, z2! - z1!];
    this.box(color, width, 0.04, depth, (x1! + x2!) / 2, 0, (z1! + z2!) / 2);
    if (tiles) {
      for (let x = x1! + 1; x < x2! - 0.4; x += 2)
        for (let z = z1! + 0.7 + (((x - x1! - 1) % 4) / 2); z < z2! - 0.4; z += 2) this.box(tiles, 1, 0.02, 1, x, 0.04, z);
      return;
    }
    const line = `#${new THREE.Color(color).multiplyScalar(0.9).getHexString()}`;
    for (let z = z1! + 1.5; z < z2! - 0.2; z += 1.5) this.box(line, width - 0.3, 0.02, 0.12, (x1! + x2!) / 2, 0.04, z);
  }
  slab(x1: number, x2: number, z1: number, z2: number) {
    this.box(SLAB, x2 - x1, 1.2, z2 - z1, (x1 + x2) / 2, -1.35, (z1 + z2) / 2);
  }
  /** Reaches under the floor, so no gap shows between them. */
  rim(x1: number, x2: number, z1: number, z2: number) {
    this.box(RIM, x2 - x1, 0.14, z2 - z1, (x1 + x2) / 2, -0.15, (z1 + z2) / 2);
  }
  plant(x: number, z: number) {
    this.can("#b8694a", 0.34, 0.6, x, 0, z, 0.44);
    this.ball("#5f8a5a", 0.62, x, 1.15, z);
    this.ball("#7ba56d", 0.4, x + 0.25, 1.65, z + 0.1);
  }
}

export function studioRoom(color: { floor: Color; cloth: Color }) {
  const b = new Builder();
  b.floor(color.floor, [0, PITCH], [-11, -2]);
  b.wall(PITCH, 0.4, PITCH / 2, -11.1, 3);
  for (const x of [3, 8.4]) {
    b.box(INK, 2.5, 1.45, 0.1, x, 1.15, -10.86);
    b.box(SKY, 2.2, 1.15, 0.12, x, 1.3, -10.84);
    b.box(CREAM, 0.12, 1.15, 0.14, x, 1.3, -10.82);
  }
  studio.desks.forEach((x, index) => {
    const desk = b.part(x, 0, -8.6);
    desk.box(WOOD, 2.7, 0.16, 1.2, 0, 0.95, -0.75);
    for (const side of [-1.2, 1.2]) desk.box(DARK_WOOD, 0.16, 0.95, 1, side, 0, -0.75);
    desk.box(INK, 1.5, 1.05, 0.14, 0.35, 1.25, -1.1);
    desk.box(INK, 0.2, 0.2, 0.2, 0.35, 1.1, -1.1);
    desk.box("#5a5866", 1.3, 0.85, 0.06, 0.35, 1.35, -1.01);
    desk.box("#efe6d6", 0.8, 0.06, 0.3, 0.3, 1.11, -0.5);
    desk.can(color.cloth, 0.13, 0.28, -0.85, 1.11, -0.6);
    desk.can(color.cloth, 0.36, 0.12, 0, 0.62, 0.25);
    desk.can(INK, 0.07, 0.62, 0, 0, 0.25);
    if (index === 1) desk.box(PAPER, 0.4, 0.18, 0.5, -0.4, 1.11, -0.8);
  });
  b.plant(10.2, -2.9);
  return b.group;
}

export const screenStates = ["work-0", "work-1", "work-2", "need", "failed"] as const;

/** What a desk's screen shows. Everything else about the desk is part of the room. */
export function screen(desk: number, state: (typeof screenStates)[number]) {
  const b = new Builder();
  const [x, z] = [studio.desks[desk]! + 0.35, -9.6];
  const glow = state === "need" ? "#ff5a43" : state === "failed" ? "#3a3844" : "#a5efd0";
  const panel = b.box(glow, 1.3, 0.85, 0.07, x, 1.35, z);
  panel.material = new THREE.MeshBasicMaterial({ color: glow });
  panel.castShadow = false;
  const line = (color: Color, width: number, left: number, y: number) => {
    const mesh = b.box(color, width, 0.09, 0.08, x - 0.6 + left + width / 2, y, z + 0.01);
    mesh.material = new THREE.MeshBasicMaterial({ color });
    mesh.castShadow = false;
  };
  if (state === "failed") {
    line("#d8b26a", 0.5, 0.35, 1.78);
    line("#d8b26a", 0.9, 0.15, 1.58);
  } else if (state !== "need") {
    const lengths = [0.8, 0.45, 0.95, 0.6, 0.3];
    const shift = Number(state.at(-1));
    for (let row = 0; row < 3; row++) line("#3f7f7c", lengths[(row + shift) % 5]!, 0.05 + (((row + shift) % 2) * 0.15), 2 - row * 0.24);
  }
  return b.group;
}

export function studioFront() {
  const b = new Builder();
  b.wallWithDoor(0, PITCH, studio.door, -2, 0.7);
  return b.group;
}

export function divider() {
  const b = new Builder();
  b.wall(0.3, 9, 0, -6.5, 1.5);
  return b.group;
}

export function outerWall() {
  const b = new Builder();
  b.wall(0.4, 22.6, -0.2, 0, 3);
  return b.group;
}

/** One studio's width of corridor. An open one has nothing on its other side. */
export function corridor(open: boolean) {
  const b = new Builder();
  b.floor("#dccfb8", [0, PITCH], [-2, 2]);
  for (let x = 1; x < PITCH; x += 2) b.box("#cdbda3", 0.1, 0.02, 4, x, 0.04, 0);
  if (open) {
    b.rim(0, PITCH, 1.5, 2.3);
    b.slab(0, PITCH, 2, 2.6);
  }
  return b.group;
}

/** The right edge of the last studio. */
export function buildingEnd() {
  const b = new Builder();
  b.rim(-0.5, 0.3, -11.3, 2.3);
  b.slab(0, 0.6, -11.3, 2.6);
  return b.group;
}

function room(b: Builder, { x, door }: { x: number[]; door: number }, floor: Color, tiles?: Color) {
  b.floor(floor, x, [2, 11], tiles);
  b.wallWithDoor(x[0]!, x[1]!, door, 2, 1.5);
  if (x[0] !== 0) b.wall(0.3, 9, x[0]!, 6.5, 1.5);
  b.rim(x[0]!, x[1]!, 10.5, 11.3);
  b.slab(x[0]!, x[1]!, 11, 11.6);
}

export function kitchen() {
  const b = new Builder();
  room(b, rooms.kitchen, "#dfe6d6", "#c9d5c1");
  b.box("#dfe8e6", 1.2, 2.5, 1, 0.8, 0, 2.8);
  b.box(INK, 0.08, 0.7, 0.06, 1.2, 1.3, 3.32);
  b.box("#f2ead9", 4.6, 1.05, 1, 3.9, 0, 2.8);
  b.box("#7d9b94", 4.6, 0.12, 1.1, 3.9, 1.05, 2.85);
  b.box(INK, 0.8, 0.8, 0.6, 2.5, 1.17, 2.7);
  b.can(CREAM, 0.14, 0.3, 3.5, 1.17, 2.9);
  b.can("#7a5576", 0.14, 0.3, 4, 1.17, 2.9);
  b.box("#5a5866", 0.9, 0.06, 0.6, 5.3, 1.17, 2.85);
  b.plant(0.9, 10.2);
  return b.group;
}

export function kitchenTable() {
  const b = new Builder();
  b.can(WOOD, 1.05, 0.14, 4.5, 0.95, 7.4);
  b.can(INK, 0.12, 0.95, 4.5, 0, 7.4);
  b.can("#cf8f5a", 0.2, 0.16, 4.3, 1.09, 7.3);
  b.can(CREAM, 0.13, 0.26, 4.9, 1.09, 7.6);
  return b.group;
}

export function reviewRoom() {
  const b = new Builder();
  room(b, rooms.review, "#e2b59a");
  b.box(INK, 2.9, 1.5, 0.12, 18.1, 0.5, 2.25);
  b.box(PAPER, 2.6, 1.2, 0.14, 18.1, 0.65, 2.28);
  projectColors.slice(0, 3).forEach(({ cloth }, row) => b.box(cloth, 1.6 - row * 0.35, 0.14, 0.16, 17.8, 0.85 + row * 0.36, 2.3));
  b.plant(19.2, 10.2);
  return b.group;
}

export function reviewTable() {
  const b = new Builder();
  b.box(WOOD, 5, 0.16, 1.9, 14.4, 0.95, 7.9);
  for (const x of [12.2, 16.6]) b.box(DARK_WOOD, 0.18, 0.95, 1.6, x, 0, 7.9);
  for (const x of [13, 14.4, 15.8]) b.box(PAPER, 0.55, 0.03, 0.75, x, 1.12, 7.9);
  return b.group;
}

export function library() {
  const b = new Builder();
  room(b, rooms.library, "#8fa57f");
  const books = ["#3f7f7c", "#b07f2e", "#7a5576", "#f2ead9", "#5f8a5a", "#4c5a78"];
  [4.1, 6.3, 8.5].forEach((z, shelf) => {
    b.box(DARK_WOOD, 0.7, 2.3, 2.05, 20.6, 0, z);
    for (let y = 0; y < 3; y++) {
      b.box(INK, 0.1, 0.56, 1.8, 20.95, 0.2 + y * 0.7, z);
      for (let i = 0; i < 6; i++) {
        const height = 0.36 + ((i * 7 + y) % 3) * 0.06;
        b.box(books[(i * 5 + y + shelf) % 6]!, 0.14, height, 0.24, 21, 0.22 + y * 0.7, z - 0.72 + i * 0.29);
      }
    }
  });
  b.box("#4f6b4a", 1.1, 0.5, 2.2, 24.6, 0, 7.2);
  b.box("#4f6b4a", 0.3, 0.8, 2.2, 25.1, 0.4, 7.2);
  b.can(WOOD, 0.45, 0.6, 24.5, 0, 9.3);
  b.box("#7a5576", 0.4, 0.12, 0.5, 24.5, 0.6, 9.3);
  return b.group;
}

export function entrance() {
  const b = new Builder();
  room(b, rooms.entrance, "#c9c2b6", "#bcb4a6");
  b.rim(32.5, 33.3, 2.3, 11.3);
  b.slab(33, 33.6, 2.6, 11.6);
  b.box(WOOD, 1, 1.1, 2.6, 28, 0, 5);
  b.box(DARK_WOOD, 1.1, 0.12, 2.7, 28, 1.1, 5);
  b.can("#d8b26a", 0.14, 0.12, 28.1, 1.22, 5.7);
  b.box("#5a5866", 0.1, 0.5, 0.8, 27.9, 1.22, 4.5);
  b.box("#a5563f", 2.4, 0.03, 1.5, 30.6, 0.05, 10);
  b.plant(32.2, 3.3);
  return b.group;
}

export function doorFrame() {
  const b = new Builder();
  for (const x of [29.4, 31.8]) b.box("#a5563f", 0.22, 2.9, 0.22, x, 0, 11.1);
  b.box("#a5563f", 2.8, 0.24, 0.26, 30.6, 2.9, 11.1);
  const leaf = b.box("#c98b5f", 0.12, 2.75, 1.7, 29.4, 0.05, 11.95);
  leaf.rotation.y = 0.15;
  return b.group;
}

export const looks = [
  { hair: "#4a3226", skin: "#e0b48f" },
  { hair: "#24222b", skin: "#b9835c" },
  { hair: "#9a5a2c", skin: "#edc7a5" },
  { hair: "#d8b26a", skin: "#e8bd98" },
  { hair: "#3a3a3f", skin: "#8d5f42" },
];

/** Every movement and how many pictures it has. */
export const poses = {
  "walk-n": 4,
  "walk-e": 4,
  "walk-s": 4,
  "walk-w": 4,
  type: 4,
  sit: 1,
  failed: 1,
  review: 2,
  rest: 2,
  need: 4,
  robot: 2,
} as const;
export type Pose = keyof typeof poses;

const facing: Partial<Record<Pose, number>> = {
  "walk-n": Math.PI,
  "walk-e": Math.PI / 2,
  "walk-s": 0,
  "walk-w": -Math.PI / 2,
  type: Math.PI,
  sit: Math.PI,
  failed: Math.PI,
  review: 0.1,
  rest: 0.5,
  need: 0.55,
};

export function person(pose: Pose, frame: number, look: (typeof looks)[number], projectCloth: Color) {
  if (pose === "robot") return robot(frame, projectCloth);
  const swing = Math.sin((frame * Math.PI) / 2);
  const cloth = pose === "need" ? NEED : projectCloth;
  const outer = new Builder();
  const body = outer.part(0, 0, 0);
  body.pill(cloth, 0.4, 0.38, 0, 1.02, 0);

  const head = body.part(0, 1.72, 0);
  head.ball(look.skin, 0.47, 0, 0.24, 0);
  const cap = head.add(new THREE.SphereGeometry(0.52, 14, 8, 0, Math.PI * 2, 0, Math.PI * 0.52), look.hair, 0, 0.3, -0.06);
  cap.rotation.x = -0.55;
  for (const x of [-0.17, 0.17]) head.box(INK, 0.09, 0.14, 0.06, x, 0.2, 0.43);

  const limb = (color: Color, radius: number, length: number, x: number, y: number) => {
    const part = body.part(x, y, 0);
    part.pill(color, radius, length, 0, -length / 2 - 0.05, 0);
    return part;
  };
  const [leftArm, rightArm] = [-0.48, 0.48].map((x) => {
    // A raised hand has to be seen from across the office, so that arm is longer than life.
    const isRaised = pose === "need" && x > 0;
    const arm = limb(cloth, isRaised ? 0.17 : 0.14, isRaised ? 1 : 0.42, x, 1.32);
    arm.ball(look.skin, isRaised ? 0.23 : 0.15, 0, isRaised ? -1.3 : -0.58, 0);
    return arm.group.rotation;
  }) as [THREE.Euler, THREE.Euler];
  const [leftLeg, rightLeg] = [-0.2, 0.2].map((x) => limb("#4a4754", 0.16, 0.36, x, 0.62).group.rotation) as [
    THREE.Euler,
    THREE.Euler,
  ];

  if (pose.startsWith("walk")) {
    leftLeg.x = rightArm.x = swing * 0.8;
    rightLeg.x = leftArm.x = -swing * 0.8;
  } else if (pose === "type" || pose === "sit" || pose === "failed") {
    body.group.position.y = 0.12;
    leftLeg.x = rightLeg.x = -1.4;
    if (pose === "type") {
      leftArm.x = -1.2 + swing * 0.25;
      rightArm.x = -1.2 - swing * 0.25;
    } else if (pose === "failed") {
      // Head down on the desk.
      body.group.rotation.x = 0.35;
      head.group.position.set(0, 1.5, 0.35);
      head.group.rotation.x = 0.5;
      leftArm.x = rightArm.x = -1.5;
    } else {
      body.group.rotation.x = -0.12;
    }
  } else if (pose === "need") {
    rightArm.z = 2.75 + swing * 0.2;
    body.group.position.y = Math.abs(swing) * 0.16;
  } else if (pose === "review") {
    leftArm.x = rightArm.x = -1;
    body.box(PAPER, 0.5, 0.04, 0.65, 0, 1.05, 0.62);
    head.group.rotation.set(0.15, frame ? 0.3 : -0.2, 0);
  } else if (pose === "rest") {
    rightArm.x = -1;
    body.can(PAPER, 0.13, 0.26, 0.5, 1.1, 0.5);
    head.group.rotation.y = frame ? 0.35 : -0.35;
  }
  outer.group.rotation.y = facing[pose] ?? 0;
  outer.group.scale.setScalar(1.12);
  return outer.group;
}

function robot(frame: number, cloth: Color) {
  const b = new Builder();
  const body = b.part(0, frame * 0.08, 0);
  body.box("#efe6d6", 0.6, 0.5, 0.5, 0, 0.14, 0);
  body.box(INK, 0.42, 0.18, 0.06, 0, 0.32, 0.25);
  body.box("#8b8794", 0.5, 0.14, 0.42, 0, 0, 0);
  body.box(cloth, 0.1, 0.2, 0.1, 0, 0.64, 0);
  b.group.rotation.y = 0.4;
  b.group.scale.setScalar(1.5);
  return b.group;
}

/** Everything in the garden stands on the point 0, 0, 0. */
export const plants = {
  tree() {
    const b = new Builder();
    b.can("#8d6a4c", 0.28, 1.7, 0, 0, 0, 0.2);
    b.ball("#5f8a5a", 1.35, 0, 2.6, 0);
    b.ball("#6f9a62", 1.05, 0.55, 3.45, 0.2);
    b.ball("#7ba56d", 0.8, -0.35, 3.9, 0.25);
    return b.group;
  },
  "tree-small"() {
    const b = new Builder();
    b.can("#8d6a4c", 0.2, 1, 0, 0, 0, 0.15);
    b.ball("#6f9a62", 0.95, 0, 1.7, 0);
    b.ball("#86ad72", 0.65, 0.3, 2.35, 0.15);
    return b.group;
  },
  bush() {
    const b = new Builder();
    b.ball("#5f8a5a", 0.7, 0, 0.35, 0);
    b.ball("#6f9a62", 0.55, 0.75, 0.25, 0.1);
    for (const [x, y, z] of [[-0.2, 0.95, 0.35], [0.35, 0.65, 0.6], [0.9, 0.7, 0.35]] as const) b.ball("#f0d9c4", 0.1, x, y, z);
    return b.group;
  },
  bench() {
    const b = new Builder();
    for (const x of [-1, 1]) b.box(INK, 0.14, 0.5, 0.6, x, 0, 0);
    b.box(WOOD, 2.5, 0.12, 0.7, 0, 0.5, 0);
    b.box(WOOD, 2.5, 0.4, 0.1, 0, 0.8, -0.36);
    return b.group;
  },
  lamp() {
    const b = new Builder();
    b.can(INK, 0.22, 0.14, 0, 0, 0);
    b.can(INK, 0.08, 2.1, 0, 0, 0);
    const light = b.box("#fff1c4", 0.44, 0.5, 0.44, 0, 2.1, 0);
    if (isNight) light.material = new THREE.MeshBasicMaterial({ color: "#ffd98a" });
    b.box(INK, 0.6, 0.12, 0.6, 0, 2.6, 0);
    return b.group;
  },
  stone() {
    const b = new Builder();
    b.box("#d8cab2", 2, 0.06, 1.2, 0, 0, 0);
    return b.group;
  },
};
