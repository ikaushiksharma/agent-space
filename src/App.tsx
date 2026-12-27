import { useCallback, useEffect, useMemo, useRef, useState } from "react";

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
import { Helpers } from "./Helpers";
import { NewSession } from "./NewSession";
import { OfficeView } from "./OfficeView";
import { OldSessions } from "./OldSessions";
import { RequestCard } from "./RequestCard";
import { assignColors } from "./scene/office";
import { theme } from "./scene/theme";
import { SessionBar } from "./SessionBar";
import { agentNames, duration, folderName, sessionName, stateLabel } from "./status";
import { TerminalView } from "./TerminalView";

const LAST_SESSION = "last-session";
const WIDE = "wide";
const NONE: Session[] = [];

export function App() {
  const [listed, setSessions] = useState<Session[] | null>(null);
  const sessions = listed ?? NONE;
  const [selected, setSelected] = useState<string | null>(null);
  /** The form for a new session, and the folder it starts with. */
  const [form, setForm] = useState<{ folder: string | null } | null>(null);
  const [isWide, setIsWide] = useState(() => localStorage.getItem(WIDE) === "yes");
  const [notice, setNotice] = useState<string | null>(null);
  const [outdated, setOutdated] = useState(false);
  const now = useNow(30_000);
  const colors = useProjectColors(sessions);

  const refresh = useCallback(
    () =>
      listSessions()
        .then(setSessions)
        .catch((error) => (error === OUTDATED_ENGINE ? setOutdated(true) : setNotice(String(error)))),
    [],
  );

  const select = useCallback((session: string | null) => {
    setSelected(session);
    setForm(null);
    if (session) localStorage.setItem(LAST_SESSION, session);
    else localStorage.removeItem(LAST_SESSION);
  }, []);

  useEffect(() => {
    const listeners = [
      onSessionStatus((session, status) =>
        setSessions((current) => current?.map((item) => (item.session === session ? { ...item, status } : item)) ?? null),
      ),
      onSessionExited((session, code) => {
        setSessions((current) => current?.filter((item) => item.session !== session) ?? null);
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

  // Cmd+1 to Cmd+9 open the sessions in the order of the bar.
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

  function openForm(folder: string | null) {
    select(null);
    setForm({ folder });
  }

  function toggleWide() {
    localStorage.setItem(WIDE, isWide ? "no" : "yes");
    setIsWide(!isWide);
  }

  const answer = (session: string, request: number, choice: Answer) =>
    answerRequest(session, request, choice).catch((error) => setNotice(String(error)));

  const current = sessions.find((item) => item.session === selected);
  const request = current?.status.requests[0];

  const isOpen = outdated || current || form;

  return (
    <div className={`app ${isOpen ? "open" : ""} ${current && isWide ? "wide" : ""}`}>
      {notice && (
        <div className="notice" role="status">
          {notice}
          <button onClick={() => setNotice(null)}>Dismiss</button>
        </div>
      )}
      <OfficeView
        sessions={listed}
        colors={colors}
        selected={current?.session ?? null}
        isStarting={!current && form !== null}
        onOpen={select}
        onNew={openForm}
        onClose={() => select(null)}
      />
      {isOpen && (
        <main className="panel">
          {outdated ? (
            <OldSessions onContinue={moveOldSessions} />
          ) : current ? (
            <>
              <header>
                <div>
                  <h1>{sessionName(current)}</h1>
                  <p>
                    {current.agent && `${agentNames[current.agent]} in `}
                    {folderName(current.cwd)}. {stateLabel(current.status)}
                    {current.status.since > 0 && `, ${duration(current.status.since, now)}`}
                  </p>
                  {current.status.prompt && <p title={current.status.prompt}>You asked: {current.status.prompt}</p>}
                  {current.status.detail && <p title={current.status.detail}>
                      {current.status.activity === "working" && "Now: "}
                      {current.status.detail}
                    </p>}
                  <Helpers helpers={current.status.helpers} />
                </div>
                <div className="buttons">
                  <button onClick={() => stopSession(current.session).catch((error) => setNotice(String(error)))}>
                    Stop session
                  </button>
                  <button className="size" onClick={toggleWide}>
                    {isWide ? "Show office" : "Hide office"}
                  </button>
                  <button onClick={() => select(null)}>Close</button>
                </div>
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
            form && (
              <NewSession
                key={form.folder}
                sessions={sessions}
                startIn={form.folder}
                onStart={start}
                onClose={() => setForm(null)}
              />
            )
          )}
        </main>
      )}
      <SessionBar
        sessions={sessions}
        colors={colors}
        selected={current?.session ?? null}
        now={now}
        onSelect={select}
        onNew={() => openForm(null)}
      />
    </div>
  );
}

function useProjectColors(sessions: Session[]) {
  const before = useRef<ReadonlyMap<string, number>>(new Map());
  return useMemo(() => {
    before.current = assignColors(before.current, sessions.map((session) => session.cwd), theme.colors.length);
    return before.current;
  }, [sessions]);
}

function useNow(every: number) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), every);
    return () => clearInterval(timer);
  }, [every]);
  return now;
}
