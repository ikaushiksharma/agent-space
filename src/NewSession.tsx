import { open } from "@tauri-apps/plugin-dialog";
import { type FormEvent, useState } from "react";

interface Props {
  onStart: (cwd: string, task: string) => Promise<void>;
}

const LAST_FOLDER = "last-folder";

export function NewSession({ onStart }: Props) {
  const [folder, setFolder] = useState(() => localStorage.getItem(LAST_FOLDER) ?? "");
  const [task, setTask] = useState("");
  const [starting, setStarting] = useState(false);

  async function chooseFolder() {
    const chosen = await open({ directory: true, defaultPath: folder || undefined });
    if (chosen) setFolder(chosen);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setStarting(true);
    localStorage.setItem(LAST_FOLDER, folder);
    await onStart(folder, task);
    setStarting(false);
  }

  return (
    <form className="new-session" onSubmit={submit}>
      <h1>Start a Claude session</h1>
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
      <label htmlFor="task">Task (optional)</label>
      <textarea id="task" value={task} onChange={(event) => setTask(event.target.value)} rows={4} />
      <button className="primary" disabled={!folder || starting}>
        {starting ? "Starting" : "Start session"}
      </button>
    </form>
  );
}
