import { useState } from "react";

import type { Session } from "./engine";
import { SessionHeader } from "./SessionPanel";
import { needsYou } from "./status";

interface Props {
  session: Session;
  now: number;
  onMove: () => Promise<void>;
  onClose: () => void;
}

/** A Claude session that runs in Terminal. It can only be watched until it is moved here. */
export function TerminalSession({ session, now, onMove, onClose }: Props) {
  const [moving, setMoving] = useState(false);
  const isBusy = session.status.activity === "working";

  async function move() {
    setMoving(true);
    await onMove();
    setMoving(false);
  }

  return (
    <main className="panel">
      <SessionHeader session={session} now={now}>
        <button onClick={onClose}>Close</button>
      </SessionHeader>
      <section className="form">
        <h2>This session runs in Terminal</h2>
        <p>
          Move it here to see its terminal and answer it from the office. It closes in Terminal, and the same chat goes
          on at a desk. Commands it left running there will stop, and permissions you gave for that session are asked
          again.
        </p>
        <button className="primary" disabled={isBusy || moving} onClick={move}>
          {moving ? "Moving" : "Move here"}
        </button>
        {isBusy && (
          <p role="status">
            {needsYou(session.status) ? "It waits for your answer in Terminal." : "It is still working."} You can move
            it once it has finished.
          </p>
        )}
      </section>
    </main>
  );
}
