// Draws the themes' images with a hidden Chrome and saves them in themes/.
// `npm run theme` draws all of them, `npm run theme christmas` only one.
import { spawn } from "node:child_process";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createServer } from "vite";

const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const folder = join(import.meta.dirname, "../themes");
/** More at once would not be faster. */
const AT_ONCE = 3;
const waiting = new Map();

const saver = {
  name: "save-theme",
  configureServer(server) {
    server.middlewares.use("/save", async (request, response) => {
      const chunks = await request.toArray();
      const [id, name] = (request.url ?? "").split("/").slice(1).map((part) => basename(part));
      const body = Buffer.concat(chunks);
      if (name === "done") waiting.get(id)?.resolve();
      else if (name === "failed") waiting.get(id)?.reject(new Error(`${id}: ${body}`));
      else if (waiting.has(id)) await writeFile(join(folder, name === "layout.json" ? "" : id, name), body);
      response.end();
    });
  },
};

async function draw(id) {
  await mkdir(join(folder, id), { recursive: true });
  const finished = Promise.withResolvers();
  waiting.set(id, finished);
  const profile = await mkdtemp(join(tmpdir(), "theme-studio-"));
  const url = `http://localhost:5198/theme-studio/index.html#${id}`;
  const browser = spawn(chrome, ["--headless=new", `--user-data-dir=${profile}`, "--no-first-run", url], { stdio: "ignore" });
  browser.on("error", finished.reject);
  const timer = setTimeout(() => finished.reject(new Error(`${id} took longer than a minute`)), 60_000);
  try {
    await finished.promise;
    console.log(`Saved themes/${id}`);
  } catch (error) {
    console.error(error);
    process.exitCode = 1;
  } finally {
    clearTimeout(timer);
    const closed = new Promise((resolve) => browser.once("exit", resolve));
    if (browser.kill()) await closed;
    await rm(profile, { recursive: true, force: true, maxRetries: 5 });
  }
}

const server = await createServer({ plugins: [saver], server: { port: 5198 }, logLevel: "error" });
await server.listen();
const all = Object.keys((await server.ssrLoadModule("/theme-studio/skins.ts")).skins);
const chosen = process.argv.slice(2);
const unknown = chosen.filter((id) => !all.includes(id));
if (unknown.length) {
  console.error(`There is no theme called ${unknown.join(" or ")}. There are: ${all.join(", ")}`);
  process.exitCode = 1;
} else {
  const left = chosen.length ? chosen : all;
  const next = async () => {
    for (let id = left.shift(); id; id = left.shift()) await draw(id);
  };
  await Promise.all(Array.from({ length: AT_ONCE }, next));
}
await server.close();
