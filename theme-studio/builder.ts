// Simple shapes in the theme's colours. Everything in the office is built from these.
import * as THREE from "three";

import type { Skin } from "./skins";

export const INK = "#2c2a33";
export const NEED = "#cf3a26";
export const CREAM = "#f6efe2";
export const WOOD = "#caa27a";
export const DARK_WOOD = "#8d6a4c";
export const PAPER = "#fffdf8";
const SLAB = "#b9a88f";
const RIM = "#d8cab2";

export type Color = string;

const shades = new THREE.DataTexture(new Uint8Array([120, 190, 255]), 3, 1, THREE.RedFormat);
shades.minFilter = shades.magFilter = THREE.NearestFilter;
shades.needsUpdate = true;

export const SKY = "#bfe0e4";
const NIGHT_SKY = "#33457a";

let isNight = false;
/** The theme that is drawn now. */
export let skin: Skin;
const materials = new Map<Color, THREE.Material>();

/** Everything built after this belongs to this theme, by day or by night. */
export function setLook(next: Skin, night: boolean) {
  [skin, isNight] = [next, night];
  materials.clear();
}

function material(color: Color) {
  let found = materials.get(color);
  const seen = isNight && color === SKY ? NIGHT_SKY : (skin.paint?.[color] ?? color);
  if (!found) materials.set(color, (found = new THREE.MeshToonMaterial({ color: seen, gradientMap: shades })));
  return found;
}

const cube = new THREE.BoxGeometry(1, 1, 1);

/** Adds shapes to a group. Boxes and cylinders stand on their `y`. */
export class Builder {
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
  /** Something that is lit: it shines at night, whatever the light around it. */
  shine(mesh: THREE.Mesh, color: Color) {
    if (isNight) mesh.material = new THREE.MeshBasicMaterial({ color });
    return mesh;
  }
  ring(color: Color, radius: number, thickness: number, x: number, y: number, z: number) {
    return this.add(new THREE.TorusGeometry(radius, thickness, 6, 14), color, x, y, z);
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
    if (skin.pot) return skin.pot(this.part(x, 0, z));
    this.can("#b8694a", 0.34, 0.6, x, 0, z, 0.44);
    this.ball("#5f8a5a", 0.62, x, 1.15, z);
    this.ball("#7ba56d", 0.4, x + 0.25, 1.65, z + 0.1);
  }
}

