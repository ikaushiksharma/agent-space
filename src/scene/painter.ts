// Draws the office at its own small size. The window enlarges it, so this stays cheap.
import { night } from "../appearance";
import { drawAir } from "./air";
import { type Office, type Person } from "./office";
import { image, type Pose, skin, theme } from "./theme";

export interface Point {
  x: number;
  y: number;
}

/** Where a place in the office is on the drawing, before the camera moves it. */
export function project(x: number, z: number, height = 0): Point {
  const { view } = theme;
  return { x: x * view.x[0]! + z * view.z[0]!, y: x * view.x[1]! + z * view.z[1]! + height * view.y[1]! };
}

/** The place on the floor at a point of the drawing. */
export function floorAt({ x, y }: Point, height = 0) {
  const [ax, bx] = theme.view.x as [number, number];
  const [az, bz] = theme.view.z as [number, number];
  const lifted = y - height * theme.view.y[1]!;
  const area = ax * bz - az * bx;
  return { x: (x * bz - az * lifted) / area, z: (ax * lifted - x * bx) / area };
}

/** The drawing's edges, for fitting it into the window. */
export function bounds(office: Office) {
  const width = office.studios.length * theme.pitch;
  const south = Math.max(...Object.values(theme.rooms).map((room) => room.x[1]!));
  return {
    left: project(0, 11.6).x - 6,
    right: project(width, -11.3).x + 6,
    top: project(0, -11.1, 3).y - 4,
    bottom: Math.max(project(south, 11.6).y, project(width, 2.6).y) + 16,
  };
}

const MAX_ROBOTS = 4;
/** Half as wide as the shadow under each thing in the garden. The rest are small. */
const gardenShadows: Record<string, number> = { tree: 14, "tree-small": 10, bush: 9, bench: 13, lamp: 4 };
const lampLight: (typeof skin.glow)[string] = { reach: 26, color: "255 214 130" };

/** Helpers stand beside their agent's desk, two by two. */
export function robotPlaces({ agent, studio, desk, leaving }: Person) {
  const count = leaving ? 0 : Math.min(MAX_ROBOTS, agent.helpers.length);
  return Array.from({ length: count }, (_, index) => ({
    x: studio * theme.pitch + theme.studio.desks[desk]! + 1.25 + (index % 2) * 1.15,
    z: theme.studio.seat + 1.1 + (index >> 1) * 1.2,
  }));
}

export class Painter {
  private readonly context: CanvasRenderingContext2D;
  private origin: Point = { x: 0, y: 0 };
  private tick = 0;

  constructor(
    context: CanvasRenderingContext2D,
    /** Called when an image has arrived and the office should be drawn again. */
    private readonly onImage: () => void,
  ) {
    this.context = context;
  }

  /**
   * `tick` counts tenths of a second and only moves arms, legs, screens and flames.
   * `breeze` counts the seconds that things in the air have moved.
   */
  draw(office: Office, origin: Point, tick: number, breeze: number) {
    this.origin = origin;
    this.tick = tick;
    this.garden(office);
    // Before the building, so it never covers a room or an agent.
    drawAir(this.context, night.matches ? skin.air.night : skin.air.day, origin, breeze);

    // From far to near. Everyone is drawn with the room they are in, so walls hide them correctly.
    const people = [...office.people.values()];
    this.sprite("outer-wall");
    office.studios.forEach((studio, index) => {
      const x = index * theme.pitch;
      const isHere = (person: Person) => person.z < -2 && Math.floor(person.x / theme.pitch) === index;
      if (index) this.sprite("divider", x);
      this.sprite(`studio-${studio ? studio.color : "free"}`, x);
      // They take turns only in pictures that are drawn anyway.
      this.sprite(`lights-${(tick >> 3) % 2}`, x);
      const owners = people.filter((person) => person.studio === index);
      for (const person of owners) this.screen(person, x);
      const robots = owners.flatMap((person) =>
        robotPlaces(person).map((place, robot) => ({
          ...place,
          draw: () => this.figure(place, `people-${person.agent.color}`, "robot", 0, (tick >> 1) + robot),
        })),
      );
      this.sorted([...robots, ...people.filter(isHere).map(this.person)]);
      this.sprite("studio-front", x);
    });
    const southEnd = Math.max(...Object.values(theme.rooms).map((room) => room.x[1]!));
    office.studios.forEach((_, index) => {
      const x = index * theme.pitch;
      this.sprite(x < southEnd ? "corridor" : "corridor-open", x);
    });
    this.sprite("building-end", office.studios.length * theme.pitch);
    this.sorted(people.filter(({ z }) => Math.abs(z) <= 2).map(this.person));
    for (const [name, room] of Object.entries(theme.rooms)) {
      this.sprite(name);
      const loose = theme.loose.filter((item) => item.room === name);
      const isHere = ({ x, z }: Person) => z > 2 && x >= room.x[0]! && x < room.x[1]!;
      this.sorted([
        ...loose.map(({ sprite, x, z }) => ({ x, z, draw: () => this.sprite(sprite) })),
        ...people.filter(isHere).map(this.person),
      ]);
    }
  }

  /** The lawn, the building's shadow, and everything that stands around it. */
  private garden(office: Office) {
    const { context, origin } = this;
    const { width, height } = context.canvas;
    const lawn = image("lawn", this.onImage);
    context.clearRect(0, 0, width, height);
    if (!lawn) return;
    if (this.lawn?.image !== lawn) this.lawn = { image: lawn, pattern: context.createPattern(lawn, "repeat")! };
    context.save();
    context.translate(origin.x, origin.y);
    context.fillStyle = this.lawn.pattern;
    context.fillRect(-origin.x, -origin.y, width, height);
    this.shadow(office);
    context.restore();

    const { path, every, fixed, end } = theme.garden;
    for (let step = 0; step < path.count; step++) this.outside("stone", path.x, path.from + step * path.step);
    const last = office.studios.length * theme.pitch;
    const things = [
      ...office.studios.flatMap((_, index) => every.map((thing) => ({ ...thing, x: thing.x + index * theme.pitch }))),
      ...fixed.filter((thing) => thing.z > 12 || thing.x < 0 || thing.x > last),
      ...end.map((thing) => ({ ...thing, x: thing.x + last })),
      ...skin.extras,
    ];
    // All of it is beside the building, so nothing here can hide a room.
    this.sorted(things.map(({ sprite, x, z }) => ({ x, z, draw: () => this.outside(sprite, x, z) })));
  }

  /** Something on the lawn, with its shadow and, at night, its light. */
  private outside(sprite: string, x: number, z: number) {
    const foot = project(x, z, theme.ground);
    const size = skin.shadows[sprite] ?? gardenShadows[sprite] ?? 0;
    const glow = skin.glow[sprite] ?? (sprite === "lamp" ? lampLight : undefined);
    if (glow && night.matches) {
      // Not all flames at the same moment.
      const lit = glow.reach - (glow.flickers ? ((this.tick >> 2) + Math.round(x + z)) % 3 : 0);
      for (const reach of [lit, Math.round(lit * 0.65)]) this.oval(foot, reach, `rgb(${glow.color} / 0.1)`);
    }
    if (size) this.oval({ x: foot.x + size / 2, y: foot.y }, size, "rgb(30 40 45 / 0.2)");
    this.sprite(sprite, x, z, theme.ground);
  }

  private lawn?: { image: HTMLImageElement; pattern: CanvasPattern };

  /** The building's shadow falls to the right. */
  private shadow(office: Office) {
    const { context } = this;
    const [east, south] = [office.studios.length * theme.pitch + 0.6, Math.max(...Object.values(theme.rooms).map((room) => room.x[1]!)) + 0.6];
    const outline = [[0, 11.6], [south, 11.6], [south + 1.6, 10], [south + 1.6, 2.6], [east, 2.6], [east + 1.6, 1], [east + 1.6, -12.9], [0, -12.9]];
    context.fillStyle = "rgb(30 40 45 / 0.22)";
    context.beginPath();
    for (const [x, z] of outline as [number, number][]) {
      const at = project(x, z, theme.ground);
      context.lineTo(Math.round(at.x), Math.round(at.y));
    }
    context.fill();
  }

  /** Drawn in rows, because a smooth edge would not match the pixels. */
  private oval({ x, y }: Point, reach: number, color: string) {
    const [left, top] = [Math.round(x) + this.origin.x, Math.round(y) + this.origin.y];
    const tall = Math.round(reach * 0.5);
    this.context.fillStyle = color;
    for (let row = -tall; row <= tall; row++) {
      const half = Math.round(reach * Math.sqrt(1 - (row / (tall + 0.5)) ** 2));
      this.context.fillRect(left - half, top + row, half * 2, 1);
    }
  }

  private sorted(things: { x: number; z: number; draw: () => void }[]) {
    const nearness = ({ x, z }: { x: number; z: number }) => project(x, z).y;
    things.sort((a, b) => nearness(a) - nearness(b)).forEach((thing) => thing.draw());
  }

  private person = (person: Person) => ({
    x: person.x,
    z: person.z,
    draw: () => {
      const sheet = `people-${person.agent.color}`;
      const { pose, frame } = this.pose(person);
      this.figure(person, pose === "need" ? "people-need" : sheet, pose, person.look, frame);
    },
  });

  private pose(person: Person): { pose: Pose; frame: number } {
    const { tick } = this;
    if (person.path.length) return { pose: `walk-${person.direction}`, frame: tick };
    // Not everyone moves at the same moment.
    const own = tick + (person.look % 7);
    if (person.place === "front") return { pose: "need", frame: own >> 1 };
    if (person.place === "review") return { pose: "review", frame: own >> 5 };
    if (person.place === "kitchen") return { pose: "rest", frame: own >> 5 };
    if (person.agent.state === "working") return { pose: "type", frame: own >> 1 };
    return { pose: person.agent.state === "failed" ? "failed" : "sit", frame: 0 };
  }

  private figure({ x, z }: { x: number; z: number }, sheet: string, pose: Pose, look: number, frame: number) {
    const { cell, looks, frames, need } = theme.people;
    const picture = image(sheet, this.onImage);
    if (!picture) return;
    const [first, count] = (pose === "need" ? need : frames[pose]) as [number, number];
    const feet = project(x, z);
    const [left, top] = [Math.round(feet.x) + this.origin.x, Math.round(feet.y) + this.origin.y];
    const width = pose === "robot" ? 12 : 14;
    this.context.fillStyle = "rgb(44 42 51 / 0.2)";
    this.context.fillRect(left - width / 2 + 1, top - 2, width, 4);
    this.context.fillRect(left - width / 2 + 3, top - 3, width - 4, 6);
    this.context.drawImage(
      picture,
      (first + (frame % count)) * cell.w,
      (look % looks) * cell.h,
      cell.w,
      cell.h,
      left - cell.x,
      top - cell.y,
      cell.w,
      cell.h,
    );
  }

  private screen({ agent, desk, place, path, leaving }: Person, x: number) {
    const isThere = !path.length && !leaving;
    const state =
      agent.state === "needs-you" ? "need"
      : !isThere || place !== "seat" ? undefined
      : agent.state === "working" ? `work-${(this.tick >> 3) % 3}`
      : agent.state === "failed" ? "failed"
      : undefined;
    if (state) this.sprite(`screen-${desk}-${state}`, x);
  }

  /** Not every theme has everything, such as lights on the walls. */
  private sprite(name: string, x = 0, z = 0, height = 0) {
    const place = skin.sprites[name];
    const picture = place && image("office", this.onImage);
    if (!picture) return;
    const [left, top, w, h, dx, dy] = place as [number, number, number, number, number, number];
    const at = project(x, z, height);
    // One studio is a whole number of pixels, so rounding never opens a seam.
    const [toX, toY] = [Math.round(at.x) + dx + this.origin.x, Math.round(at.y) + dy + this.origin.y];
    this.context.drawImage(picture, left, top, w, h, toX, toY, w, h);
  }
}
