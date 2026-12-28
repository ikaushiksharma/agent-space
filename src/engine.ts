// The window's typed access to the Rust side.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Agent = "claude" | "codex";

export interface Session {
  session: string;
  cwd: string;
  agent: Agent | null;
  pid: number | null;
  /** The agent's own ID for its chat, once it is known. */
  chat: string | null;
  /** It runs in Terminal, not here. */
  outside?: boolean;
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

/** A past chat of an agent. */
export interface Chat {
  agent: Agent;
  id: string;
  cwd: string;
  name: string;
  prompt: string | null;
  updated: number;
}

/** A session that was cut off, such as by a restart of the Mac. */
export interface Desk {
  session: string;
  cwd: string;
  name: string | null;
}

/** A Claude session that runs outside the office. */
interface Terminal {
  pid: number;
  chat: string;
  cwd: string;
  status: Status;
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

export const listChats = (agent: Agent) => invoke<Chat[]>("list_chats", { agent });

/** Continues a past chat, and returns its session. */
export const openChat = ({ agent, id, cwd }: Chat, cols: number, rows: number) =>
  invoke<string>("open_chat", { agent, chat: id, cwd, cols, rows });

const fromTerminal = ({ pid, chat, cwd, status }: Terminal): Session => ({
  session: `terminal-${pid}`,
  agent: "claude",
  outside: true,
  cols: 0,
  rows: 0,
  pid,
  chat,
  cwd,
  status,
});

export const listTerminals = () => invoke<Terminal[]>("list_terminals").then((found) => found.map(fromTerminal));

export const onTerminals = (use: (sessions: Session[]) => void) =>
  listen<Terminal[]>("terminals", ({ payload }) => use(payload.map(fromTerminal)));

/** Closes the session in Terminal and continues its chat here. Returns the new session. */
export const moveTerminal = ({ pid, chat, cwd }: Session, cols: number, rows: number) =>
  invoke<string>("move_terminal", { pid, chat, cwd, cols, rows });

export const lostSessions = () => invoke<Desk[]>("lost_sessions");
export const restoreSessions = (cols: number, rows: number) => invoke<void>("restore_sessions", { cols, rows });
export const forgetLostSessions = () => invoke<void>("forget_lost_sessions");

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

/** Call `done` once the output is drawn. More only comes after that, so a busy agent can't flood the window. */
export function attachSession(session: string, onOutput: (output: TerminalOutput, done: () => void) => void) {
  const done = () => void invoke<void>("output_drawn", { session, output: output.id }).catch(() => {});
  const output = new Channel<ArrayBuffer>((message) => {
    const bytes = new Uint8Array(message);
    onOutput({ replay: bytes[0] === 1, data: bytes.subarray(1) }, done);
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
