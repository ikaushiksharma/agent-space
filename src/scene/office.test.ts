import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { type Agent, type AgentState, assignColors, Office } from "./office.ts";

const layout = JSON.parse(readFileSync("themes/pixel/theme.json", "utf8"));
const agent = (id: string, project: string, state: AgentState = "working"): Agent => ({
  id,
  project,
  color: 0,
  name: id,
  state,
  helpers: [],
});
const settle = (office: Office) => {
  for (let i = 0; i < 400 && office.step(0.1); i++);
};

test("a project shares a studio, and overflows into the next one", () => {
  const office = new Office(layout);
  office.update(["a", "b", "c", "d"].map((id) => agent(id, "/web")).concat(agent("e", "/api")), true);
  const seats = [...office.people.values()].map(({ studio, desk }) => [studio, desk]);
  assert.deepEqual(seats, [[0, 0], [0, 1], [0, 2], [1, 0], [2, 0]]);
});

test("sessions from before are in place, and later ones walk in", () => {
  const office = new Office(layout);
  office.update([agent("a", "/web")], true);
  assert.equal(office.people.get("a")!.path.length, 0);
  office.update([agent("a", "/web"), agent("b", "/web")], true);
  const late = office.people.get("b")!;
  assert.deepEqual([late.x, late.z], [layout.outside.x, layout.outside.z]);
  settle(office);
  assert.deepEqual([late.x, late.z], [layout.studio.desks[1], layout.studio.seat]);
});

test("each state has its place", () => {
  const office = new Office(layout);
  const at = (state: AgentState) => {
    office.update([agent("a", "/web", state)], true);
    settle(office);
    return office.people.get("a")!.place;
  };
  assert.deepEqual(
    (["working", "needs-you", "finished", "idle", "failed", "starting"] as const).map(at),
    ["seat", "front", "review", "kitchen", "seat", "seat"],
  );
});

test("a full room leaves the rest at their desks", () => {
  const office = new Office(layout);
  const spots = layout.rooms.review.spots.length;
  office.update(Array.from({ length: spots + 2 }, (_, index) => agent(`${index}`, "/web", "finished")), true);
  const places = [...office.people.values()].map((person) => person.place);
  assert.deepEqual([places.filter((place) => place === "review").length, places.at(-1)], [spots, "seat"]);
});

test("leaving frees the desk and the extra studios", () => {
  const office = new Office(layout);
  office.update(["1", "2", "3", "4"].map((id) => agent(id, `/${id}`)), true);
  assert.equal(office.studios.length, 4);
  office.update([agent("1", "/1")], true);
  assert.equal(office.people.size, 4);
  settle(office);
  assert.equal(office.people.size, 1);
  assert.deepEqual(office.studios, [{ project: "/1", color: 0 }, null, null]);
});

test("a project keeps its colour while others come and go", () => {
  const first = assignColors(new Map(), ["/a", "/b", "/a"], 3);
  assert.deepEqual([...first], [["/a", 0], ["/b", 1]]);
  assert.deepEqual([...assignColors(first, ["/b", "/c"], 3)], [["/b", 1], ["/c", 0]]);
});

test("nobody walks through a wall, also when plans change halfway", () => {
  const states: AgentState[] = ["working", "finished", "idle", "needs-you", "failed"];
  const doors = (z: number, x: number) =>
    z < 0
      ? (Math.floor(x / layout.pitch) * layout.pitch) + layout.studio.door
      : Object.values<{ x: number[]; door: number }>(layout.rooms).find((room) => x >= room.x[0]! && x < room.x[1]!)!.door;
  for (let seed = 0; seed < 60; seed++) {
    const office = new Office(layout);
    const agents = (state: AgentState) => ["a", "b", "c", "d"].map((id, index) => agent(id, `/${index}`, state));
    office.update(agents("working"), true);
    for (let turn = 0; turn < 12; turn++) {
      office.update(agents(states[(seed + turn * (1 + (seed % 4))) % states.length]!), true);
      for (let i = 0; i < 5 + ((seed * 7 + turn * 13) % 60); i++) {
        const before = [...office.people.values()].map(({ x, z }) => ({ x, z }));
        office.step(0.04);
        [...office.people.values()].forEach((person, index) => {
          const from = before[index]!;
          for (const wall of [-2, 2]) {
            if (from.z < wall === person.z < wall) continue;
            assert.ok(Math.abs(person.x - doors(wall, person.x)) < 0.3, `seed ${seed}: crossed at ${person.x}, ${wall}`);
          }
          const room = (x: number) => Math.floor(x / layout.pitch);
          if (from.z < -2 && person.z < -2) assert.equal(room(from.x), room(person.x), `seed ${seed}: through a side wall`);
        });
      }
    }
  }
});
