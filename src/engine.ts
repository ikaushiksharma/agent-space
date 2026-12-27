// The window's typed access to the Rust side.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Agent = "claude" | "codex";

export interface Session {
  session: string;
  cwd: string;
  agent: Agent | null;
  pid: number | null;
  /** The terminal's size. Zero if it is not known. */
  cols: number;
  rows: number;
  status: Status;
}

export interface Status {
  activity: "starting" | "idle" | "working" | "finished" | "failed";
  /** When the activity last changed, or a hand went up or down. */
  since: number;
  name: string | null;
  /** Your latest request. */
  prompt: string | null;
  detail: string | null;
  helpers: Helper[];
  /** The hand is up while this is not empty. */
  requests: Request[];
}

/** Another agent that this session's agent started for a part of the work. */
export interface Helper {
  /** Its task, or what kind of helper it is. */
  name: string;
  /** What it is doing right now. */
  step: string | null;
}

export interface Request {
  id: number;
  kind: "permission" | "question";
  summary: string;
  detail: string;
  helper: string | null;
  /** Whether Allow and Deny work. Otherwise it is answered in the terminal. */
  answerable: boolean;
  /** The terminal shows nothing about this until it is handed over. */
  only_here: boolean;
}

export type Answer = "allow" | "deny" | "terminal";

export interface TerminalOutput {
  /** True for everything remembered so far, false for live output. */
  replay: boolean;
  data: Uint8Array;
}

export const listSessions = () => invoke<Session[]>("list_sessions");

export const startSession = (agent: Agent, cwd: string, task: string, cols: number, rows: number) =>
  invoke<string>("start_session", { agent, cwd, task, cols, rows });

/** The error when agents still run in the engine of an earlier version of the app. */
export const OUTDATED_ENGINE = "outdated-engine";

/** Restarts those agents in this version, with the same chats. */
export const continueSessions = (cols: number, rows: number) => invoke<void>("continue_sessions", { cols, rows });

export const stopSession = (session: string) => invoke<void>("stop_session", { session });

export const answerRequest = (session: string, request: number, answer: Answer) =>
  invoke<void>("answer_request", { session, request, answer });

export const sendInput = (session: string, data: string) => invoke<void>("send_input", { session, data });

export const resizeSession = (session: string, cols: number, rows: number) =>
  invoke<void>("resize_session", { session, cols, rows });

// One after the other. Otherwise closing a peek could cut off the terminal that opens right after it.
let turn: Promise<unknown> = Promise.resolve();
function inTurn<T>(job: () => Promise<T>) {
  const result = turn.then(job);
  turn = result.catch(() => {});
  return result;
}

export const detachSession = (session: string) => inTurn(() => invoke<void>("detach_session", { session }));

export function attachSession(session: string, onOutput: (output: TerminalOutput) => void) {
  const output = new Channel<ArrayBuffer>((message) => {
    const bytes = new Uint8Array(message);
    onOutput({ replay: bytes[0] === 1, data: bytes.subarray(1) });
  });
  return inTurn(() => invoke<void>("attach_session", { session, output }));
}

export const onSessionExited = (handler: (session: string, code: number) => void) =>
  listen<{ session: string; code: number }>("session-exited", ({ payload }) => handler(payload.session, payload.code));

export const onSessionStatus = (handler: (session: string, status: Status) => void) =>
  listen<{ session: string; status: Status }>("session-status", ({ payload }) =>
    handler(payload.session, payload.status),
  );

/** A notification was clicked. */
export const onOpenSession = (handler: (session: string) => void) =>
  listen<string>("open-session", ({ payload }) => handler(payload));

/** The window fell behind and may have missed changes. */
export const onEngineLagged = (handler: () => void) => listen("engine-lagged", handler);

export const onEngineLost = (handler: () => void) => listen("engine-lost", handler);
