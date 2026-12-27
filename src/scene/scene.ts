// The office in the window: camera, name tags, pointer, and drawing only when something changes.
import { type Agent, Office, type Person } from "./office";
import { night } from "../appearance";
import { folderName, helperCount } from "../status";
import { bounds, floorAt, Painter, type Point, project, robotPlaces } from "./painter";
import { theme } from "./theme";

export type Target = { agent: string } | { desk: { project: string | null } } | { library: true } | null;
/** A room the view turns to while its panel is open. */
export type RoomInUse = "entrance" | "library" | null;

interface Events {
  onPick: (target: Target) => void;
  onHover: (agent: string | null, at: Point) => void;
}

interface Tag {
  element: HTMLElement;
  text: string;
  width: number;
  height: number;
  /** Whose tag it is. Clicking it opens that agent. */
  agent?: string;
}

/** Milliseconds between pictures while someone walks. */
const WALKING = 33;
/**
 * Agents type and wave in short bursts, then rest. It looks natural, and every new picture costs
 * the Mac about the same however little changed, so pauses are what keeps an all-day window cheap.
 */
const TYPING = 160;
const BURST = 6;
const REST = 3000;
/** Between pictures in which only snow, leaves and the like move, about one pixel at a time. */
const DRIFTING = 600;
/** While a session is open beside the office, you are looking there. */
const REST_ASIDE = 5000;
const PERSON_HEIGHT = 34;
const ROBOT_HEIGHT = 16;
const RAISED_HAND = 9;
/** Below this many points per drawn pixel, room names would cover their rooms. */
const READABLE = 1.4;

const middle = ({ x }: { x: number[] }) => ({ x: (x[0]! + x[1]!) / 2, z: 6 });

export class Scene {
  private readonly office = new Office(theme);
  private readonly painter: Painter;
  private readonly tags = new Map<string, Tag>();
  private readonly resizes: ResizeObserver;
  private readonly motion = matchMedia("(prefers-reduced-motion: reduce)");
  private readonly stop = new AbortController();

  private size = { width: 0, height: 0 };
  /** Changes when the window moves to another display. */
  private ratio = devicePixelRatio;
  /** Screen pixels per drawn pixel, always whole. */
  private scale = 1;
  private center: Point = { x: 0, y: 0 };
  private wanted: Point = { x: 0, y: 0 };
  /** The view follows the office and the selected agent until you move it yourself. */
  private isManual = false;
  private selected: string | null = null;
  private room: RoomInUse = null;
  private isHidden = false;
  private shown: { x: number; y: number; id: string; height: number }[] = [];

  private burst = 0;
  /** Agents rest until then, and only the air moves. */
  private restUntil = 0;
  private tick = 0;
  private breeze = 0;
  private timer = 0;
  private request = 0;
  private last = 0;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly layer: HTMLElement,
    private readonly events: Events,
  ) {
    const context = canvas.getContext("2d");
    if (!context) throw new Error("This window cannot draw.");
    this.painter = new Painter(context, () => this.redraw());
    this.resizes = new ResizeObserver(() => this.resize());
    this.resizes.observe(canvas.parentElement ?? canvas);
    this.listen();
  }

  dispose() {
    this.stop.abort();
    this.resizes.disconnect();
    clearTimeout(this.timer);
    cancelAnimationFrame(this.request);
    this.layer.replaceChildren();
  }

  /** `isHidden` shows numbers instead of project names. */
  update(agents: Agent[], selected: string | null, room: RoomInUse, isHidden: boolean) {
    const goal = this.focus();
    if (selected !== this.selected || room !== this.room) this.isManual = false;
    this.selected = selected;
    this.room = room;
    this.isHidden = isHidden;
    this.office.update(agents, !this.motion.matches);
    const next = this.focus();
    if (!this.isManual || goal?.x !== next?.x || goal?.z !== next?.z) this.frame();
    this.redraw();
  }

  zoom(by: 1 | -1) {
    this.isManual = true;
    this.scale = Math.max(1, Math.min(12, this.scale + by));
    this.redraw();
  }

  /** Shows the whole office, or the selected agent. */
  fit() {
    this.isManual = false;
    this.frame();
    this.redraw();
  }

  redraw() {
    cancelAnimationFrame(this.request);
    this.request = requestAnimationFrame((now) => this.draw(now));
  }

  /** The room in use, or the selected person's place, also while they are still walking there. */
  private focus() {
    if (this.room) return middle(theme.rooms[this.room]);
    return this.selected ? this.office.people.get(this.selected)?.spot : undefined;
  }

  private frame() {
    const { width, height } = this.size;
    if (!width || !height) return;
    const edge = bounds(this.office);
    const ratio = devicePixelRatio;
    const fitting = Math.min((width * ratio) / (edge.right - edge.left), ((height - 24) * ratio) / (edge.bottom - edge.top));
    const spot = this.focus();
    // Next to an open terminal the whole office would be tiny, so only one part of it is shown.
    this.scale = Math.max(1, Math.floor(fitting), spot ? Math.round(2 * ratio) : 1);
    this.wanted = spot
      ? project(spot.x, spot.z, 1.2)
      : { x: (edge.left + edge.right) / 2, y: (edge.top + edge.bottom) / 2 };
    if (this.motion.matches || !this.last) this.center = { ...this.wanted };
  }

  private resize() {
    const { clientWidth: width, clientHeight: height } = this.canvas.parentElement ?? this.canvas;
    this.size = { width, height };
    if (!this.isManual) this.frame();
    this.redraw();
  }

  private draw(now: number) {
    clearTimeout(this.timer);
    const { width, height } = this.size;
    if (!width || !height) return;
    if (this.ratio !== devicePixelRatio) {
      this.ratio = devicePixelRatio;
      this.frame();
    }
    const passed = this.last ? (now - this.last) / 1000 : 0;
    const seconds = Math.min(0.1, passed);
    // After a pause it goes on from where it was, instead of jumping.
    if (!this.motion.matches) this.breeze += Math.min(DRIFTING / 1000, passed);
    this.last = now;
    const isWalking = this.office.step(seconds);

    const gap = { x: this.wanted.x - this.center.x, y: this.wanted.y - this.center.y };
    const isMoving = Math.hypot(gap.x, gap.y) > 0.5;
    const share = isMoving ? 1 - Math.exp(-seconds * 12) : 1;
    this.center = { x: this.center.x + gap.x * share, y: this.center.y + gap.y * share };

    const ratio = devicePixelRatio;
    const [columns, rows] = [Math.ceil((width * ratio) / this.scale) + 1, Math.ceil((height * ratio) / this.scale) + 1];
    if (this.canvas.width !== columns || this.canvas.height !== rows) {
      Object.assign(this.canvas, { width: columns, height: rows });
    }
    // Whole pixels are drawn, and the rest of the way the canvas itself is moved. So it glides.
    const exact = { x: (width * ratio) / this.scale / 2 - this.center.x, y: (height * ratio) / this.scale / 2 - this.center.y };
    const origin = { x: Math.floor(exact.x), y: Math.floor(exact.y) };
    const css = this.scale / ratio;
    const rest = { x: Math.round((exact.x - origin.x - 1) * this.scale) / ratio, y: Math.round((exact.y - origin.y - 1) * this.scale) / ratio };
    Object.assign(this.canvas.style, {
      width: `${columns * css}px`,
      height: `${rows * css}px`,
      transform: `translate(${rest.x}px, ${rest.y}px)`,
    });
    if (now >= this.restUntil || isWalking) this.tick = Math.floor(now / 100);
    this.painter.draw(this.office, { x: origin.x + 1, y: origin.y + 1 }, this.tick, this.breeze);
    this.placeTags((point) => ({ x: (point.x + exact.x) * css, y: (point.y + exact.y) * css }));

    if (isMoving) this.redraw();
    else if (isWalking) this.later(WALKING);
    else if (!this.motion.matches) this.idle(now);
  }

  /** Decides when the next picture comes while nobody walks. A hidden window draws none. */
  private idle(now: number) {
    const isAside = this.selected !== null || this.room !== null;
    const isAnyoneBusy = [...this.office.people.values()].some(isBusy);
    if (isAnyoneBusy && now >= this.restUntil) {
      this.burst = (this.burst + 1) % BURST;
      if (this.burst) return this.later(TYPING);
      this.restUntil = now + (isAside ? REST_ASIDE : REST);
    }
    // With nobody at work, an office you aren't using costs nothing.
    if (!isAside && (isAnyoneBusy || document.hasFocus())) this.later(DRIFTING);
    else if (isAnyoneBusy) this.later(this.restUntil - now);
  }

  private later(delay: number) {
    this.timer = window.setTimeout(() => this.redraw(), delay);
  }

  private placeTags(toWindow: (point: Point) => Point) {
    const used = new Set<string>();
    const place = (key: string, className: string, text: string, at: Point, isCentered: boolean, agent?: string) => {
      used.add(key);
      const tag = this.tag(key, className, text);
      tag.agent = agent;
      const left = isCentered ? at.x - tag.width / 2 : at.x;
      tag.element.style.transform = `translate(${Math.round(left)}px, ${Math.round(at.y - (isCentered ? tag.height : 0))}px)`;
    };

    const css = this.scale / devicePixelRatio;
    const hasNames = css >= READABLE;
    const projectNames: (Point & { width: number; height: number })[] = [];
    this.office.studios.forEach((studio, index) => {
      const [x, z] = theme.studio.label as [number, number];
      if (!studio || !hasNames) return;
      const at = toWindow(project(index * theme.pitch + x, z));
      const name = this.isHidden ? `Project ${index + 1}` : folderName(studio.project);
      place(`studio ${index}`, "room", name, at, false);
      const { width, height } = this.tag(`studio ${index}`, "room", name);
      projectNames[index] = { ...at, width, height };
    });
    for (const [key, room] of hasNames ? Object.entries(theme.rooms) : []) {
      place(`room ${key}`, "room", room.name, toWindow(project(room.label[0]!, room.label[1]!)), false);
    }

    const people = [...this.office.people.values()].filter((person) => !person.leaving);
    this.shown = people.flatMap((person) => {
      const { id } = person.agent;
      const robots = robotPlaces(person).map(({ x, z }) => ({ id, height: ROBOT_HEIGHT, ...toWindow(project(x, z)) }));
      return [...robots, { id, height: PERSON_HEIGHT, ...toWindow(project(person.x, person.z)) }];
    });
    const boxes: { x: number; y: number; width: number; height: number }[] = [];
    const isUrgent = (person: Person) => Number(person.agent.state === "needs-you");
    for (const person of people.toSorted((a, b) => isUrgent(b) - isUrgent(a))) {
      const { id, state, outside } = person.agent;
      const name = outside ? `>_ ${person.agent.name}` : person.agent.name;
      const at = toWindow(project(person.x, person.z));
      at.y -= (PERSON_HEIGHT + (person.place === "front" ? RAISED_HAND : 0)) * css;
      const line = state === "needs-you" ? "\nNeeds you" : state === "failed" ? "\nFailed" : "";
      const className = `tag ${state} ${id === this.selected ? "selected" : ""}`;
      const { width, height } = this.tag(`agent ${id}`, className, name + line);
      // Move up until it covers no other name.
      for (let tries = 0; tries < boxes.length; tries++) {
        const other = boxes.find(
          (box) => Math.abs(box.x - at.x) < (box.width + width) / 2 + 4 && at.y > box.y - box.height - 4 && at.y - height < box.y + 4,
        );
        if (!other) break;
        at.y = other.y - other.height - 5;
      }
      boxes.push({ ...at, width, height });
      place(`agent ${id}`, className, name + line, at, true, id);
    }
    for (const person of hasNames ? people : []) {
      const { id, helpers } = person.agent;
      const places = robotPlaces(person);
      const [first, last] = [places[0], places.at(-1)];
      if (!first || !last) continue;
      // On the floor in front of them, where it covers nobody.
      const text = helpers.length === 1 ? helpers[0]! : helperCount(helpers.length);
      const at = toWindow(project((first.x + last.x) / 2, last.z));
      const { width, height } = this.tag(`helpers ${id}`, "tag helper", text);
      at.y += height + 5 * css;
      const name = projectNames[person.studio];
      const isOnName = name && at.y > name.y && at.y - height < name.y + name.height && at.x - width / 2 < name.x + name.width;
      if (isOnName) at.x = name.x + name.width + 6 + width / 2;
      place(`helpers ${id}`, "tag helper", text, at, true, id);
    }
    for (const [key, tag] of this.tags) {
      if (used.has(key)) continue;
      tag.element.remove();
      this.tags.delete(key);
    }
  }

  /** Changes the page only when the text or look did, because measuring is slow. */
  private tag(key: string, className: string, text: string) {
    let tag = this.tags.get(key);
    if (tag && tag.text === text && tag.element.className === className) return tag;
    const element = tag?.element ?? this.layer.appendChild(document.createElement("div"));
    element.className = className;
    element.textContent = text;
    tag = { element, text, width: element.offsetWidth, height: element.offsetHeight };
    this.tags.set(key, tag);
    return tag;
  }

  private listen() {
    const { canvas } = this;
    const { signal } = this.stop;
    night.addEventListener("change", () => this.redraw(), { signal });
    window.addEventListener("focus", () => this.redraw(), { signal });
    let pressed: { x: number; y: number; center: Point; dragged: boolean } | null = null;
    let pinch = 0;
    const position = (event: MouseEvent) => {
      const box = this.layer.getBoundingClientRect();
      return { x: event.clientX - box.left, y: event.clientY - box.top };
    };
    const move = (x: number, y: number) => {
      const edge = bounds(this.office);
      this.isManual = true;
      this.center = this.wanted = {
        x: Math.max(edge.left, Math.min(edge.right, x)),
        y: Math.max(edge.top, Math.min(edge.bottom, y)),
      };
      this.redraw();
    };

    canvas.addEventListener("pointerdown", (event) => {
      if (event.button) return;
      pressed = { x: event.clientX, y: event.clientY, center: this.center, dragged: false };
      canvas.setPointerCapture(event.pointerId);
    }, { signal });
    canvas.addEventListener("pointermove", (event) => {
      if (pressed) {
        const [dx, dy] = [event.clientX - pressed.x, event.clientY - pressed.y];
        pressed.dragged ||= Math.hypot(dx, dy) > 4;
        const css = this.scale / devicePixelRatio;
        if (pressed.dragged) move(pressed.center.x - dx / css, pressed.center.y - dy / css);
        this.events.onHover(null, position(event));
        return;
      }
      const target = this.targetAt(position(event));
      canvas.style.cursor = target ? "pointer" : "default";
      canvas.title = !target || "agent" in target ? "" : "desk" in target ? "Start a session here" : "Continue an older chat";
      this.events.onHover(target && "agent" in target ? target.agent : null, position(event));
    }, { signal });
    canvas.addEventListener("pointerup", (event) => {
      if (pressed && !pressed.dragged) this.events.onPick(this.targetAt(position(event)));
      pressed = null;
    }, { signal });
    canvas.addEventListener("pointercancel", () => (pressed = null), { signal });
    canvas.addEventListener("pointerleave", (event) => this.events.onHover(null, position(event)), { signal });
    canvas.addEventListener("wheel", (event) => {
      event.preventDefault();
      const css = this.scale / devicePixelRatio;
      if (!event.ctrlKey) return move(this.center.x + event.deltaX / css, this.center.y + event.deltaY / css);
      // A pinch arrives as many small steps.
      pinch -= event.deltaY;
      if (Math.abs(pinch) < 12) return;
      this.zoom(pinch > 0 ? 1 : -1);
      pinch = 0;
    }, { signal, passive: false });
  }

  private targetAt(at: Point): Target {
    for (const { element, width, height, agent } of this.tags.values()) {
      if (!agent) continue;
      const { m41: left, m42: top } = new DOMMatrix(element.style.transform);
      if (at.x >= left && at.x <= left + width && at.y >= top && at.y <= top + height) return { agent };
    }
    const css = this.scale / devicePixelRatio;
    const near = this.shown.findLast(
      ({ x, y, height }) => Math.abs(at.x - x) < 11 * css && at.y < y + 4 * css && at.y > y - height * css,
    );
    if (near) return { agent: near.id };

    const { width, height } = this.size;
    const point = { x: (at.x - width / 2) / css + this.center.x, y: (at.y - height / 2) / css + this.center.y };
    // The seat, the desktop and the screen all belong to the desk.
    for (const tall of [0, 1, 1.8]) {
      const { x, z } = floorAt(point, tall);
      const index = Math.floor(x / theme.pitch);
      if (z < -10.2 || z > -7.4 || index < 0 || index >= this.office.studios.length) continue;
      const desk = theme.studio.desks.findIndex((middle) => Math.abs(x - index * theme.pitch - middle) < 1.5);
      if (desk < 0) continue;
      const owner = this.office.owner(index, desk);
      return owner ? { agent: owner.agent.id } : { desk: { project: this.office.studios[index]?.project ?? null } };
    }
    const { x, z } = floorAt(point);
    const isIn = (room: { x: number[] }) => z > 2 && z < 11.5 && x > room.x[0]! && x < room.x[1]!;
    if (isIn(theme.rooms.entrance)) return { desk: { project: null } };
    if (isIn(theme.rooms.library)) return { library: true };
    return null;
  }
}

const isBusy = (person: Person) =>
  person.agent.state === "working" || person.agent.state === "needs-you" || person.agent.helpers.length > 0;
