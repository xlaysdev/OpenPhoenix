import { useMemo, useState } from "react";
import type { Channel, Guild } from "../api";

type Item = { key: string; label: string; hint: string; go: () => void };
type Props = {
  guilds: Guild[]; channels: Channel[]; onGuild: (id: string) => void; onChannel: (id: string) => void; onClose: () => void;
};

export function Switcher({ guilds, channels, onGuild, onChannel, onClose }: Props) {
  const [q, setQ] = useState("");
  const [index, setIndex] = useState(0);
  const items = useMemo<Item[]>(() => {
    const all: Item[] = [
      ...channels.map((c) => ({ key: `c${c.id}`, label: `# ${c.name}`, hint: "Channel", go: () => onChannel(c.id) })),
      ...guilds.map((g) => ({ key: `g${g.id}`, label: g.name, hint: "Server", go: () => onGuild(g.id) })),
    ];
    const needle = q.trim().toLocaleLowerCase();
    return all.filter((i) => i.label.toLocaleLowerCase().includes(needle)).slice(0, 30);
  }, [q, guilds, channels, onGuild, onChannel]);

  const pick = (i: Item) => { i.go(); onClose(); };
  return (
    <div className="modal-back" onClick={onClose}>
      <div className="panel modal switcher" role="dialog" aria-label="Quick switcher" onClick={(e) => e.stopPropagation()}>
        <input autoFocus placeholder="Jump to a server or channel" value={q}
          onChange={(e) => { setQ(e.target.value); setIndex(0); }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") { e.preventDefault(); setIndex((i) => Math.min(items.length - 1, i + 1)); }
            if (e.key === "ArrowUp") { e.preventDefault(); setIndex((i) => Math.max(0, i - 1)); }
            if (e.key === "Enter" && items[index]) pick(items[index]);
          }} />
        {items.map((i, n) => (
          <button key={i.key} className={`option ${n === index ? "active" : ""}`} onClick={() => pick(i)}>
            <span>{i.label}</span><span className="muted small">{i.hint}</span>
          </button>
        ))}
        {!items.length && <div className="muted pad">No matches in your servers or this server's channels.</div>}
      </div>
    </div>
  );
}
