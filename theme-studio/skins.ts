// What makes each theme. The building and everyone's places are the same in all of them.
import * as THREE from "three";

import { Builder, type Color, CREAM, DARK_WOOD, INK, PAPER, WOOD } from "./builder";

/** Small things in the air over the garden. All speeds are in drawn pixels a second. */
interface Air {
  colors: Color[];
  /** How many there are in 100 by 100 pixels. */
  amount: number;
  /** Down, or up when negative. */
  fall: number;
  /** To the right. */
  wind: number;
  /** How far they swing from side to side. */
  sway?: number;
  /** Width and height of the larger ones. The others are one pixel. */
  size?: [number, number];
  /** They light up and go out again. */
  blinks?: boolean;
}

export interface Skin {
  name: string;
  /** Two stripes, tufts and flowers. */
  lawn: { day: Color[]; night: Color[]; flowers?: number };
  /** Other colours for parts of the building. */
  paint?: Record<Color, Color>;
  /** Replaces the plant in the rooms. */
  pot?(b: Builder): void;
  /** Along the back wall of every studio. */
  lights?: { colors: Color[]; size?: number };
  studio?(b: Builder): void;
  outerWall?(b: Builder): void;
  entrance?(b: Builder): void;
  door?(b: Builder): void;
  /** Stands next to the front door, on the point 0, 0, 0. */
  feature?(): THREE.Object3D;
  hat?(head: Builder, cloth: Color): void;
  /** Replaces trees and other things in the garden, or adds some for `extras`. */
  garden?: Record<string, () => THREE.Object3D>;
  extras?: { sprite: string; x: number; z: number }[];
  /** Half as wide as the shadow under each thing in the garden. */
  shadows?: Record<string, number>;
  /** The light around a thing at night: how far, and in which colour. */
  glow?: Record<string, { reach: number; color: string; flickers?: boolean }>;
  air: { day: Air; night: Air };
}

const garden: Skin = {
  name: "Garden",
  lawn: { day: ["#b9cb97", "#b1c48f", "#a3b883", "#f3ead2"], night: ["#26343a", "#233036", "#2f4144", "#51606a"] },
  air: {
    day: { colors: ["#fffbea"], amount: 0.5, fall: -0.6, wind: 2, sway: 2 },
    night: { colors: ["#f2e58a"], amount: 1.2, fall: -0.5, wind: 0.8, sway: 4, blinks: true },
  },
};

/** A model that stands on the point 0, 0, 0. */
const model = (build: (b: Builder) => void) => () => {
  const b = new Builder();
  build(b);
  return b.group;
};

/** Places spread evenly around a point. */
const around = (count: number, radius: number, turn = 0) =>
  Array.from({ length: count }, (_, index) => {
    const angle = turn + (index * Math.PI * 2) / count;
    return [Math.sin(angle) * radius, Math.cos(angle) * radius, angle] as const;
  });

const lampPost = (b: Builder) => {
  b.can(INK, 0.22, 0.14, 0, 0, 0);
  b.can(INK, 0.08, 2.1, 0, 0, 0);
};

const bench = (b: Builder) => {
  for (const x of [-1, 1]) b.box(INK, 0.14, 0.5, 0.6, x, 0, 0);
  b.box(WOOD, 2.5, 0.12, 0.7, 0, 0.5, 0);
  b.box(WOOD, 2.5, 0.4, 0.1, 0, 0.8, -0.36);
};

// ---- Christmas

const SNOW = "#f4f8fa";
const PINE = "#4f7f63";
const GOLD = "#e8b84a";
const GIFTS = ["#3f7f7c", "#b07f2e", "#7a5576", "#4c5f8f"];

function pine(b: Builder, size: number, hasSnow: boolean, bulbs: Color[] = []) {
  b.can("#7a5a42", 0.22 * size, 0.6 * size, 0, 0, 0);
  const tiers = [[1.35, 1.5, 0.45], [1.08, 1.35, 1.35], [0.78, 1.25, 2.2]] as const;
  tiers.forEach(([radius, height, y], tier) => {
    b.can(PINE, radius * size, height * size, 0, y * size, 0, 0.06);
    if (hasSnow) b.can(SNOW, radius * 0.6 * size, height * 0.56 * size, 0, (y + height * 0.47) * size, 0, 0.05);
    if (!bulbs.length) return;
    around(7 - tier, radius * 0.86 * size, tier * 0.5).forEach(([x, z], index) => {
      const bulb = b.ball(bulbs[(index + tier) % bulbs.length]!, 0.13 * size, x, (y + 0.2) * size, z);
      b.shine(bulb, bulbs[(index + tier) % bulbs.length]!);
    });
  });
}

function gift(b: Builder, color: Color, size: number, x: number, z: number) {
  b.box(color, size, size * 0.8, size, x, 0, z);
  b.box(GOLD, size * 0.22, size * 0.82, size * 1.03, x, 0, z);
  b.box(GOLD, size * 1.03, size * 0.82, size * 0.22, x, 0, z);
  b.ball(GOLD, size * 0.17, x, size * 0.9, z);
}

const christmas: Skin = {
  name: "Christmas",
  lawn: { day: ["#edf3f5", "#e5edf1", "#cddce3", "#ffffff"], night: ["#3a4a66", "#35445f", "#4c5f7e", "#8ea2c4"], flowers: 6 },
  paint: { "#d8cab2": SNOW },
  lights: { colors: ["#ffd766", "#7fe0b0", "#ff9a5c", "#8cc4ff"] },
  pot(b) {
    b.can("#b8694a", 0.34, 0.5, 0, 0, 0, 0.44);
    const tree = b.part(0, 0.35, 0);
    pine(tree, 0.5, false, ["#ffd766", "#ff9a5c"]);
  },
  studio(b) {
    b.box(SNOW, 11, 0.1, 0.42, 5.5, 3.14, -11.1);
  },
  outerWall(b) {
    b.box(SNOW, 0.5, 0.1, 22.6, -0.22, 3.14, 0);
  },
  door(b) {
    b.box(SNOW, 2.9, 0.1, 0.34, 30.6, 3.14, 11.1);
    const wreath = b.ring(PINE, 0.36, 0.13, 30.6, 2.62, 11.28);
    wreath.castShadow = false;
    b.ball(GOLD, 0.12, 30.6, 2.28, 11.4);
  },
  feature: model((b) => {
    pine(b, 0.72, false, ["#ffd766", "#ff9a5c", "#8cc4ff"]);
    b.shine(b.ball(GOLD, 0.2, 0, 2.6, 0), "#ffe08a");
    gift(b, GIFTS[0]!, 0.5, -0.75, 0.75);
    gift(b, GIFTS[2]!, 0.38, 0.05, 1.05);
  }),
  hat(head, cloth) {
    const hat = head.part(0, 0.52, -0.08);
    hat.group.rotation.x = -0.2;
    hat.can(cloth, 0.46, 0.62, 0, 0.1, 0, 0.12);
    hat.can(PAPER, 0.53, 0.17, 0, 0, 0);
    hat.ball(cloth, 0.17, 0.12, 0.74, 0);
    hat.ball(PAPER, 0.17, 0.3, 0.66, 0.05);
  },
  garden: {
    tree: model((b) => pine(b, 1.12, true, ["#ffd766", "#ff9a5c", "#8cc4ff"])),
    "tree-small": model((b) => pine(b, 0.72, true)),
    bush: model((b) => {
      b.ball(PINE, 0.7, 0, 0.3, 0);
      b.ball(PINE, 0.55, 0.75, 0.2, 0.1);
      b.ball(SNOW, 0.6, 0, 0.55, -0.02);
      b.ball(SNOW, 0.45, 0.75, 0.42, 0.08);
    }),
    bench: model((b) => {
      bench(b);
      b.box(SNOW, 2.4, 0.12, 0.6, 0, 0.62, 0);
      b.box(SNOW, 2.5, 0.1, 0.18, 0, 1.2, -0.36);
    }),
    lamp: model((b) => {
      lampPost(b);
      b.shine(b.box("#fff1c4", 0.44, 0.5, 0.44, 0, 2.1, 0), "#ffd98a");
      b.box(SNOW, 0.66, 0.2, 0.66, 0, 2.6, 0);
      b.ring(PINE, 0.2, 0.09, 0, 1.75, 0.12);
    }),
    snowman: model((b) => {
      b.ball(SNOW, 0.85, 0, 0.6, 0);
      b.ball(SNOW, 0.62, 0, 1.6, 0);
      b.ball(SNOW, 0.45, 0, 2.4, 0);
      const face = b.part(0, 2.4, 0);
      face.group.rotation.y = 0.55;
      for (const x of [-0.16, 0.16]) face.box(INK, 0.1, 0.12, 0.08, x, 0.04, 0.4);
      const nose = face.can("#e08a3c", 0.09, 0.4, 0, -0.25, 0.55, 0);
      nose.rotation.x = Math.PI / 2;
      for (const y of [-0.62, -0.95]) face.box(INK, 0.12, 0.12, 0.08, 0, y, 0.56);
      b.can("#3f7f7c", 0.5, 0.18, 0, 1.98, 0);
      b.can(INK, 0.58, 0.08, 0, 2.72, 0);
      b.can(INK, 0.36, 0.5, 0, 2.78, 0);
      for (const side of [-1, 1]) {
        const arm = b.box("#7a5a42", 0.08, 0.9, 0.08, side * 0.85, 1.4, 0);
        arm.rotation.z = side * -0.9;
      }
    }),
    gifts: model((b) => {
      gift(b, GIFTS[0]!, 0.95, 0, 0);
      gift(b, GIFTS[2]!, 0.7, 1, 0.35);
      gift(b, GIFTS[3]!, 0.55, 0.3, 1);
    }),
  },
  extras: [
    { sprite: "snowman", x: 18, z: 17.2 },
    { sprite: "gifts", x: 23.4, z: 18.4 },
  ],
  shadows: { snowman: 9, gifts: 10 },
  air: {
    day: { colors: ["#ffffff", "#ffffff", "#c3d3dc"], amount: 5, fall: 3, wind: 0.8, sway: 2, size: [2, 2] },
    night: { colors: ["#c9d6ee", "#9fb2d4"], amount: 5, fall: 3, wind: 0.8, sway: 2, size: [2, 2] },
  },
};

// ---- Halloween

const PUMPKIN = "#e0852f";
const BARK = "#5a4a4c";

function pumpkin(b: Builder, size: number, x: number, z: number, hasFace = false) {
  const whole = b.part(x, 0, z);
  whole.group.rotation.y = 0.55;
  whole.group.scale.set(size, size * 0.85, size);
  whole.ball(PUMPKIN, 0.62, 0, 0.6, 0);
  for (const [px, pz] of around(7, 0.27)) whole.ball(PUMPKIN, 0.53, px, 0.6, pz);
  whole.can("#6b7a45", 0.1, 0.34, 0, 1.12, 0, 0.07);
  if (!hasFace) return;
  const lit = (w: number, h: number, px: number, y: number, pz: number) =>
    whole.shine(whole.box("#ffe08a", w, h, 0.1, px, y, pz), "#ffd25e").castShadow = false;
  for (const px of [-0.27, 0.27]) lit(0.2, 0.2, px, 0.72, 0.74);
  lit(0.62, 0.13, 0, 0.36, 0.76);
  for (const px of [-0.2, 0.2]) lit(0.13, 0.13, px, 0.47, 0.77);
}

function bareTree(b: Builder, size: number, leaves: Color[] = []) {
  b.can(BARK, 0.32 * size, 2.3 * size, 0, 0, 0, 0.17 * size);
  const branches = [[0.7, 1.9, 0.9], [-0.75, 1.7, 1.1], [0.35, 2.4, 0.4], [-0.4, 2.5, 0.5]] as const;
  for (const [lean, y, length] of branches) {
    const branch = b.part(0, y * size, 0);
    branch.group.rotation.set(lean * 0.3, 0, -lean * 1.25);
    branch.can(BARK, 0.12 * size, (length + 0.5) * size, 0, 0, 0, 0.05);
    const twig = branch.part(0, length * 0.7 * size, 0);
    twig.group.rotation.z = lean * 1.3;
    twig.can(BARK, 0.07 * size, 0.6 * size, 0, 0, 0, 0.03);
  }
  leaves.forEach((color, index) => {
    const [x, y, z, radius] = [[0, 3.2, 0, 1.15], [0.95, 2.7, 0.3, 0.8], [-0.95, 2.65, 0.1, 0.85], [0.1, 3.95, 0.1, 0.7]][index]!;
    b.ball(color, radius! * size, x! * size, y! * size, z! * size);
  });
}

const halloween: Skin = {
  name: "Halloween",
  lawn: { day: ["#c4b78a", "#bbae80", "#a29263", "#d8893f"], night: ["#2c2839", "#282434", "#3d3750", "#a8662f"], flowers: 26 },
  lights: { colors: ["#ff9b3d", "#b58cff"], size: 0.14 },
  pot(b) {
    pumpkin(b, 0.75, 0, 0);
    pumpkin(b, 0.45, -0.7, 0.45);
  },
  studio(b) {
    // Bats between the windows.
    for (const [x, y] of [[5.45, 2.1], [6.1, 1.65]] as const) {
      b.box(INK, 0.2, 0.26, 0.06, x, y, -10.86);
      for (const side of [-1, 1]) {
        const wing = b.box(INK, 0.4, 0.14, 0.06, x + side * 0.27, y + 0.12, -10.86);
        wing.rotation.z = side * 0.45;
      }
    }
  },
  feature: model((b) => {
    pumpkin(b, 1, 0, 0, true);
    pumpkin(b, 0.55, -0.55, 1.05);
  }),
  hat(head, cloth) {
    const hat = head.part(0, 0.5, -0.1);
    hat.group.rotation.x = -0.18;
    hat.can("#413a56", 0.76, 0.07, 0, 0, 0);
    hat.can("#413a56", 0.46, 0.85, 0, 0.05, 0, 0.05);
    hat.can(cloth, 0.48, 0.18, 0, 0.06, 0, 0.42);
  },
  garden: {
    tree: model((b) => bareTree(b, 1.08, ["#c9743a", "#d88f42", "#b9603a", "#e0a252"])),
    "tree-small": model((b) => bareTree(b, 0.85)),
    bush: model((b) => {
      pumpkin(b, 0.8, 0, 0);
      pumpkin(b, 0.55, 1, 0.25);
    }),
    bench: model((b) => {
      bench(b);
      const seat = b.part(0.7, 0.62, 0.05);
      pumpkin(seat, 0.42, 0, 0, true);
    }),
    lamp: model((b) => {
      lampPost(b);
      b.shine(b.box("#ffcf8a", 0.44, 0.5, 0.44, 0, 2.1, 0), "#ff9b3d");
      b.can(INK, 0.45, 0.4, 0, 2.6, 0, 0.03);
    }),
    lantern: model((b) => pumpkin(b, 1.5, 0, 0, true)),
    graves: model((b) => {
      for (const [x, z, h] of [[0, 0, 0.95], [1.7, 0.2, 0.7]] as const) {
        b.box("#a29daa", 0.95, h, 0.28, x, 0, z);
        const top = b.can("#a29daa", 0.475, 0.28, x, h - 0.14, z);
        top.rotation.x = Math.PI / 2;
        b.box("#7d7888", 0.5, 0.08, 0.04, x, h - 0.1, z + 0.15);
        b.box("#7d7888", 0.08, 0.4, 0.04, x, h - 0.28, z + 0.15);
      }
    }),
    ghost: model((b) => {
      b.pill("#f3f1fa", 0.6, 0.9, 0, 1.25, 0);
      for (const [x, z] of around(6, 0.42)) b.ball("#f3f1fa", 0.24, x, 0.42, z);
      const face = b.part(0, 1.6, 0);
      face.group.rotation.y = 0.55;
      for (const x of [-0.2, 0.2]) face.box(INK, 0.15, 0.24, 0.08, x, 0, 0.55);
      face.box(INK, 0.2, 0.16, 0.08, 0, -0.35, 0.58);
    }),
  },
  extras: [
    { sprite: "lantern", x: 14, z: 20.4 },
    { sprite: "graves", x: 9, z: 18.4 },
    { sprite: "ghost", x: 24, z: 18.6 },
  ],
  shadows: { lantern: 12, graves: 8, ghost: 7 },
  glow: {
    lamp: { reach: 26, color: "255 160 80" },
    lantern: { reach: 28, color: "255 150 60", flickers: true },
    bench: { reach: 13, color: "255 150 60", flickers: true },
  },
  air: {
    day: { colors: ["#c9743a", "#d88f42", "#a85a34"], amount: 1.1, fall: 2.4, wind: 2, sway: 3, size: [2, 1] },
    night: { colors: ["#a8602f", "#8a4a2c"], amount: 1.1, fall: 2.4, wind: 2, sway: 3, size: [2, 1] },
  },
};

// ---- Diwali

const MARIGOLD = ["#f09a2a", "#f6bf3a"];
const LEAF = "#5c8f52";
const CLAY = "#b5653c";
const BRASS = "#d9a53f";
const FLAME = "#ffd25e";

function diya(b: Builder, size: number, x: number, z: number, y = 0) {
  b.can(CLAY, 0.2 * size, 0.18 * size, x, y, z, 0.38 * size);
  b.shine(b.ball("#ffbe4a", 0.13 * size, x, y + 0.32 * size, z), FLAME).castShadow = false;
  b.shine(b.ball("#ffbe4a", 0.08 * size, x, y + 0.47 * size, z), "#fff0b8").castShadow = false;
}

/** Marigolds on a string, hanging in arcs. */
function garland(b: Builder, from: number, to: number, y: number, z: number, arc: number) {
  const count = Math.round((to - from) / 0.24);
  for (let index = 0; index <= count; index++) {
    const x = from + ((to - from) * index) / count;
    const hang = Math.abs(Math.sin(((x - from) / arc) * Math.PI)) * 0.42;
    const flower = b.ball(MARIGOLD[index % 2]!, 0.15, x, y - hang, z);
    flower.castShadow = false;
  }
}

/** Coloured powder on the ground, in rings. */
function rangoli(b: Builder, size: number) {
  const flat = (color: Color, radius: number, x: number, z: number, y: number) => {
    b.can(color, radius * size, 0.02, x * size, y, z * size).castShadow = false;
  };
  for (const [x, z] of around(12, 1.62)) flat("#d0527f", 0.36, x, z, 0);
  flat("#f6e6c8", 1.62, 0, 0, 0.02);
  for (const [x, z] of around(8, 1.08)) flat("#3f9a94", 0.42, x, z, 0.04);
  flat("#f09a2a", 0.98, 0, 0, 0.06);
  for (const [x, z] of around(8, 0.6, 0.39)) flat("#f6d463", 0.27, x, z, 0.08);
  flat("#8a5aa0", 0.42, 0, 0, 0.1);
  flat("#f6e6c8", 0.18, 0, 0, 0.12);
}

function litTree(b: Builder, size: number) {
  b.can(DARK_WOOD, 0.28 * size, 1.7 * size, 0, 0, 0, 0.2 * size);
  const crown = [["#5f8a5a", 1.35, 0, 2.6, 0], ["#6f9a62", 1.05, 0.55, 3.45, 0.2], ["#7ba56d", 0.8, -0.35, 3.9, 0.25]] as const;
  for (const [color, radius, x, y, z] of crown) {
    b.ball(color, radius * size, x * size, y * size, z * size);
    [-0.5, 0.35, 1.2, 2.0].forEach((angle, index) => {
      const [height, out] = [(index % 2 ? 0.35 : -0.25) * radius, radius * 0.95];
      const bulb = b.ball(MARIGOLD[index % 2]!, 0.12, (x + Math.sin(angle) * out) * size, (y + height) * size, (z + Math.cos(angle) * out) * size);
      b.shine(bulb, index % 2 ? "#ffe08a" : "#ffb347");
    });
  }
}

const marigolds = (b: Builder) => {
  b.ball(LEAF, 0.7, 0, 0.3, 0);
  b.ball(LEAF, 0.55, 0.8, 0.2, 0.1);
  const flowers = [[-0.35, 0.85, 0.3], [0.15, 1, 0.1], [0.1, 0.65, 0.62], [-0.45, 0.45, 0.55], [0.6, 0.65, 0.45], [1, 0.7, 0.2], [0.85, 0.35, 0.62]] as const;
  flowers.forEach(([x, y, z], index) => b.ball(MARIGOLD[index % 2]!, 0.19, x, y, z));
};

const diwali: Skin = {
  name: "Diwali",
  lawn: { day: ["#c2cc8e", "#bac586", "#a5b273", "#f0a23c"], night: ["#2a2c44", "#262840", "#3a3d5c", "#c98a3a"], flowers: 14 },
  lights: { colors: ["#ffd25e", "#ff9d4d", "#ffe9a8", "#ff8fb0"] },
  pot(b) {
    b.can(CLAY, 0.34, 0.6, 0, 0, 0, 0.44);
    const flowers = b.part(-0.1, 0.55, 0);
    flowers.group.scale.setScalar(0.72);
    marigolds(flowers);
  },
  entrance(b) {
    const floor = b.part(30.6, 0.06, 7.7);
    rangoli(floor, 0.62);
  },
  door(b) {
    garland(b, 29.45, 31.75, 2.85, 11.28, 0.77);
  },
  feature: model((b) => {
    b.can(BRASS, 0.42, 0.14, 0, 0, 0, 0.3);
    b.can(BRASS, 0.09, 1.25, 0, 0.14, 0);
    b.ball(BRASS, 0.17, 0, 0.75, 0);
    b.can(BRASS, 0.12, 0.14, 0, 1.35, 0, 0.5);
    for (const [x, z] of around(5, 0.38, 0.3)) b.shine(b.ball("#ffbe4a", 0.13, x, 1.62, z), FLAME);
    diya(b, 0.9, -0.55, 0.75);
    diya(b, 0.9, 0.2, 1);
  }),
  garden: {
    tree: model((b) => litTree(b, 1)),
    "tree-small": model((b) => litTree(b, 0.66)),
    bush: model(marigolds),
    lamp: model((b) => {
      lampPost(b);
      b.box(INK, 0.7, 0.08, 0.08, 0.3, 2.1, 0);
      // A paper lantern with tails.
      const paper = b.add(new THREE.OctahedronGeometry(0.46), "#f08a3c", 0.6, 1.66, 0);
      b.shine(paper, "#ffab4d");
      b.shine(b.can("#f6d463", 0.3, 0.12, 0.6, 1.6, 0), "#ffe08a");
      for (const x of [0.44, 0.6, 0.76]) b.box("#d0527f", 0.08, 0.5, 0.08, x, 0.75, 0);
    }),
    stone: model((b) => {
      b.box("#d8cab2", 2, 0.06, 1.2, 0, 0, 0);
      diya(b, 0.8, -1.35, 0);
      diya(b, 0.8, 1.35, 0);
    }),
    rangoli: model((b) => {
      rangoli(b, 1.35);
      for (const [x, z] of around(6, 2.55)) diya(b, 0.95, x, z);
    }),
    lights: model((b) => {
      for (const [x, z] of [[0, 0], [0.9, 0.35], [0.2, 0.95]] as const) diya(b, 1.5, x, z);
    }),
  },
  extras: [
    { sprite: "rangoli", x: 14, z: 20.7 },
    { sprite: "lights", x: 24.6, z: 17.2 },
    { sprite: "lights", x: 9.4, z: 17.2 },
  ],
  shadows: { rangoli: 0, lights: 0 },
  glow: {
    lamp: { reach: 24, color: "255 170 80" },
    rangoli: { reach: 38, color: "255 190 90", flickers: true },
    lights: { reach: 18, color: "255 190 90", flickers: true },
    stone: { reach: 17, color: "255 190 90", flickers: true },
  },
  air: {
    day: { colors: MARIGOLD, amount: 0.9, fall: 2.2, wind: 1.2, sway: 3, size: [2, 1] },
    night: { colors: ["#ffd98a", "#ffb35c"], amount: 1.6, fall: -2.2, wind: 0.6, sway: 2, blinks: true },
  },
};

// ---- Blossom

const PETALS = ["#f0b3c4", "#f6c9d5", "#fbdde4"];

function cherry(b: Builder, size: number) {
  b.can("#7a5a52", 0.26 * size, 1.9 * size, 0, 0, 0, 0.16 * size);
  const branch = b.part(0, 1.3 * size, 0);
  branch.group.rotation.z = 0.85;
  branch.can("#7a5a52", 0.13 * size, 1.2 * size, 0, 0, 0, 0.08 * size);
  const crown = [[0, 1.15, 0.2, 2.75, 0], [1, 0.85, -0.95, 2.5, 0.2], [0, 0.8, 1.15, 2.85, 0.15], [1, 0.9, 0.35, 3.55, 0.1], [2, 0.62, -0.4, 3.45, 0.45], [2, 0.5, 0.9, 3.3, 0.55]] as const;
  for (const [color, radius, x, y, z] of crown) b.ball(PETALS[color]!, radius * size, x * size, y * size, z * size);
}

const blossom: Skin = {
  name: "Blossom",
  lawn: { day: ["#c5d9a6", "#bdd29d", "#a9c188", "#f3bccb"], night: ["#28383a", "#253436", "#334748", "#a07a90"], flowers: 34 },
  lights: { colors: ["#ffd9e2", "#fff3d6", "#ffb9cc"], size: 0.17 },
  pot(b) {
    b.box("#6f8f9a", 0.95, 0.4, 0.7, 0, 0, 0);
    const tree = b.part(0, 0.35, 0);
    cherry(tree, 0.42);
  },
  door(b) {
    for (const x of [29.75, 31.45]) {
      b.shine(b.ball("#f6c9d5", 0.27, x, 2.45, 11.3), "#ffc4d4");
      b.box(INK, 0.24, 0.07, 0.24, x, 2.66, 11.3);
    }
  },
  feature: model((b) => {
    b.can("#6f8f9a", 0.24, 0.85, 0, 0, 0, 0.36);
    for (const [lean, length] of [[-0.45, 1.15], [0.1, 1.4], [0.55, 1]] as const) {
      const twig = b.part(0, 0.8, 0);
      twig.group.rotation.z = -lean;
      twig.can("#7a5a52", 0.05, length, 0, 0, 0);
      for (let index = 1; index < 5; index++) twig.ball(PETALS[index % 3]!, 0.19, index % 2 ? 0.12 : -0.12, (length * index) / 4, 0.05);
    }
  }),
  hat(head) {
    const flower = head.part(0.36, 0.62, 0.22);
    for (const [x, y] of around(5, 0.13)) flower.ball("#f0a3b8", 0.11, x, y, 0);
    flower.ball("#f6d463", 0.09, 0, 0, 0.09);
  },
  garden: {
    tree: model((b) => cherry(b, 1.12)),
    "tree-small": model((b) => cherry(b, 0.74)),
    bush: model((b) => {
      b.ball("#7fa56c", 0.7, 0, 0.35, 0);
      b.ball("#8fb37a", 0.55, 0.75, 0.25, 0.1);
      const flowers = [[-0.3, 0.85, 0.35], [0.2, 0.95, 0.2], [0.05, 0.5, 0.7], [0.65, 0.65, 0.45], [1.05, 0.6, 0.3]] as const;
      flowers.forEach(([x, y, z], index) => b.ball(PETALS[index % 2]!, 0.17, x, y, z));
    }),
    lamp: model((b) => {
      const stone = "#b3b0ac";
      b.box(stone, 0.8, 0.16, 0.8, 0, 0, 0);
      b.can(stone, 0.18, 0.95, 0, 0.16, 0);
      b.box(stone, 0.8, 0.12, 0.8, 0, 1.1, 0);
      b.shine(b.box("#fff1d0", 0.5, 0.46, 0.5, 0, 1.22, 0), "#ffdf9a");
      const roof = b.can(stone, 0.78, 0.4, 0, 1.68, 0, 0.1);
      roof.geometry = new THREE.CylinderGeometry(0.1, 0.78, 0.4, 4, 1, false, Math.PI / 4);
    }),
    pond: model((b) => {
      const oval = (color: Color, radius: number, height: number, y: number) => {
        const flat = b.can(color, radius, height, 0, y, 0);
        flat.scale.x = 1.5;
        flat.castShadow = false;
      };
      oval("#c9c5ba", 1.75, 0.12, 0);
      oval("#8cc3cd", 1.5, 0.02, 0.12);
      for (const [x, z] of [[-1.2, 0.5], [1.1, -0.6], [1.5, 0.3]] as const) {
        b.can("#7fa56c", 0.36, 0.04, x, 0.14, z);
        b.ball("#f0b3c4", 0.14, x + 0.1, 0.24, z);
      }
      for (const [x, z, turn] of [[-0.1, 0.4, 0.5], [0.3, -0.5, 2.2]] as const) {
        const fish = b.box("#ee8a4a", 0.6, 0.04, 0.2, x, 0.14, z);
        fish.rotation.y = turn;
        fish.castShadow = false;
      }
    }),
    picnic: model((b) => {
      b.box("#f7efe2", 2.6, 0.05, 2, 0, 0, 0);
      for (const x of [-0.85, 0, 0.85]) b.box("#e9a5b6", 0.34, 0.02, 2, x, 0.05, 0);
      for (const z of [-0.6, 0.15]) b.box("#e9a5b6", 2.6, 0.02, 0.3, 0, 0.05, z);
      b.box("#c98b5f", 0.8, 0.45, 0.55, -0.6, 0.06, -0.3);
      b.box("#a5713f", 0.84, 0.08, 0.6, -0.6, 0.5, -0.3);
      b.can("#6f8f9a", 0.16, 0.4, 0.45, 0.06, 0.1);
      b.can(PAPER, 0.28, 0.06, 0.8, 0.06, -0.5);
    }),
  },
  extras: [
    { sprite: "pond", x: 14, z: 20.7 },
    { sprite: "picnic", x: 9.6, z: 18 },
  ],
  shadows: { pond: 0, picnic: 0, lamp: 6 },
  glow: { lamp: { reach: 22, color: "255 220 160" } },
  air: {
    day: { colors: ["#f29db4", "#fbdde4"], amount: 1.6, fall: 2.2, wind: 2.2, sway: 3, size: [2, 1] },
    night: { colors: ["#c58fa8", "#a87a96"], amount: 1.6, fall: 2.2, wind: 2.2, sway: 3, size: [2, 1] },
  },
};

// ---- Beach

const PALM = "#5f9a62";
const SAND = "#e2c78f";

function palm(b: Builder, size: number) {
  let [x, y] = [0, 0];
  for (let index = 0; index < 7; index++) {
    b.can(index % 2 ? "#a97f56" : "#b98e63", (0.27 - index * 0.015) * size, 0.52 * size, x, y, 0, (0.22 - index * 0.015) * size);
    x += (0.05 + index * 0.028) * size;
    y += 0.46 * size;
  }
  around(8, 1, 0.2).forEach(([, , angle], index) => {
    const leaf = b.part(x, y + 0.05 * size, 0);
    leaf.group.rotation.set(0, angle, 0);
    const color = index % 2 ? PALM : "#74ad6c";
    for (let part = 0; part < 4; part++) {
      const piece = leaf.box(color, (0.5 - part * 0.09) * size, 0.09 * size, 0.62 * size, 0, (0.12 - part * part * 0.13) * size, (0.3 + part * 0.46) * size);
      piece.rotation.x = 0.1 + part * 0.27;
    }
  });
  for (const [cx, cz] of around(3, 0.22 * size, 0.4)) b.ball("#7a5a42", 0.17 * size, x + cx, y - 0.12 * size, cz);
}

function board(b: Builder, color: Color, stripe: Color) {
  const flat = b.ball(color, 1, 0, 1.15, 0);
  flat.scale.set(0.38, 1.2, 0.09);
  const line = b.ball(stripe, 1, 0, 1.15, 0.03);
  line.scale.set(0.12, 1.12, 0.09);
}

const beach: Skin = {
  name: "Beach",
  lawn: { day: ["#efdcb0", "#ead6a7", "#d9c292", "#fff6df"], night: ["#47455c", "#434157", "#575570", "#8a86a4"], flowers: 9 },
  paint: { "#b9a88f": "#c6a277", "#d8cab2": "#e8d9b8" },
  lights: { colors: ["#ffe08a", "#8fe0d6", "#ffb08a"] },
  pot(b) {
    b.can("#4f93a0", 0.34, 0.5, 0, 0, 0, 0.44);
    const tree = b.part(-0.1, 0.4, 0);
    palm(tree, 0.45);
  },
  studio(b) {
    // A picture of the sea.
    b.box(PAPER, 1.5, 0.95, 0.1, 5.7, 1.6, -10.86);
    b.box("#f6d9a8", 1.26, 0.71, 0.12, 5.7, 1.72, -10.85);
    b.box("#f0a45c", 0.36, 0.3, 0.14, 5.9, 1.98, -10.85);
    b.box("#4f93a0", 1.26, 0.3, 0.16, 5.7, 1.72, -10.85);
  },
  feature: model((b) => {
    const left = b.part(-0.3, 0, 0);
    left.group.rotation.set(-0.1, 0.35, 0.06);
    board(left, "#58b0ac", "#fff3e0");
    const right = b.part(0.5, 0, 0.25);
    right.group.rotation.set(-0.1, 0.35, -0.06);
    board(right, "#f0b45c", "#fff3e0");
  }),
  hat(head, cloth) {
    const hat = head.part(0, 0.52, -0.08);
    hat.group.rotation.x = -0.16;
    hat.can("#e3c17a", 0.8, 0.07, 0, 0, 0);
    hat.can("#e3c17a", 0.47, 0.36, 0, 0.05, 0, 0.38);
    hat.can(cloth, 0.49, 0.13, 0, 0.06, 0);
  },
  garden: {
    tree: model((b) => palm(b, 1.15)),
    "tree-small": model((b) => palm(b, 0.78)),
    bush: model((b) => {
      b.ball("#a8a29c", 0.55, 0, 0.2, 0);
      b.ball("#b8b2aa", 0.38, 0.7, 0.1, 0.25);
      for (const [x, z, angle] of around(6, 0.2)) {
        const blade = b.box("#8fae62", 0.1, 0.95, 0.1, -0.55 + x, 0, 0.2 + z);
        blade.rotation.set(Math.cos(angle) * 0.35, 0, -Math.sin(angle) * 0.35);
      }
    }),
    bench: model((b) => {
      // A deck chair.
      for (const z of [-0.45, 0.45]) b.box(WOOD, 2.1, 0.1, 0.1, 0, 0.35, z);
      for (const x of [-0.8, 0.8]) for (const z of [-0.45, 0.45]) b.box(WOOD, 0.1, 0.38, 0.1, x, 0, z);
      for (let index = 0; index < 5; index++) b.box(index % 2 ? "#fff3e0" : "#4f93a0", 0.28, 0.08, 0.85, 0.75 - index * 0.28, 0.44, 0);
      const back = b.part(-0.5, 0.46, 0);
      back.group.rotation.z = 0.8;
      for (let index = 0; index < 4; index++) back.box(index % 2 ? "#4f93a0" : "#fff3e0", 0.08, 0.28, 0.85, 0, index * 0.28, 0);
    }),
    lamp: model((b) => {
      b.can("#b98e63", 0.1, 2, 0, 0, 0);
      b.can("#8d6a4c", 0.14, 0.4, 0, 1.9, 0, 0.27);
      b.shine(b.ball("#ffb347", 0.24, 0, 2.45, 0), "#ffb347");
      b.shine(b.ball("#ffd98a", 0.15, 0.02, 2.75, 0), "#ffe08a");
    }),
    stone: model((b) => {
      for (const z of [-0.36, 0.36]) b.box("#c6a277", 2.2, 0.08, 0.6, 0, 0, z);
    }),
    umbrella: model((b) => {
      b.box("#7fc4c0", 2.3, 0.05, 1.25, 1.1, 0, 0.9);
      b.box("#fff3e0", 0.3, 0.02, 1.25, 1.7, 0.05, 0.9);
      const tilted = b.part(0, 0, 0);
      tilted.group.rotation.z = -0.14;
      tilted.can(PAPER, 0.07, 2.7, 0, 0, 0);
      for (let index = 0; index < 8; index++) {
        const slice = new THREE.CylinderGeometry(0.05, 1.75, 0.75, 3, 1, false, (index * Math.PI) / 4, Math.PI / 4);
        tilted.add(slice, index % 2 ? "#fff3e0" : "#f0a45c", 0, 2.55, 0);
      }
      tilted.ball(PAPER, 0.1, 0, 2.98, 0);
    }),
    castle: model((b) => {
      b.box(SAND, 1.7, 0.6, 1.3, 0, 0, 0);
      for (const [x, z, h] of [[-0.8, 0.6, 1], [0.8, 0.6, 1], [-0.8, -0.6, 1], [0.8, -0.6, 1], [0, 0, 1.35]] as const) {
        b.can(SAND, 0.36, h, x, 0, z, 0.3);
        b.can("#d3b478", 0.36, 0.36, x, h, z, 0.03);
      }
      b.box("#8a6b45", 0.36, 0.36, 0.06, 0, 0, 0.66);
      b.box(INK, 0.04, 0.5, 0.04, 0, 1.65, 0);
      b.box("#4f93a0", 0.34, 0.2, 0.04, 0.18, 1.94, 0);
    }),
    ball: model((b) => {
      const ball = b.part(0, 0.5, 0);
      ball.group.rotation.set(0.5, 0, 0.4);
      for (let index = 0; index < 6; index++) {
        const slice = new THREE.SphereGeometry(0.5, 4, 10, (index * Math.PI) / 3, Math.PI / 3);
        ball.add(slice, ["#f0b45c", CREAM, "#4f93a0"][index % 3]!, 0, 0, 0);
      }
    }),
  },
  extras: [
    { sprite: "umbrella", x: 14, z: 20.2 },
    { sprite: "castle", x: 24.6, z: 18 },
    { sprite: "ball", x: 10.2, z: 17 },
  ],
  shadows: { umbrella: 13, castle: 11, ball: 6, bush: 8 },
  glow: { lamp: { reach: 26, color: "255 180 90", flickers: true } },
  air: {
    // Sand in the wind.
    day: { colors: ["#d3b87f", "#fff6df"], amount: 1.2, fall: 0.4, wind: 4, size: [3, 1] },
    night: { colors: ["#6a6782", "#7d7994"], amount: 1.2, fall: 0.4, wind: 4, size: [3, 1] },
  },
};

export const skins = { garden, christmas, halloween, diwali, blossom, beach } satisfies Record<string, Skin>;
