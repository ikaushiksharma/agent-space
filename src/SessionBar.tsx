import { useEffect, useRef } from "react";

import type { Session } from "./engine";
import { theme } from "./scene/theme";
import { agentNames, duration, folderName, helperCount, needsYou, sessionName, stateLabel } from "./status";

interface Props {
  sessions: Session[];
  colors: ReadonlyMap<string, number>;
  /** The open ones. Two while they are side by side. */
  selected: string[];
  now: number;
  isHidden: boolean;
  onSelect: (session: string) => void;
  onNew: () => void;
  onLibrary: () => void;
}

export function SessionBar({ sessions, colors, selected, now, isHidden, onSelect, onNew, onLibrary }: Props) {
  const list = useRef<HTMLUListElement>(null);
  const waiting = sessions.filter((session) => needsYou(session.status));
  // The one after the open session, so that clicking again goes on to the next.
  const next = waiting[(waiting.findIndex((session) => selected.includes(session.session)) + 1) % waiting.length];

  useEffect(() => {
    list.current?.querySelector(".selected")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [selected.join()]);

  return (
    <nav className="bar" aria-label="Sessions">
      <button onClick={onNew}>New session</button>
      <button onClick={onLibrary}>Library</button>
      {next && (
        <button className="waiting" onClick={() => onSelect(next.session)}>
          {waiting.length === 1 ? "1 needs you" : `${waiting.length} need you`}
        </button>
      )}
      {sessions.length === 0 && <p>Nobody is here yet. Click an empty desk to start an agent.</p>}
      <ul ref={list}>
        {sessions.map((session, index) => {
          const { status, cwd, agent } = session;
          const className = `${selected.includes(session.session) ? "selected" : ""} ${needsYou(status) ? "needs-you" : ""}`;
          const time = status.since > 0 ? `, ${duration(status.since, now)}` : "";
          // No room for both, and the open session shows the time.
          const helpers = !needsYou(status) && status.helpers.length > 0 && `, ${helperCount(status.helpers.length)}`;
          return (
            <li key={session.session}>
              <button
                className={className}
                onClick={() => onSelect(session.session)}
                title={isHidden ? undefined : `${agent ? `${agentNames[agent]} in ` : ""}${folderName(cwd)}${session.outside ? ", running in Terminal" : ""}`}
              >
                <i style={{ background: theme.colors[colors.get(cwd) ?? 0] }} />
                <strong>{session.outside && ">_ "}{sessionName(session)}</strong>
                <kbd>{index < 9 && `⌘${index + 1}`}</kbd>
                <small>{stateLabel(status) + (helpers || time)}</small>
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
