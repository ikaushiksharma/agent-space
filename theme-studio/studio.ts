// Turns the models into the theme's images. Runs in a browser, only when the theme changes.
import * as THREE from "three";

import { setLook } from "./builder";
import { camera as toCamera, garden, ground, outside, PITCH, projectColors, rooms, SCALE, studio, view } from "./layout";
import * as models from "./models";
import { type Skin, skins } from "./skins";

const SIZE = 1024;
const FAR = 140;
/** Room for a person with a raised arm. `x` and `y` are where the feet stand. */
const CELL = { w: 40, h: 50, x: 20, y: 43 };

const renderer = new THREE.WebGLRenderer({ antialias: false });
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.BasicShadowMap;

const half = SIZE / 2 / SCALE;
const camera = new THREE.OrthographicCamera(-half, half, half, -half, 0, FAR);
camera.position.set(...toCamera).multiplyScalar(FAR / 2);
camera.lookAt(0, 0, 0);

const scene = new THREE.Scene();
const sky = new THREE.HemisphereLight();
scene.add(sky);
const sun = new THREE.DirectionalLight();
sun.position.set(-16, 30, 16).multiplyScalar(1.6);
sun.castShadow = true;
sun.shadow.mapSize.set(4096, 4096);
sun.shadow.normalBias = 0.05;
Object.assign(sun.shadow.camera, { left: -45, right: 45, top: 45, bottom: -45, far: 150 });
scene.add(sun);

/** Every image is made once for each. The night's file names start with `night-`. */
const lights = [
  { prefix: "", sky: "#fff8ec", ground: "#b9a58c", ambient: 1.75, sun: "#fff0d6", direct: 2.1, people: 1 },
  { prefix: "night-", sky: "#c3c4ee", ground: "#5b5378", ambient: 0.72, sun: "#dcd2f0", direct: 0.62, people: 1.7 },
];

function light(skin: Skin, { prefix, ...now }: (typeof lights)[number]) {
  sky.color.set(now.sky);
  sky.groundColor.set(now.ground);
  sky.intensity = now.ambient;
  sun.color.set(now.sun);
  sun.intensity = now.direct;
  setLook(skin, prefix !== "");
}

const nearest = { minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter };
const drawn = new THREE.WebGLRenderTarget(SIZE, SIZE, { ...nearest, type: THREE.HalfFloatType });
drawn.depthTexture = new THREE.DepthTexture(SIZE, SIZE);
const mask = new THREE.WebGLRenderTarget(SIZE, SIZE, nearest);
const finished = new THREE.WebGLRenderTarget(SIZE, SIZE, nearest);

// Dark outer lines, soft inner lines and a limited number of shades.
const pixelLook = new THREE.ShaderMaterial({
  uniforms: { color: { value: drawn.texture }, depth: { value: drawn.depthTexture }, mask: { value: mask.texture } },
  vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }",
  fragmentShader: `
    uniform sampler2D color, depth, mask;
    float away(int x, int y) { return texelFetch(depth, ivec2(gl_FragCoord.xy) + ivec2(x, y), 0).r * ${FAR}.0; }
    void main() {
      ivec2 at = ivec2(gl_FragCoord.xy);
      if (texelFetch(mask, at, 0).r < 0.5) discard;
      vec3 shade = floor(pow(texelFetch(color, at, 0).rgb, vec3(1.0 / 2.2)) * 22.0 + 0.5) / 22.0;
      float own = away(0, 0);
      float left = away(-1, 0), right = away(1, 0), up = away(0, 1), down = away(0, -1);
      float edge = max(max(left, right), max(up, down)) - own;
      float crease = left + right + up + down - 4.0 * own;
      if (edge > 0.75) shade = mix(shade * 0.36, vec3(0.17, 0.16, 0.2), 0.45);
      else if (crease > 0.09) shade *= 0.86;
      gl_FragColor = vec4(shade, 1.0);
    }`,
  depthTest: false,
});
const page = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), pixelLook);
page.frustumCulled = false;
const pageScene = new THREE.Scene().add(page);

const white = new THREE.MeshBasicMaterial({ color: "#ffffff" });
const black = new THREE.MeshBasicMaterial({ color: "#000000" });
const shadowOnly = new THREE.MeshBasicMaterial({ colorWrite: false, depthWrite: false });

/** Uses another material for a moment, and returns how to undo it. */
function repaint(object: THREE.Object3D, material: THREE.Material) {
  const before = new Map<THREE.Mesh, THREE.Material | THREE.Material[]>();
  object.traverse((child) => {
    if (!(child instanceof THREE.Mesh)) return;
    before.set(child, child.material);
    child.material = material;
  });
  return () => before.forEach((original, mesh) => (mesh.material = original));
}

interface Around {
  /** Hides parts of the object and decides where its outline goes. */
  beside?: THREE.Object3D[];
  /** Only its shadow is seen. */
  shadowsOf?: THREE.Object3D[];
}

/** Draws one object. The middle of the image is the point 0, 0, 0. */
function shoot(object: THREE.Object3D, { beside = [], shadowsOf = [] }: Around = {}) {
  const all = [object, ...beside, ...shadowsOf];
  scene.add(...all);
  const unhide = shadowsOf.map((other) => repaint(other, shadowOnly));
  renderer.setClearColor("#000000", 0);
  renderer.setRenderTarget(drawn);
  renderer.render(scene, camera);

  const undo = [repaint(object, white), ...beside.map((other) => repaint(other, black))];
  renderer.setRenderTarget(mask);
  renderer.render(scene, camera);
  renderer.setRenderTarget(finished);
  renderer.clear();
  renderer.render(pageScene, camera);
  for (const restore of [...undo, ...unhide]) restore();
  scene.remove(...all);

  const pixels = new Uint8Array(SIZE * SIZE * 4);
  renderer.readRenderTargetPixels(finished, 0, 0, SIZE, SIZE, pixels);
  const image = new ImageData(SIZE, SIZE);
  for (let row = 0; row < SIZE; row++)
    image.data.set(pixels.subarray((SIZE - 1 - row) * SIZE * 4, (SIZE - row) * SIZE * 4), row * SIZE * 4);
  return image;
}

interface Sprite {
  name: string;
  image: ImageData;
  /** The part that is not empty. */
  x: number;
  y: number;
  w: number;
  h: number;
}

function crop(name: string, image: ImageData): Sprite {
  let [left, top, right, bottom] = [SIZE, SIZE, 0, 0];
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      if (!image.data[(y * SIZE + x) * 4 + 3]) continue;
      [left, right] = [Math.min(left, x), Math.max(right, x + 1)];
      [top, bottom] = [Math.min(top, y), Math.max(bottom, y + 1)];
    }
  if (right <= left) throw new Error(`${name} is empty`);
  if (left === 0 || top === 0 || right === SIZE || bottom === SIZE) throw new Error(`${name} does not fit`);
  return { name, image, x: left, y: top, w: right - left, h: bottom - top };
}

const canvas = (w: number, h: number) => {
  const made = document.createElement("canvas");
  [made.width, made.height] = [w, h];
  return { made, context: made.getContext("2d")! };
};

/** Puts all sprites on one sheet, in rows from tall to flat. */
function pack(sprites: Sprite[]) {
  const width = 512;
  const places: Record<string, number[]> = {};
  let [x, y, row] = [0, 0, 0];
  const sorted = sprites.toSorted((a, b) => b.h - a.h);
  const spots = sorted.map((sprite) => {
    if (x + sprite.w > width) [x, y, row] = [0, y + row + 1, 0];
    const spot = { sprite, x, y };
    [x, row] = [x + sprite.w + 1, Math.max(row, sprite.h)];
    return spot;
  });
  const { made, context } = canvas(width, y + row);
  for (const { sprite, x, y } of spots) {
    context.putImageData(sprite.image, x - sprite.x, y - sprite.y, sprite.x, sprite.y, sprite.w, sprite.h);
    places[sprite.name] = [x, y, sprite.w, sprite.h, sprite.x - SIZE / 2, sprite.y - SIZE / 2];
  }
  return { made, places };
}

function people(cloth: string, only?: models.Pose) {
  const names = (Object.keys(models.poses) as models.Pose[]).filter((pose) => (only ? pose === only : pose !== "need"));
  const count = names.reduce((sum, pose) => sum + models.poses[pose], 0);
  const { made, context } = canvas(count * CELL.w, models.looks.length * CELL.h);
  const frames: Record<string, number[]> = {};
  models.looks.forEach((look, row) => {
    let column = 0;
    for (const pose of names) {
      frames[pose] = [column, models.poses[pose]];
      for (let frame = 0; frame < models.poses[pose]; frame++) {
        const sprite = crop(pose, shoot(models.person(pose, frame, look, cloth)));
        const [x, y] = [sprite.x - SIZE / 2 + CELL.x, sprite.y - SIZE / 2 + CELL.y];
        if (x < 0 || y < 0 || x + sprite.w > CELL.w || y + sprite.h > CELL.h) throw new Error(`${pose} needs a larger cell`);
        const [left, top] = [column * CELL.w + x - sprite.x, row * CELL.h + y - sprite.y];
        context.putImageData(sprite.image, left, top, sprite.x, sprite.y, sprite.w, sprite.h);
        column++;
      }
    }
  });
  return { made, frames };
}

const moved = (object: THREE.Object3D, x: number) => {
  object.position.x += x;
  return object;
};

/** Where the entrance shows something special for the theme. */
const FEATURE = { x: 31.8, z: 8.6 };

function placed(build: () => THREE.Object3D) {
  const object = build();
  object.position.set(FEATURE.x, 0, FEATURE.z);
  return object;
}

/**
 * A piece of lawn that repeats without a seam: mown stripes along the corridor, and a few tufts and
 * flowers. One stripe is as high as one studio goes down, and an even number of them has to fit.
 */
function lawn([light, dark, tuft, flower]: string[], flowers: number) {
  const [width, height] = [view.x[0]! * PITCH * 4, view.x[1]! * PITCH * 6].map(Math.round) as [number, number];
  const { made, context } = canvas(width, height);
  const drop = height / 6;
  for (let x = 0; x < width; x++) {
    const slope = (x * drop * 4) / width;
    for (let y = 0; y < height; y++) {
      const stripe = Math.floor((((y - slope) % (drop * 2)) + drop * 2) / drop) % 2;
      context.fillStyle = (stripe ? dark : light)!;
      context.fillRect(x, y, 1, 1);
    }
  }
  // Spread by the golden ratio, so they look random but never crowd.
  const count = 22 + flowers;
  for (let index = 0; index < count; index++) {
    const [x, y] = [(index * 0.618034 * width) % width, ((index + 0.5) / count) * height].map(Math.floor) as [number, number];
    const isTuft = flowers < 10 ? index % 5 > 0 : index % 4 === 0;
    context.fillStyle = (isTuft ? tuft : flower)!;
    if (isTuft) for (const [dx, dy] of [[0, 0], [1, -1], [3, -1], [2, 0]] as const) context.fillRect(x + dx, y + dy, 1, 1);
    else context.fillRect(x, y, 2, 2);
  }
  return made;
}

async function render(skin: Skin, { prefix, people: brightness }: (typeof lights)[number]) {
  const sprites: Sprite[] = [];
  const save = (name: string, object: THREE.Object3D, around?: Around) => sprites.push(crop(name, shoot(object, around)));

  const walls = () => ({ shadowsOf: [models.studioFront(), models.divider()] });
  projectColors.forEach((color, index) => save(`studio-${index}`, models.studioRoom(color), walls()));
  const free = { floor: "#cfc5b4", cloth: "#9a9184" };
  save("studio-free", models.studioRoom(free), walls());
  studio.desks.forEach((_, desk) => {
    for (const state of models.screenStates) save(`screen-${desk}-${state}`, models.screen(desk, state), { beside: [models.studioRoom(free)] });
  });
  if (skin.lights) for (const picture of [0, 1]) save(`lights-${picture}`, models.lights(picture), { beside: [models.studioRoom(free)] });
  save("studio-front", models.studioFront());
  save("divider", models.divider());
  save("outer-wall", models.outerWall());
  const neighbours = (open: boolean) => [-PITCH, PITCH].map((x) => moved(models.corridor(open), x));
  save("corridor", models.corridor(false), { beside: neighbours(false), shadowsOf: [models.kitchen()] });
  save("corridor-open", models.corridor(true), { beside: neighbours(true) });
  save("building-end", models.buildingEnd());

  const south = { kitchen: models.kitchen, review: models.reviewRoom, library: models.library, entrance: models.entrance };
  const loose = { "kitchen-table": models.kitchenTable, "review-table": models.reviewTable, "door-frame": models.doorFrame };
  const { feature } = skin;
  save("kitchen", south.kitchen(), { shadowsOf: [loose["kitchen-table"]()] });
  save("review", south.review(), { shadowsOf: [loose["review-table"]()] });
  save("library", south.library());
  save("entrance", south.entrance(), { shadowsOf: [loose["door-frame"](), ...(feature ? [placed(feature)] : [])] });
  for (const [name, build] of Object.entries(loose)) save(name, build());
  if (feature) save("feature", placed(feature));

  for (const [name, build] of Object.entries({ ...models.plants, ...skin.garden })) save(name, build());

  const office = pack(sprites);
  const files: Record<string, HTMLCanvasElement> = { "office.png": office.made, "lawn.png": lawn(prefix ? skin.lawn.night : skin.lawn.day, skin.lawn.flowers ?? 4) };
  let frames: Record<string, number[]> = {};
  // People have to stand out from a dark room.
  sky.intensity *= brightness;
  sun.intensity *= brightness;
  // Without hats of their own, people look the same as in the first theme and its images are used.
  if (skin.hat || skin === skins.garden) {
    projectColors.forEach(({ cloth }, index) => {
      const sheet = people(cloth);
      files[`people-${index}.png`] = sheet.made;
      frames = sheet.frames;
    });
    const need = people("", "need");
    files["people-need.png"] = need.made;
    frames = { ...frames, ...need.frames };
  }

  // The same in every theme, so agents keep their places when you change it.
  const { need, ...poses } = frames;
  const layout = {
    view,
    pitch: PITCH,
    colors: projectColors.map(({ cloth }) => cloth),
    studio,
    rooms,
    outside,
    ground,
    garden,
    // Agents walk between these, so they are drawn in order of distance.
    loose: [
      { sprite: "kitchen-table", room: "kitchen", x: 4.5, z: 7.4 },
      { sprite: "review-table", room: "review", x: 14.4, z: 7.9 },
      { sprite: "door-frame", room: "entrance", x: 30.6, z: 11.1 },
      { sprite: "feature", room: "entrance", ...FEATURE },
    ],
    people: { cell: CELL, looks: models.looks.length, frames: poses, need },
  };
  const { name, extras = [], shadows = {}, glow = {}, air } = skin;
  const look = { name, sprites: office.places, extras, shadows, glow, air };

  const send = (name: string, body: BodyInit) => fetch(`/save/${id}/${name}`, { method: "POST", body });
  for (const [name, made] of Object.entries(files)) {
    const png = await new Promise<Blob | null>((resolve) => made.toBlob(resolve));
    if (!png) throw new Error(`could not save ${name}`);
    await send(prefix + name, png);
  }
  // The night has the same shapes, so its places are the same.
  if (prefix) return;
  const write = (name: string, value: object) => send(name, toJson(value));
  await write("skin.json", look);
  if (skin === skins.garden) await write("layout.json", layout);
}

const toJson = (value: object) =>
  `${JSON.stringify(value, (_, value) => (typeof value === "number" ? Math.round(value * 1e6) / 1e6 : value), 1)}\n`;

/** The theme is named in the page's address. */
const id = location.hash.slice(1) as keyof typeof skins;

async function renderAll() {
  for (const time of lights) {
    light(skins[id], time);
    await render(skins[id], time);
  }
}

renderAll().then(
  () => fetch(`/save/${id}/done`, { method: "POST" }),
  (error) => fetch(`/save/${id}/failed`, { method: "POST", body: String(error?.stack ?? error) }),
);
