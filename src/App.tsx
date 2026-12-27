import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  type Chat,
  continueSessions,
  type Desk,
  forgetLostSessions,
  listSessions,
  listTerminals,
  lostSessions,
  moveTerminal,
  onEngineLagged,
  onEngineLost,
  onOpenSession,
  onSessionExited,
  onSessionStatus,
  onTerminals,
  openChat,
  OUTDATED_ENGINE,
  restoreSessions,
  type Session,
  startSession,
} from "./engine";
import { Library } from "./Library";
import { NewSession } from "./NewSession";
import { OfficeView } from "./OfficeView";
import { OldSessions } from "./OldSessions";
import { isOnTopSaved, keepOnTop } from "./onTop";
import { hideText, isTextHidden, withoutText } from "./privacy";
import { assignColors } from "./scene/office";
import { theme } from "./scene/theme";
import { SessionBar } from "./SessionBar";
import { SessionPanel } from "./SessionPanel";
import { folderName, sessionName, stateLabel } from "./status";
import { TerminalSession } from "./TerminalSession";

const LAST_SESSION = "last-session";
const WIDE = "wide";
const NONE: Session[] = [];
/** The size a terminal starts with. Its panel sets the real one right after. */
const SIZE = [100, 30] as const;

type Page = { name: "new"; folder: string | null } | { name: "library" };

export function App() {
  const [listed, setSessions] = useState<Session[] | null>(null);
  const [terminals, setTerminals] = useState<Session[]>(NONE);
  const [selected, setSelected] = useState<string | null>(null);
  /** The second session of two side by side. Null inside means it is still being chosen. */
  const [beside, setBeside] = useState<{ session: string | null } | null>(null);
  const [page, setPage] = useState<Page | null>(null);
  const [isWide, setIsWide] = useState(() => localStorage.getItem(WIDE) === "yes");
  const [notice, setNotice] = useState<string | null>(null);
  const [lost, setLost] = useState<Desk[]>([]);
  const [outdated, setOutdated] = useState(false);
  const [isHidden, setIsHidden] = useState(isTextHidden);
  const [isOnTop, setIsOnTop] = useState(isOnTopSaved);
  const now = useNow(30_000);
  const report = useCallback((error: unknown) => setNotice(String(error)), []);

  const own = listed ?? NONE;
  const sessions = useMemo(() => {
    // A session at a desk also has a file like those in Terminal.
    const isOwn = ({ pid, chat }: Session) => own.some((item) => item.pid === pid || item.chat === chat);
    return [...own, ...terminals.filter((session) => !isOwn(session))];
  }, [own, terminals]);
  const colors = useProjectColors(sessions);
  const shown = useMemo(() => (isHidden ? withoutText(sessions) : sessions), [sessions, isHidden]);

  const refresh = useCallback(async () => {
    try {
      setSessions(await listSessions());
      setLost(await lostSessions());
    } catch (error) {
      if (error === OUTDATED_ENGINE) setOutdated(true);
      else report(error);
    }
  }, [report]);

  const select = useCallback((session: string | null) => {
    setSelected(session);
    setPage(null);
    setBeside((current) => (session && current?.session !== session ? current : null));
    if (session) setNotice(null);
    if (session) localStorage.setItem(LAST_SESSION, session);
    else localStorage.removeItem(LAST_SESSION);
  }, []);

  useEffect(() => {
    const listeners = [
      onSessionStatus((session, status) =>
        setSessions((current) => current?.map((item) => (item.session === session ? { ...item, status } : item)) ?? null),
      ),
      onSessionExited((session, code) => {
        setSelected((current) => (current === session ? null : current));
        setBeside((current) => (current?.session === session ? null : current));
        setNotice(code === 0 ? "The session ended." : `The session ended with code ${code}.`);
        refresh();
      }),
      onTerminals(setTerminals),
      onOpenSession(select),
      onEngineLagged(refresh),
      onEngineLost(() => {
        setSelected(null);
        setBeside(null);
        setNotice("The background engine stopped, so its sessions ended. Your chats are saved.");
        refresh();
      }),
    ];
    // Listed only once the listeners are in place, so no change falls in between.
    Promise.all(listeners)
      .then(() => Promise.all([refresh(), listTerminals().then(setTerminals)]))
      .then(() => setSelected((current) => current ?? localStorage.getItem(LAST_SESSION)))
      .catch(report);
    return () => {
      for (const listener of listeners) listener.then((stop) => stop());
    };
  }, [refresh, select, report]);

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

  /** Shows the session that some work leads to, or what went wrong. */
  async function show(starting: Promise<string>) {
    try {
      setNotice(null);
      const session = await starting;
      await refresh();
      select(session);
    } catch (error) {
      report(error);
    }
  }

  async function moveOldSessions() {
    try {
      await continueSessions(...SIZE);
      setOutdated(false);
      setNotice(null);
    } catch (error) {
      report(error);
    }
    await refresh();
  }

  const settleLost = (work: Promise<void>) => {
    setLost([]);
    return work.catch(report).then(refresh);
  };

  function openPage(next: Page | null) {
    select(null);
    setPage(next);
  }

  function toggleOnTop() {
    setIsOnTop(!isOnTop);
    keepOnTop(!isOnTop).catch(report);
  }

  function toggleHidden() {
    setIsHidden(!isHidden);
    hideText(!isHidden).catch(report);
  }

  function toggleWide() {
    localStorage.setItem(WIDE, isWide ? "no" : "yes");
    setIsWide(!isWide);
  }

  const current = sessions.find((item) => item.session === selected);
  const others = own.filter((item) => item.session !== selected);
  const second = current && !current.outside ? beside : null;
  const secondSession = others.find((item) => item.session === second?.session);
  const isOpen = outdated || current || page;
  const isFull = second || (current && !current.outside && isWide);

  function panels() {
    if (isHidden && !outdated) return <Covered onShow={toggleHidden} onClose={() => openPage(null)} />;
    if (outdated) return <main className="panel"><OldSessions onContinue={moveOldSessions} /></main>;
    if (current?.outside) {
      const move = () => show(moveTerminal(current, ...SIZE));
      return <TerminalSession key={current.session} session={current} now={now} onMove={move} onClose={() => select(null)} />;
    }
    if (current) {
      return (
        <>
          <SessionPanel
            session={current}
            now={now}
            onError={setNotice}
            buttons={
              <>
                {!second && others.length > 0 && (
                  <button className="size" onClick={() => setBeside({ session: null })}>Side by side</button>
                )}
                {!second && <button className="size" onClick={toggleWide}>{isWide ? "Show office" : "Hide office"}</button>}
                <button onClick={() => select(second?.session ?? null)}>Close</button>
              </>
            }
          />
          {second && !secondSession && (
            <Chooser sessions={others} onChoose={(session) => setBeside({ session })} onClose={() => setBeside(null)} />
          )}
          {secondSession && (
            <SessionPanel
              session={secondSession}
              now={now}
              onError={setNotice}
              buttons={<button onClick={() => setBeside(null)}>Close</button>}
            />
          )}
        </>
      );
    }
    if (page?.name === "library") {
      const open = (chat: Chat) => show(openChat(chat, ...SIZE));
      return <Library sessions={sessions} onOpen={open} onSelect={select} onClose={() => setPage(null)} />;
    }
    return (
      page && (
        <main className="panel">
          <NewSession
            key={page.folder}
            sessions={sessions}
            startIn={page.folder}
            onStart={(agent, cwd, task) => show(startSession(agent, cwd, task, ...SIZE))}
            onLibrary={() => openPage({ name: "library" })}
            onClose={() => setPage(null)}
          />
        </main>
      )
    );
  }

  return (
    <div className={`app ${isOpen ? "open" : ""} ${isFull ? "wide" : ""}`}>
      <div className="notices">
        {notice && (
          <div className="notice" role="status">
            {isHidden ? "There is a message. Show text to read it." : notice}
            <button onClick={() => setNotice(null)}>Dismiss</button>
          </div>
        )}
        {lost.length > 0 && (
          <div className="notice" role="status">
            <span>
              {lost.length === 1 ? "This session was" : `These ${lost.length} sessions were`} cut off{!isHidden && `: ${lost.map((desk) => desk.name ?? folderName(desk.cwd)).join(", ")}`}
            </span>
            <div className="buttons">
              <button className="primary" onClick={() => settleLost(restoreSessions(...SIZE))}>Bring back</button>
              <button title="They stay in the library" onClick={() => settleLost(forgetLostSessions())}>Not now</button>
            </div>
          </div>
        )}
      </div>
      <OfficeView
        sessions={listed && shown}
        colors={colors}
        selected={current?.session ?? null}
        isHidden={isHidden}
        isOnTop={isOnTop}
        room={current || !page ? null : page.name === "library" ? "library" : "entrance"}
        onOpen={select}
        onNew={(folder) => openPage({ name: "new", folder })}
        onLibrary={() => openPage({ name: "library" })}
        onClose={() => select(null)}
        onHide={toggleHidden}
        onTop={toggleOnTop}
      />
      {isOpen && <div className="panels">{panels()}</div>}
      <SessionBar
        sessions={shown}
        isHidden={isHidden}
        colors={colors}
        selected={[current, secondSession].flatMap((session) => session?.session ?? [])}
        now={now}
        onSelect={select}
        onNew={() => openPage({ name: "new", folder: null })}
        onLibrary={() => openPage({ name: "library" })}
      />
    </div>
  );
}

/** In place of whatever is open while text is hidden. */
function Covered({ onShow, onClose }: { onShow: () => void; onClose: () => void }) {
  return (
    <main className="panel">
      <section className="form">
        <div className="title">
          <h1>Text is hidden</h1>
          <button onClick={onClose}>Close</button>
        </div>
        <p>Names, requests and terminals stay hidden until you show them again. The agents keep working.</p>
        <button className="primary" onClick={onShow}>
          Show text
        </button>
      </section>
    </main>
  );
}

interface ChooserProps {
  sessions: Session[];
  onChoose: (session: string) => void;
  onClose: () => void;
}

/** Picks the session for the second half. */
function Chooser({ sessions, onChoose, onClose }: ChooserProps) {
  return (
    <main className="panel">
      <section className="form library">
        <div className="title">
          <h1>Show beside it</h1>
          <button onClick={onClose}>Close</button>
        </div>
        <ul>
          {sessions.map((session) => (
            <li key={session.session}>
              <button className="chat" onClick={() => onChoose(session.session)}>
                <strong>{sessionName(session)}</strong>
                <small>{folderName(session.cwd)}. {stateLabel(session.status)}</small>
              </button>
            </li>
          ))}
        </ul>
      </section>
    </main>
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
