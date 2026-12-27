import type { ReactNode } from "react";

import { type Answer, answerRequest, type Session, stopSession } from "./engine";
import { Helpers } from "./Helpers";
import { RequestCard } from "./RequestCard";
import { agentNames, duration, folderName, sessionName, stateLabel } from "./status";
import { TerminalView } from "./TerminalView";

interface Props {
  session: Session;
  now: number;
  /** What can be done with the panel itself. */
  buttons: ReactNode;
  onError: (message: string) => void;
}

/** One session at a desk: what it does, what it needs, and its terminal. */
export function SessionPanel({ session, now, buttons, onError }: Props) {
  const request = session.status.requests[0];
  const report = (error: unknown) => onError(String(error));
  const answer = (id: number, choice: Answer) => answerRequest(session.session, id, choice).catch(report);

  return (
    <main className="panel">
      <SessionHeader session={session} now={now}>
        <button onClick={() => stopSession(session.session).catch(report)}>Stop session</button>
        {buttons}
      </SessionHeader>
      {request && (
        <RequestCard
          key={`${session.session}/${request.id}`}
          request={request}
          waiting={session.status.requests.length - 1}
          onAnswer={(choice) => answer(request.id, choice)}
        />
      )}
      <TerminalView key={session.session} session={session.session} onError={onError} />
    </main>
  );
}

export function SessionHeader({ session, now, children }: { session: Session; now: number; children: ReactNode }) {
  const { status, agent, cwd } = session;
  return (
    <header>
      <h1>{sessionName(session)}</h1>
      <div className="buttons">{children}</div>
      <p>
        {agent && `${agentNames[agent]} in `}
        {folderName(cwd)}. {stateLabel(status)}
        {status.since > 0 && `, ${duration(status.since, now)}`}
      </p>
      {status.prompt && <p title={status.prompt}>You asked: {status.prompt}</p>}
      {status.detail && (
        <p title={status.detail}>
          {status.activity === "working" && "Now: "}
          {status.detail}
        </p>
      )}
      <Helpers helpers={status.helpers} />
    </header>
  );
}
