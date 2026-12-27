import { open } from "@tauri-apps/plugin-dialog";
import { type FormEvent, useState } from "react";

import type { Agent, Session } from "./engine";
import { agentNames, overlaps, sessionName } from "./status";

interface Props {
  sessions: Session[];
  /** The studio's folder, when one of its desks was clicked. */
  startIn: string | null;
  onStart: (agent: Agent, cwd: string, task: string) => Promise<void>;
  onLibrary: () => void;
  onClose: () => void;
}

const LAST_FOLDER = "last-folder";
const LAST_AGENT = "last-agent";
const agents = Object.keys(agentNames) as Agent[];

export function NewSession({ sessions, startIn, onStart, onLibrary, onClose }: Props) {
  const [agent, setAgent] = useState<Agent>(
    () => agents.find((name) => name === localStorage.getItem(LAST_AGENT)) ?? "claude",
  );
  const [folder, setFolder] = useState(() => startIn ?? localStorage.getItem(LAST_FOLDER) ?? "");
  const [task, setTask] = useState("");
  const [starting, setStarting] = useState(false);
  const neighbours = folder ? sessions.filter((session) => overlaps(session.cwd, folder)) : [];

  async function chooseFolder() {
    const chosen = await open({ directory: true, defaultPath: folder || undefined });
    if (chosen) setFolder(chosen);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setStarting(true);
    localStorage.setItem(LAST_FOLDER, folder);
    localStorage.setItem(LAST_AGENT, agent);
    await onStart(agent, folder, task);
    setStarting(false);
  }

  return (
    <form className="form" onSubmit={submit}>
      <div className="title">
        <h1>Start a session</h1>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
      <fieldset className="row">
        <legend>Agent</legend>
        {agents.map((name) => (
          <label key={name} className="choice">
            <input type="radio" name="agent" checked={agent === name} onChange={() => setAgent(name)} />
            {agentNames[name]}
          </label>
        ))}
      </fieldset>
      <label htmlFor="folder">Project folder</label>
      <div className="row">
        <input
          id="folder"
          value={folder}
          onChange={(event) => setFolder(event.target.value)}
          placeholder="/Users/you/project"
          required
        />
        <button type="button" onClick={chooseFolder}>
          Choose
        </button>
      </div>
      {neighbours.length > 0 && (
        <p className="warning" role="status">
          Already working in this folder: {neighbours.map(sessionName).join(", ")}. Agents in the same folder can
          overwrite each other's changes.
        </p>
      )}
      <label htmlFor="task">Task (optional)</label>
      <textarea id="task" value={task} onChange={(event) => setTask(event.target.value)} rows={4} />
      <button className="primary" disabled={!folder || starting}>
        {starting ? "Starting" : "Start session"}
      </button>
      <button type="button" onClick={onLibrary}>
        Continue an older chat
      </button>
    </form>
  );
}
