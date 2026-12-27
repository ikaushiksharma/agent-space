import { useState } from "react";

interface Props {
  onContinue: () => Promise<void>;
}

/** Shown after an update, while agents from the earlier version are still running. */
export function OldSessions({ onContinue }: Props) {
  const [busy, setBusy] = useState(false);

  async function restart() {
    setBusy(true);
    await onContinue();
    setBusy(false);
  }

  return (
    <section className="new-session">
      <h1>Agents are still running from the earlier version</h1>
      <p>
        Restart them here to go on with the same chats. Anything an agent is doing right now will be interrupted, and
        chats without any messages will close.
      </p>
      <button className="primary" disabled={busy} onClick={restart}>
        {busy ? "Restarting" : "Restart them here"}
      </button>
    </section>
  );
}
