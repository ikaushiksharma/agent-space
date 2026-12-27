import { useCallback, useEffect, useState } from "react";

import { listSessions, onEngineLost, onSessionExited, type Session, startSession, stopSession } from "./engine";
import { NewSession } from "./NewSession";
import { TerminalView } from "./TerminalView";

const LAST_SESSION = "last-session";

const folderName = (path: string) => path.split("/").filter(Boolean).at(-1) ?? path;

export function App() {
  const [sessions, setSessions] = useState<Session[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const refresh = useCallback(
    () =>
      listSessions()
        .then(setSessions)
        .catch((error) => setNotice(String(error))),
    [],
  );

  useEffect(() => {
    refresh().then(() => setSelected(localStorage.getItem(LAST_SESSION)));
    const exited = onSessionExited((session, code) => {
      setSessions((current) => current.filter((item) => item.session !== session));
      setSelected((current) => (current === session ? null : current));
      setNotice(code === 0 ? "The session ended." : `The session ended with code ${code}.`);
    });
    const lost = onEngineLost(() => {
      setSelected(null);
      setNotice("The background engine stopped, so its sessions ended. Your chats are saved.");
      refresh();
    });
    return () => {
      exited.then((stop) => stop());
      lost.then((stop) => stop());
    };
  }, [refresh]);

  async function start(cwd: string, task: string) {
    try {
      setNotice(null);
      const session = await startSession(cwd, task, 100, 30);
      await refresh();
      select(session);
    } catch (error) {
      setNotice(String(error));
    }
  }

  function select(session: string | null) {
    setSelected(session);
    if (session) localStorage.setItem(LAST_SESSION, session);
    else localStorage.removeItem(LAST_SESSION);
  }

  const current = sessions.find((item) => item.session === selected);

  return (
    <div className="app">
      <nav aria-label="Sessions">
        <button className={current ? "" : "selected"} onClick={() => select(null)}>
          New session
        </button>
        {sessions.map((item) => (
          <button
            key={item.session}
            className={item === current ? "selected" : ""}
            onClick={() => select(item.session)}
            title={item.cwd}
          >
            {folderName(item.cwd)}
            <small>Claude, {item.session.slice(0, 4)}</small>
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
        {current ? (
          <>
            <header>
              <h1>{folderName(current.cwd)}</h1>
              <button onClick={() => stopSession(current.session).catch((error) => setNotice(String(error)))}>
                Stop session
              </button>
            </header>
            <TerminalView key={current.session} session={current.session} onError={setNotice} />
          </>
        ) : (
          <NewSession onStart={start} />
        )}
      </main>
    </div>
  );
}
