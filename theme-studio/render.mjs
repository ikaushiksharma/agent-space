// Draws the theme's images with a hidden Chrome and saves them in themes/pixel.
import { spawn } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createServer } from "vite";

const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const themeFolder = join(import.meta.dirname, "../themes/pixel");
const { promise: finished, resolve, reject } = Promise.withResolvers();

const saver = {
  name: "save-theme",
  configureServer(server) {
    server.middlewares.use("/save", async (request, response) => {
      const chunks = await request.toArray();
      const name = basename(request.url ?? "");
      const body = Buffer.concat(chunks);
      if (name === "done") resolve();
      else if (name === "failed") reject(new Error(body.toString()));
      else await writeFile(join(themeFolder, name), body);
      response.end();
    });
  },
};

const server = await createServer({ plugins: [saver], server: { port: 5198 }, logLevel: "error" });
await server.listen();
const profile = await mkdtemp(join(tmpdir(), "theme-studio-"));
const url = "http://localhost:5198/theme-studio/index.html";
const browser = spawn(chrome, ["--headless=new", `--user-data-dir=${profile}`, "--no-first-run", url], { stdio: "ignore" });
browser.on("error", reject);
const timer = setTimeout(() => reject(new Error("Chrome took longer than a minute")), 60_000);
try {
  await finished;
  console.log("Saved the theme in themes/pixel");
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  clearTimeout(timer);
  const closed = new Promise((resolve) => browser.once("exit", resolve));
  if (browser.kill()) await closed;
  await server.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 5 });
}
