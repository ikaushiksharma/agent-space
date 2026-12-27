import { useEffect, useRef, useState } from "react";

import { type Appearance, appearances, applyAppearance, savedAppearance } from "./appearance";
import type { Session } from "./engine";
import { Icon } from "./Icon";
import { Peek } from "./Peek";
import type { Agent } from "./scene/office";
import { type RoomInUse, Scene, type Target } from "./scene/scene";
import { chosenTheme, chooseTheme, themes } from "./scene/theme";
import { needsYou, sessionName } from "./status";

interface Props {
  /** Nothing until they have been listed once. */
  sessions: Session[] | null;
  /** Each project's colour in the theme. */
  colors: ReadonlyMap<string, number>;
  selected: string | null;
  room: RoomInUse;
  /** Names and text are hidden. The sessions already come without them. */
  isHidden: boolean;
  isOnTop: boolean;
  onOpen: (session: string) => void;
  /** An empty desk was clicked. A studio in use tells its folder. */
  onNew: (folder: string | null) => void;
  onLibrary: () => void;
  onClose: () => void;
  onHide: () => void;
  onTop: () => void;
}

/** Long enough that crossing the office with the pointer opens nothing. */
const PEEK_DELAY = 250;

const looks: Record<Appearance, { icon: string; name: string }> = {
  auto: { icon: "◐", name: "Colours: same as your Mac" },
  light: { icon: "☀\uFE0E", name: "Colours: light" },
  dark: { icon: "☾\uFE0E", name: "Colours: dark" },
};

const agentOf = (session: Session, colors: Props["colors"]): Agent => ({
  id: session.session,
  project: session.cwd,
  color: colors.get(session.cwd) ?? 0,
  name: sessionName(session),
  state: needsYou(session.status) ? "needs-you" : session.status.activity,
  helpers: session.status.helpers.map((helper) => helper.name),
  outside: session.outside,
});

export function OfficeView({ sessions, colors, selected, room, isHidden, isOnTop, ...actions }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const names = useRef<HTMLDivElement>(null);
  const scene = useRef<Scene>(null);
  const [appearance, setAppearance] = useState(savedAppearance);
  const [theme, setTheme] = useState(chosenTheme);
  const [hovered, setHovered] = useState<{ id: string; x: number; y: number } | null>(null);
  const latest = useRef(actions);
  latest.current = actions;

  useEffect(() => {
    if (!canvas.current || !names.current) return;
    let timer = 0;
    let over: string | null = null;
    const made = new Scene(canvas.current, names.current, {
      onPick: (target: Target) => {
        clearTimeout(timer);
        setHovered((over = null));
        if (!target) latest.current.onClose();
        else if ("agent" in target) latest.current.onOpen(target.agent);
        else if ("desk" in target) latest.current.onNew(target.desk.project);
        else latest.current.onLibrary();
      },
      onHover: (id, { x, y }) => {
        if (id === over) return;
        over = id;
        clearTimeout(timer);
        setHovered(null);
        if (id) timer = window.setTimeout(() => setHovered({ id, x, y }), PEEK_DELAY);
      },
    });
    scene.current = made;
    return () => {
      clearTimeout(timer);
      made.dispose();
    };
  }, []);

  useEffect(() => {
    // The first list is in place at once, so an empty one must not come before it.
    if (sessions) scene.current?.update(sessions.map((session) => agentOf(session, colors)), selected, room, isHidden);
  }, [sessions, colors, selected, room, isHidden]);

  function changeAppearance() {
    const next = appearances[(appearances.indexOf(appearance) + 1) % appearances.length]!;
    setAppearance(next);
    applyAppearance(next).catch(console.error);
  }

  function changeTheme(id: string) {
    chooseTheme(id);
    setTheme(id);
    scene.current?.redraw();
  }

  const waiting = sessions?.filter((session) => needsYou(session.status)).length ?? 0;
  const peeked = sessions?.find((session) => session.session === hovered?.id && session.session !== selected);

  return (
    <section className="office" aria-label="Office">
      <canvas ref={canvas} role="img" aria-label={`Office with ${sessions?.length ?? 0} agents. ${waiting} need you.`} />
      <div className="names" ref={names} aria-hidden="true" />
      <div className="view">
        <Toggle icon={isHidden ? "eye-off" : "eye"} label="Hide names and text" isOn={isHidden} onClick={actions.onHide} />
        <Toggle icon="pin" label="Keep on top of other windows" isOn={isOnTop} onClick={actions.onTop} />
        <select value={theme} onChange={(event) => changeTheme(event.target.value)} {...name("Theme")}>
          {themes.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>
        <button className="icon" onClick={changeAppearance} {...name(looks[appearance].name)}>
          {looks[appearance].icon}
        </button>
        <button {...name("Zoom out")} onClick={() => scene.current?.zoom(-1)}>
          −
        </button>
        <button {...name("Zoom in")} onClick={() => scene.current?.zoom(1)}>
          +
        </button>
        <button onClick={() => scene.current?.fit()}>Fit</button>
      </div>
      {hovered && peeked && <Peek key={peeked.session} session={peeked} isHidden={isHidden} x={hovered.x} y={hovered.y} />}
    </section>
  );
}

const name = (text: string) => ({ title: text, "aria-label": text });

interface ToggleProps {
  icon: Parameters<typeof Icon>[0]["name"];
  label: string;
  isOn: boolean;
  onClick: () => void;
}

const Toggle = ({ icon, label, isOn, onClick }: ToggleProps) => (
  <button className="icon" aria-pressed={isOn} onClick={onClick} {...name(label)}>
    <Icon name={icon} />
  </button>
);
