import { Terminal } from "@xterm/xterm";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { attachSession, detachSession, listSessions, type Session } from "./engine";
import { Helpers } from "./Helpers";
import { duration, stateLabel } from "./status";

interface Props {
  session: Session;
  isHidden: boolean;
  /** The pointer, inside the office. */
  x: number;
  y: number;
}

const LINES = 8;
const REFRESH_MS = 200;

/** What an agent is doing, without opening it. */
export function Peek({ session: { session, status, outside }, isHidden, x, y }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const lines = useLastLines(outside || isHidden ? null : session);
  const [place, setPlace] = useState({ left: x + 18, top: y + 18 });

  useLayoutEffect(() => {
    const [own, office] = [box.current, box.current?.offsetParent];
    if (!own || !office) return;
    const fit = (at: number, size: number, space: number) => Math.max(8, Math.min(at, space - size - 8));
    setPlace({
      left: fit(x + 18, own.offsetWidth, office.clientWidth),
      top: y + 18 + own.offsetHeight > office.clientHeight ? Math.max(8, y - own.offsetHeight - 18) : y + 18,
    });
  }, [x, y]);

  return (
    <div className="peek" ref={box} style={place}>
      <p>
        <strong>{stateLabel(status)}</strong>
        {status.since > 0 && `, ${duration(status.since, Date.now())}`}
      </p>
      {status.prompt && <p>You asked: {status.prompt}</p>}
      {status.detail && <p>{status.detail}</p>}
      <Helpers helpers={status.helpers} />
      {outside && <p>Runs in Terminal. Click to move it here.</p>}
      {!outside && !isHidden && <pre>{lines.join("\n")}</pre>}
    </div>
  );
}

/** Reads the terminal without showing it. */
function useLastLines(session: string | null) {
  const [lines, setLines] = useState<string[]>([]);

  useEffect(() => {
    if (!session) return;
    let closed = false;
    let timer = 0;
    let terminal: Terminal | undefined;

    const read = () => {
      timer = 0;
      if (terminal) setLines(lastLines(terminal));
    };
    listSessions()
      .then((sessions) => {
        const found = sessions.find((item) => item.session === session);
        if (!found || closed) return;
        // Agents draw for their terminal's size, so any other would garble it.
        terminal = new Terminal({ cols: found.cols || 100, rows: found.rows || 30, scrollback: 0 });
        return attachSession(session, ({ replay, data }, done) => {
          if (closed || !terminal) return;
          if (replay) terminal.reset();
          terminal.write(data, () => {
            done();
            if (!closed) timer ||= window.setTimeout(read, replay ? 0 : REFRESH_MS);
          });
        });
      })
      // The status above still tells the essentials.
      .catch(() => {});

    return () => {
      closed = true;
      clearTimeout(timer);
      terminal?.dispose();
      detachSession(session).catch(() => {});
    };
  }, [session]);

  return lines;
}

function lastLines({ buffer: { active }, rows }: Terminal) {
  const lines = Array.from({ length: rows }, (_, row) => active.getLine(active.baseY + row)?.translateToString(true) ?? "");
  // Empty lines, frames and an empty input box only take space here.
  return lines.filter((line) => /[\p{L}\p{N}]/u.test(line)).slice(-LINES);
}
