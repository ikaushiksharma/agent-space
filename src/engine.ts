// The window's typed access to the Rust side.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface Session {
  session: string;
  cwd: string;
  argv: string[];
  pid: number | null;
}

export interface TerminalOutput {
  /** True for everything remembered so far, false for live output. */
  replay: boolean;
  data: Uint8Array;
}

export const listSessions = () => invoke<Session[]>("list_sessions");

export const startSession = (cwd: string, task: string, cols: number, rows: number) =>
  invoke<string>("start_session", { cwd, task, cols, rows });

export const stopSession = (session: string) => invoke<void>("stop_session", { session });

export const sendInput = (session: string, data: string) => invoke<void>("send_input", { session, data });

export const resizeSession = (session: string, cols: number, rows: number) =>
  invoke<void>("resize_session", { session, cols, rows });

export const detachSession = (session: string) => invoke<void>("detach_session", { session });

export function attachSession(session: string, onOutput: (output: TerminalOutput) => void) {
  const output = new Channel<ArrayBuffer>((message) => {
    const bytes = new Uint8Array(message);
    onOutput({ replay: bytes[0] === 1, data: bytes.subarray(1) });
  });
  return invoke<void>("attach_session", { session, output });
}

export const onSessionExited = (handler: (session: string, code: number) => void) =>
  listen<{ session: string; code: number }>("session-exited", ({ payload }) => handler(payload.session, payload.code));

export const onEngineLost = (handler: () => void) => listen("engine-lost", handler);
