import { useEffect, useState } from "react";

import type { Answer, Request } from "./engine";

interface Props {
  request: Request;
  waiting: number;
  onAnswer: (answer: Answer) => Promise<void>;
}

/** Long enough that a click meant for the previous request can't land on this one. */
const SETTLE_MS = 700;

/** What the agent needs, exactly. Give it the request's id as `key`, so each one settles by itself. */
export function RequestCard({ request, waiting, onAnswer }: Props) {
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const timer = setTimeout(() => setReady(true), SETTLE_MS);
    return () => clearTimeout(timer);
  }, []);

  async function answer(choice: Answer) {
    setReady(false);
    await onAnswer(choice);
    setReady(true);
  }

  return (
    <section className="request" aria-label="Needs you">
      <h2>
        {request.summary}
        {request.helper && <small>asked by the helper {request.helper}</small>}
        {waiting > 0 && <small>{waiting} more waiting</small>}
      </h2>
      {request.detail && <pre>{request.detail}</pre>}
      {request.answerable ? (
        <div className="row">
          <button className="primary" disabled={!ready} onClick={() => answer("allow")}>
            Allow
          </button>
          <button disabled={!ready} onClick={() => answer("deny")}>
            Deny
          </button>
          {request.only_here && (
            <button disabled={!ready} onClick={() => answer("terminal")}>
              Answer in terminal
            </button>
          )}
        </div>
      ) : (
        <p>Answer this in the terminal below.</p>
      )}
    </section>
  );
}
