// Says what an agent is doing in a few words.
import type { Session, Status } from "./engine";

export const folderName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path;

export const sessionName = ({ cwd, status }: Session) => status.name ?? folderName(cwd);

export const needsYou = (status: Status) => status.requests.length > 0;

const labels: Record<Status["activity"], string> = {
  starting: "Starting",
  idle: "Ready for a task",
  working: "Working",
  finished: "Ready to review",
  failed: "Stopped by an error",
};

export const stateLabel = (status: Status) => (needsYou(status) ? "Needs you" : labels[status.activity]);

export function duration(since: number, now: number) {
  const minutes = Math.floor(Math.max(0, now - since) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}
