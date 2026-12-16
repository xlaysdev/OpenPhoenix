import { useCallback, useEffect, useRef, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { api, errorText, type Member, type User } from "../api";
import { Avatar, displayName } from "./Avatar";

/** Mounted with key=guildId; fetches only while the panel is open. */
export function Members({ guildId, images, onProfile }: { guildId: string; images: boolean; onProfile: (u: User, m: Member) => void }) {
  const [items, setItems] = useState<Member[]>([]);
  const [more, setMore] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);
  const started = useRef(false);

  const load = useCallback(async (after?: string) => {
    if (busy.current) return;
    busy.current = true;
    setError(null);
    try {
      const page = await api.members(guildId, after);
      setItems((cur) => [...new Map([...cur, ...page].map((m) => [m.user.id, m])).values()]);
      setMore(page.length === 200);
    } catch (e) {
      const forbidden = (e as { kind?: string })?.kind === "forbidden";
      setError(errorText(e) + (forbidden ? " Enable the Server Members intent for your bot in the Developer Portal." : ""));
    } finally {
      busy.current = false;
    }
  }, [guildId]);

  useEffect(() => {
    if (!started.current) { started.current = true; void load(); }
  }, [load]);

  return (
    <aside className="members panel">
      <header>Members{items.length > 0 && ` — ${items.length}${more ? "+" : ""}`}</header>
      {error && <div className="error pad" role="alert">{error} <button onClick={() => load(items.at(-1)?.user.id)}>Retry</button></div>}
      {!error && !items.length && <div className="muted pad">{more ? "Loading…" : "No members."}</div>}
      <Virtuoso
        className="grow" data={items} computeItemKey={(_, m) => m.user.id}
        endReached={() => { if (more && !error && items.length) void load(items.at(-1)!.user.id); }}
        itemContent={(_, m) => (
          <button className="member" onClick={() => onProfile(m.user, m)}>
            <Avatar user={m.user} size={30} images={images} />
            <span>{m.nick || displayName(m.user)}</span>
            {m.user.bot && <span className="badge">BOT</span>}
          </button>
        )}
      />
    </aside>
  );
}
