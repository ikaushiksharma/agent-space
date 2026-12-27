import { useEffect, useMemo, useState } from "react";

import { type Agent, type Chat, listChats, type Session } from "./engine";
import { agentNames, duration, folderName } from "./status";

interface Props {
  /** Everything that is open now, so no chat is opened twice. */
  sessions: Session[];
  onOpen: (chat: Chat) => Promise<void>;
  onSelect: (session: string) => void;
  onClose: () => void;
}

/** Older chats of one project that are shown before you ask for more. */
const FEW = 4;
const agents = Object.keys(agentNames) as Agent[];

type Loaded = Partial<Record<Agent, Chat[] | "failed">>;

/** Past chats by project, the latest first. */
export function Library({ sessions, onOpen, onSelect, onClose }: Props) {
  const loaded = useChats();
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [opening, setOpening] = useState<string | null>(null);
  const [now] = useState(Date.now);
  const projects = useMemo(() => group(loaded, query), [loaded, query]);
  const missing = agents.filter((agent) => !loaded[agent]);

  async function open(chat: Chat) {
    setOpening(chat.id);
    await onOpen(chat);
    setOpening(null);
  }

  return (
    <main className="panel">
      <section className="form library">
        <div className="title">
          <h1>Library</h1>
          <button type="button" onClick={onClose}>
            Close
          </button>
        </div>
        <input
          type="search"
          aria-label="Search your chats"
          placeholder="Search by name, request or folder"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          autoFocus
        />
        {projects.map(([cwd, chats]) => {
          const isShort = !query && !expanded.has(cwd) && chats.length > FEW + 1;
          return (
            <section key={cwd}>
              <h2 title={cwd}>{folderName(cwd)}</h2>
              <ul>
                {(isShort ? chats.slice(0, FEW) : chats).map((chat) => {
                  const session = sessions.find((item) => item.chat === chat.id);
                  return (
                    <li key={chat.id}>
                      <button
                        className="chat"
                        disabled={opening !== null}
                        onClick={() => (session ? onSelect(session.session) : open(chat))}
                      >
                        <strong>{chat.name}</strong>
                        <span>{opening === chat.id ? "Opening" : session ? (session.outside ? "In Terminal" : "At a desk") : ""}</span>
                        <small>
                          {agentNames[chat.agent]}, {ago(chat.updated, now)}
                          {chat.prompt && chat.prompt !== chat.name && `. ${chat.prompt}`}
                        </small>
                      </button>
                    </li>
                  );
                })}
              </ul>
              {isShort && (
                <button type="button" onClick={() => setExpanded(new Set([...expanded, cwd]))}>
                  Show all {chats.length}
                </button>
              )}
            </section>
          );
        })}
        {missing.length > 0 && <p role="status">Looking for {missing.map((agent) => agentNames[agent]).join(" and ")} chats</p>}
        {agents.map((agent) => loaded[agent] === "failed" && <p key={agent}>{agentNames[agent]} chats could not be read.</p>)}
        {missing.length === 0 && projects.length === 0 && <p>{query ? "No chat matches this." : "There are no older chats yet."}</p>}
      </section>
    </main>
  );
}

function useChats() {
  const [loaded, setLoaded] = useState<Loaded>({});
  useEffect(() => {
    // Codex takes longer, so each appears as soon as it is ready.
    for (const agent of agents) {
      const show = (chats: Chat[] | "failed") => setLoaded((current) => ({ ...current, [agent]: chats }));
      listChats(agent).then(show, () => show("failed"));
    }
  }, []);
  return loaded;
}

function group(loaded: Loaded, query: string) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const chats = agents.flatMap((agent) => (Array.isArray(loaded[agent]) ? loaded[agent] : []));
  const found = chats
    .filter(({ name, prompt, cwd }) => {
      const text = `${name} ${prompt ?? ""} ${cwd}`.toLowerCase();
      return words.every((word) => text.includes(word));
    })
    .sort((a, b) => b.updated - a.updated);
  return [...Map.groupBy(found, (chat) => chat.cwd)];
}

function ago(time: number, now: number) {
  const text = duration(time, now);
  return text === "just now" ? text : `${text} ago`;
}
