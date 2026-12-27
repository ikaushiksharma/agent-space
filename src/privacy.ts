// Hides everything that tells what you work on, for when others can see your screen.
import { invoke } from "@tauri-apps/api/core";

import type { Session } from "./engine";
import { agentNames } from "./status";

const KEY = "hide-text";

export const isTextHidden = () => localStorage.getItem(KEY) === "yes";

/** Notifications follow it too. */
export function hideText(isHidden: boolean) {
  localStorage.setItem(KEY, isHidden ? "yes" : "no");
  return invoke<void>("hide_text", { hidden: isHidden });
}

/** The same sessions, with numbers for names. The folder stays, because it decides who sits together. */
export const withoutText = (sessions: Session[]) =>
  sessions.map(
    (session, index): Session => ({
      ...session,
      status: {
        ...session.status,
        name: `${session.agent ? agentNames[session.agent] : "Session"} ${index + 1}`,
        prompt: null,
        detail: null,
        helpers: session.status.helpers.map((_, number) => ({ name: `Helper ${number + 1}`, step: null })),
        requests: session.status.requests.map((request) => ({ ...request, summary: "", detail: "", helper: null })),
      },
    }),
  );
