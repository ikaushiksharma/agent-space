import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";

import { attachSession, detachSession, resizeSession, sendInput } from "./engine";

interface Props {
  session: string;
  onError: (message: string) => void;
}

const theme = {
  background: "#fffdf8",
  foreground: "#2c2a33",
  cursor: "#2c2a33",
  cursorAccent: "#fffdf8",
  selectionBackground: "#d9cbb3",
  black: "#2c2a33",
  red: "#b52a18",
  green: "#3b6e3a",
  yellow: "#8a5f12",
  blue: "#1f5f7a",
  magenta: "#7a5576",
  cyan: "#2f6f73",
  white: "#6b6570",
  brightBlack: "#746e77",
  brightRed: "#cf3a26",
  brightGreen: "#4c7f49",
  brightYellow: "#94681a",
  brightBlue: "#2f7596",
  brightMagenta: "#8c6488",
  brightCyan: "#3f7f7c",
  brightWhite: "#2c2a33",
};

/** The real terminal of one running session. Remount it with a new `key` to show another one. */
export function TerminalView({ session, onError }: Props) {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!host.current) return;
    const terminal = new Terminal({
      fontFamily: "ui-monospace, Menlo, monospace",
      fontSize: 13,
      minimumContrastRatio: 4.5,
      scrollback: 5000,
      macOptionIsMeta: true,
      theme,
    });
    const fit = new FitAddon();
    terminal.loadAddon(fit);
    terminal.open(host.current);
    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => webgl.dispose());
      terminal.loadAddon(webgl);
    } catch {
      // Without a graphics context xterm draws with ordinary elements.
    }
    fit.fit();
    terminal.focus();

    let closed = false;
    const report = (error: unknown) => {
      if (!closed) onError(String(error));
    };

    // Old output can contain questions to the terminal. Answering them again would type into the agent.
    let replaying = false;
    const input = terminal.onData((data) => {
      if (!replaying) sendInput(session, data).catch(report);
    });
    const resized = terminal.onResize(({ cols, rows }) => {
      resizeSession(session, cols, rows).catch(report);
    });

    resizeSession(session, terminal.cols, terminal.rows)
      .then(() =>
        attachSession(session, ({ replay, data }) => {
          if (closed) return;
          if (!replay) return terminal.write(data);
          replaying = true;
          terminal.reset();
          terminal.write(data, () => {
            replaying = false;
          });
        }),
      )
      .catch(report);

    const observer = new ResizeObserver(() => fit.fit());
    observer.observe(host.current);

    return () => {
      closed = true;
      observer.disconnect();
      input.dispose();
      resized.dispose();
      terminal.dispose();
      detachSession(session).catch(() => {});
    };
  }, [session, onError]);

  return <div className="terminal" ref={host} />;
}
