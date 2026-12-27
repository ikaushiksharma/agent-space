import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => JSON.parse(readFileSync(path, "utf8"));
const themes = readdirSync("themes", { withFileTypes: true }).filter((entry) => entry.isDirectory()).map(({ name }) => name);
const garden = read("themes/garden/skin.json");

for (const id of themes)
  test(`${id} has everything the office draws`, () => {
    const { name, sprites, extras, glow, shadows } = read(`themes/${id}/skin.json`);
    assert.ok(name);
    const missing = Object.keys(garden.sprites).filter((sprite) => !sprites[sprite]);
    assert.deepEqual(missing, []);
    const used = [...extras.map(({ sprite }: { sprite: string }) => sprite), ...Object.keys(glow), ...Object.keys(shadows)];
    assert.deepEqual(used.filter((sprite) => !sprites[sprite]), []);
    // Rooms meet without a gap, so these have to be the same in every theme.
    for (const part of ["corridor", "corridor-open", "studio-front", "divider"]) assert.deepEqual(sprites[part].slice(2), garden.sprites[part].slice(2), part);
    for (const file of ["office", "lawn"]) for (const time of ["", "night-"]) assert.ok(existsSync(`themes/${id}/${time}${file}.png`));
  });
