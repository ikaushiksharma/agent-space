import { useCallback, useEffect, useState } from "react";

import {
  type Agent,
  type Answer,
  answerRequest,
  continueSessions,
  listSessions,
  onEngineLagged,
  onEngineLost,
  onOpenSession,
  onSessionExited,
  onSessionStatus,
  OUTDATED_ENGINE,
  type Session,
  startSession,
  stopSession,
} from "./engine";
import { NewSession } from "./NewSession";
import { OldSessions } from "./OldSessions";
import { RequestCard } from "./RequestCard";
import { agentNames, duration, folderName, needsYou, sessionName, stateLabel } from "./status";
import { TerminalView } from "./TerminalView";

const LAST_SESSION = "last-session";

export function App() {
  const [sessions, setSessions] = useState<Session[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [outdated, setOutdated] = useState(false);
  const now = useNow(30_000);

  const refresh = useCallback(
    () =>
      listSessions()
        .then(setSessions)
        .catch((error) => (error === OUTDATED_ENGINE ? setOutdated(true) : setNotice(String(error)))),
    [],
  );

  const select = useCallback((session: string | null) => {
    setSelected(session);
    if (session) localStorage.setItem(LAST_SESSION, session);
    else localStorage.removeItem(LAST_SESSION);
  }, []);

  useEffect(() => {
    const listeners = [
      onSessionStatus((session, status) =>
        setSessions((current) => current.map((item) => (item.session === session ? { ...item, status } : item))),
      ),
      onSessionExited((session, code) => {
        setSessions((current) => current.filter((item) => item.session !== session));
        setSelected((current) => (current === session ? null : current));
        setNotice(code === 0 ? "The session ended." : `The session ended with code ${code}.`);
      }),
      onOpenSession(select),
      onEngineLagged(refresh),
      onEngineLost(() => {
        setSelected(null);
        setNotice("The background engine stopped, so its sessions ended. Your chats are saved.");
        refresh();
      }),
    ];
    // Listed only once the listeners are in place, so no change falls in between.
    Promise.all(listeners)
      .then(refresh)
      .then(() => setSelected((current) => current ?? localStorage.getItem(LAST_SESSION)));
    return () => {
      for (const listener of listeners) listener.then((stop) => stop());
    };
  }, [refresh, select]);

  // Cmd+1 to Cmd+9 open the sessions in their order on the left.
  useEffect(() => {
    const open = (event: KeyboardEvent) => {
      const session = event.metaKey && /^[1-9]$/.test(event.key) ? sessions[Number(event.key) - 1] : undefined;
      if (!session) return;
      event.preventDefault();
      select(session.session);
    };
    window.addEventListener("keydown", open, true);
    return () => window.removeEventListener("keydown", open, true);
  }, [sessions, select]);

  async function start(agent: Agent, cwd: string, task: string) {
    try {
      setNotice(null);
      const session = await startSession(agent, cwd, task, 100, 30);
      await refresh();
      select(session);
    } catch (error) {
      setNotice(String(error));
    }
  }

  async function moveOldSessions() {
    try {
      await continueSessions(100, 30);
      setOutdated(false);
      setNotice(null);
    } catch (error) {
      setNotice(String(error));
    }
    await refresh();
  }

  const answer = (session: string, request: number, choice: Answer) =>
    answerRequest(session, request, choice).catch((error) => setNotice(String(error)));

  const current = sessions.find((item) => item.session === selected);
  const request = current?.status.requests[0];

  return (
    <div className="app">
      <nav aria-label="Sessions">
        <button className={current ? "" : "selected"} onClick={() => select(null)}>
          New session
        </button>
        {sessions.map((item, index) => (
          <button
            key={item.session}
            className={`${item === current ? "selected" : ""} ${needsYou(item.status) ? "needs-you" : ""}`}
            onClick={() => select(item.session)}
            title={item.cwd}
          >
            <span className="name">{sessionName(item)}</span>
            {index < 9 && <kbd>⌘{index + 1}</kbd>}
            <small>
              {item.agent && agentNames[item.agent]}
              {item.status.name && ` in ${folderName(item.cwd)}`}
            </small>
            <small>
              {stateLabel(item.status)}
              {item.status.since > 0 && `, ${duration(item.status.since, now)}`}
            </small>
          </button>
        ))}
      </nav>
      <main>
        {notice && (
          <p className="notice" role="status">
            {notice}
            <button onClick={() => setNotice(null)}>Dismiss</button>
          </p>
        )}
        {outdated ? (
          <OldSessions onContinue={moveOldSessions} />
        ) : current ? (
          <>
            <header>
              <div>
                <h1>{sessionName(current)}</h1>
                {current.status.prompt && <p title={current.status.prompt}>You asked: {current.status.prompt}</p>}
                <p>{[stateLabel(current.status), current.status.detail].filter(Boolean).join(". ")}</p>
              </div>
              <button onClick={() => stopSession(current.session).catch((error) => setNotice(String(error)))}>
                Stop session
              </button>
            </header>
            {request && (
              <RequestCard
                key={`${current.session}/${request.id}`}
                request={request}
                waiting={current.status.requests.length - 1}
                onAnswer={(choice) => answer(current.session, request.id, choice)}
              />
            )}
            <TerminalView key={current.session} session={current.session} onError={setNotice} />
          </>
        ) : (
          <NewSession sessions={sessions} onStart={start} />
        )}
      </main>
    </div>
  );
}

function useNow(every: number) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), every);
    return () => clearInterval(timer);
  }, [every]);
  return now;
}
