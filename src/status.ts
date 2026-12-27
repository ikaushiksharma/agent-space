// Says what an agent is doing in a few words.
import type { Agent, Session, Status } from "./engine";

export const folderName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path;

export const agentNames: Record<Agent, string> = { claude: "Claude", codex: "Codex" };

/** Whether one of the folders is the other, or lies inside it. */
export function overlaps(a: string, b: string) {
  const [one, two] = [a, b].map((path) => `${path.replace(/\/+$/, "")}/`) as [string, string];
  return one.startsWith(two) || two.startsWith(one);
}

export const sessionName = ({ cwd, status }: Session) => status.name ?? folderName(cwd);

export const needsYou = (status: Status) => status.requests.length > 0;

const labels: Record<Status["activity"], string> = {
  starting: "Starting",
  idle: "Free",
  working: "Working",
  finished: "Ready to review",
  failed: "Failed",
};

export const stateLabel = (status: Status) => (needsYou(status) ? "Needs you" : labels[status.activity]);

/** "1 helper", or nothing without any. */
export const helperCount = (count: number) => (count ? `${count} helper${count === 1 ? "" : "s"}` : "");

export function duration(since: number, now: number) {
  const minutes = Math.floor(Math.max(0, now - since) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  return hours < 48 ? `${hours} h` : `${Math.floor(hours / 24)} days`;
}
