// Who sits where, and how they walk there. Knows nothing about drawing.
import type { RoomName, Spot, theme } from "./theme";

type Layout = Pick<typeof theme, "pitch" | "studio" | "rooms" | "outside">;

export type AgentState = "starting" | "idle" | "working" | "finished" | "failed" | "needs-you";

/** What the office has to know about a session. */
export interface Agent {
  id: string;
  /** Agents with the same project share a studio. */
  project: string;
  color: number;
  name: string;
  state: AgentState;
  /** What each helper was asked to do. */
  helpers: string[];
  /** It runs in Terminal and can only be watched. */
  outside?: boolean;
}

interface Point {
  x: number;
  z: number;
}

export interface Person extends Point {
  agent: Agent;
  /** Picks hair and skin. Always the same for one session. */
  look: number;
  studio: number;
  desk: number;
  /** Where they stand or are going. */
  place: "seat" | "front" | "kitchen" | "review" | "outside";
  spot: Spot;
  path: Point[];
  direction: "n" | "e" | "s" | "w";
  leaving: boolean;
}

/** One studio, or nothing while it is free. */
export type Studio = { project: string; color: number } | null;

const MIN_STUDIOS = 3;
const SPEED = 6.5;

const waitingRooms: Partial<Record<AgentState, "kitchen" | "review">> = { idle: "kitchen", finished: "review" };

export class Office {
  readonly people = new Map<string, Person>();
  studios: Studio[] = Array.from({ length: MIN_STUDIOS }, () => null);
  private opened = false;
  private readonly layout: Layout;

  constructor(layout: Layout) {
    this.layout = layout;
  }

  /** Takes in the current sessions. Those there from the start are simply in place, and later ones walk in. */
  update(agents: Agent[], walk: boolean) {
    const known = new Set(agents.map((agent) => agent.id));
    for (const person of this.people.values()) {
      if (known.has(person.agent.id) || person.leaving) continue;
      person.leaving = true;
      this.send(person, "outside", this.layout.outside);
    }
    for (const agent of agents) {
      let person = this.people.get(agent.id);
      const isNew = !person;
      person ??= this.welcome(agent);
      person.agent = agent;
      this.direct(person);
      if (isNew && !this.opened) this.arrive(person);
    }
    if (!walk) for (const person of this.people.values()) this.arrive(person);
    this.opened = true;
    this.tidy();
  }

  /** Moves everyone on. Returns whether anyone is still walking. */
  step(seconds: number) {
    let walking = false;
    for (const person of this.people.values()) {
      let left = seconds * SPEED;
      while (left > 0 && person.path[0]) {
        const next = person.path[0];
        const [dx, dz] = [next.x - person.x, next.z - person.z];
        const distance = Math.hypot(dx, dz);
        if (distance > 0.01) {
          person.direction = Math.abs(dx) > Math.abs(dz) ? (dx > 0 ? "e" : "w") : dz > 0 ? "s" : "n";
        }
        if (distance <= left) {
          Object.assign(person, next);
          person.path.shift();
          left -= distance;
        } else {
          person.x += (dx / distance) * left;
          person.z += (dz / distance) * left;
          left = 0;
        }
      }
      walking ||= person.path.length > 0;
    }
    this.tidy();
    return walking;
  }

  /** The person at a desk, also while they are elsewhere. */
  owner(studio: number, desk: number) {
    return [...this.people.values()].find((person) => person.studio === studio && person.desk === desk);
  }

  private welcome(agent: Agent) {
    const { studio, desk } = this.findDesk(agent);
    const { outside } = this.layout;
    const person: Person = {
      ...outside,
      agent,
      look: hash(agent.id),
      studio,
      desk,
      place: "outside",
      spot: outside,
      path: [],
      direction: "n",
      leaving: false,
    };
    this.people.set(agent.id, person);
    return person;
  }

  private findDesk({ project, color }: Agent) {
    const freeDesk = (studio: number) => this.layout.studio.desks.findIndex((_, desk) => !this.owner(studio, desk));
    for (const [studio, owner] of this.studios.entries()) {
      if (owner?.project === project && freeDesk(studio) >= 0) return { studio, desk: freeDesk(studio) };
    }
    let studio = this.studios.indexOf(null);
    if (studio < 0) studio = this.studios.length;
    this.studios[studio] = { project, color };
    return { studio, desk: 0 };
  }

  /** Sends someone where their state belongs. */
  private direct(person: Person) {
    const x = person.studio * this.layout.pitch + this.layout.studio.desks[person.desk]!;
    const seat = { x, z: this.layout.studio.seat };
    if (person.agent.state === "needs-you") return this.send(person, "front", { x, z: this.layout.studio.front });
    const room = waitingRooms[person.agent.state];
    if (!room) return this.send(person, "seat", seat);
    if (person.place === room) return;
    const taken = [...this.people.values()].filter((other) => other.place === room).map((other) => other.spot);
    const spot = this.layout.rooms[room].spots.find((candidate) => !taken.includes(candidate));
    // A full room is no reason to queue. They wait at their desk.
    if (spot) this.send(person, room, spot);
    else this.send(person, "seat", seat);
  }

  private send(person: Person, place: Person["place"], spot: Spot) {
    if (person.place === place && person.spot.x === spot.x && person.spot.z === spot.z) return;
    person.path = this.route(person, spot);
    person.place = place;
    person.spot = spot;
  }

  private arrive(person: Person) {
    const { x, z } = person.spot;
    Object.assign(person, { x, z, path: [] });
  }

  /** Along the aisles and through the doors. */
  private route(person: Person, to: Spot): Point[] {
    const [here, there] = [this.area(person), this.area(to)];
    const end = { x: to.x, z: to.z };
    if (here === there && Math.abs(person.x - to.x) < 0.01) return [end];

    const path: Point[] = [];
    const go = (x: number, z: number) => path.push({ x, z });
    let { x } = person;
    if (here) {
      // Aisles lie between the door and everything else.
      const isPastAisle = Math.abs(person.z) > Math.abs(here.aisle);
      if (isPastAisle) {
        // Leave a spot behind the furniture the way it was reached.
        if (person.spot.via !== undefined && person.z === person.spot.z) go((x = person.spot.via), person.z);
        go(x, here.aisle);
      }
      if (here !== there) {
        go(here.door, isPastAisle ? here.aisle : person.z);
        go(here.door, 0);
      }
    } else {
      go(x, 0);
    }
    if (there) {
      if (here !== there) {
        go(there.door, 0);
        go(there.door, there.aisle);
      }
      const column = to.via ?? to.x;
      go(column, there.aisle);
      go(column, to.z);
    }
    path.push(end);
    return path;
  }

  private areas = new Map<number | RoomName, { door: number; aisle: number }>();

  /** The room at a point, or nothing in the corridor. */
  private area({ x, z }: Point) {
    const wall = 2;
    if (Math.abs(z) <= wall) return undefined;
    const studio = Math.floor(x / this.layout.pitch);
    const rooms = Object.entries(this.layout.rooms) as [RoomName, (typeof this.layout.rooms)[RoomName]][];
    const [key, room] =
      z < 0
        ? [studio, { door: studio * this.layout.pitch + this.layout.studio.door, aisle: this.layout.studio.aisle }]
        : rooms.find(([, room]) => x >= room.x[0]! && x < room.x[1]!) ?? [];
    if (key === undefined || !room) return undefined;
    // The same object each time, so that areas can be compared.
    if (!this.areas.has(key)) this.areas.set(key, { door: room.door, aisle: room.aisle });
    return this.areas.get(key);
  }

  /** Removes those who have left, and frees their studios. */
  private tidy() {
    for (const [id, person] of this.people) if (person.leaving && !person.path.length) this.people.delete(id);
    const used = new Set([...this.people.values()].map((person) => person.studio));
    this.studios = this.studios.map((studio, index) => (used.has(index) ? studio : null));
    while (this.studios.length > MIN_STUDIOS && !this.studios.at(-1)) this.studios.pop();
  }
}

/** Keeps every project's colour while it is open, and gives new ones the first that is free. */
export function assignColors(before: ReadonlyMap<string, number>, projects: string[], colors: number) {
  const open = new Set(projects);
  const after = new Map([...before].filter(([project]) => open.has(project)));
  for (const project of open) {
    if (after.has(project)) continue;
    const used = new Set(after.values());
    const free = Array.from({ length: colors }, (_, color) => color).find((color) => !used.has(color));
    after.set(project, free ?? after.size % colors);
  }
  return after;
}

function hash(text: string) {
  let value = 7;
  for (const letter of text) value = (value * 31 + letter.charCodeAt(0)) >>> 0;
  return value;
}
