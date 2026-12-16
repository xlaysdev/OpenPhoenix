import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { api, errorText, type Channel, type GatewayEvent, type GatewayState, type Guild, type Member, type Message, type Settings as S, type User } from "./api";
import { emptyCache, merge, remove, touch, type ChannelCache } from "./lib/messages";
import { displayName, GuildIcon } from "./components/Avatar";
import { Chat } from "./components/Chat";
import { Composer } from "./components/Composer";
import { Connect } from "./components/Connect";
import { Members } from "./components/Members";
import { Profile } from "./components/Profile";
import { Settings } from "./components/Settings";
import { Switcher } from "./components/Switcher";

type Boot = { settings: S; version: string };

export function App() {
  const [boot, setBoot] = useState<Boot | null>(null);
  const [bot, setBot] = useState<User | null>(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [hasToken, setHasToken] = useState(false);

  const start = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const b = await api.bootstrap();
      setBoot({ settings: b.settings, version: b.version });
      setHasToken(b.has_bot_token);
      if (b.has_bot_token) setBot(await api.resumeBot());
    } catch (e) {
      setError(errorText(e));
      if ((e as { kind?: string })?.kind === "unauthorized") setHasToken(false);
    } finally {
      setBusy(false);
    }
  }, []);

  const started = useRef(false);
  useEffect(() => {
    if (!started.current) { started.current = true; void start(); }
  }, [start]);

  if (busy) return <div className="empty full muted">Starting…</div>;
  if (!boot || (hasToken && !bot))
    return (
      <div className="connect"><div className="panel connect-card">
        <h1>Can't connect</h1>
        <div className="error" role="alert">{error}</div>
        <button className="primary" onClick={start}>Try again</button>
        {boot && <button onClick={() => api.disconnectBot().then(start, (e) => setError(errorText(e)))}>Use a different token</button>}
      </div></div>
    );
  if (!bot) return <Connect initialError={error} onConnected={(u) => { setBot(u); setHasToken(true); }} />;
  return (
    <Client bot={bot} version={boot.version} settings={boot.settings}
      onSettings={(settings) => setBoot({ ...boot, settings })}
      onDisconnect={() => api.disconnectBot().then(() => { setBot(null); setHasToken(false); setError(null); }, (e) => setError(errorText(e)))} />
  );
}

type Note = { id: string; guildId: string; channelId: string; title: string; body: string };
type ClientProps = { bot: User; version: string; settings: S; onSettings: (s: S) => void; onDisconnect: () => void };

const TEXT_KINDS = new Set([0, 2, 5]);

async function systemNotify(title: string, body: string) {
  if (!(await isPermissionGranted()) && (await requestPermission()) !== "granted") return;
  sendNotification({ title, body });
}

function Client({ bot, version, settings, onSettings, onDisconnect }: ClientProps) {
  const [guilds, setGuilds] = useState<Guild[]>([]);
  const [guildId, setGuildId] = useState<string | null>(null);
  const [channels, setChannels] = useState<Channel[]>([]);
  const [channelId, setChannelId] = useState<string | null>(null);
  const [caches, setCaches] = useState<Map<string, ChannelCache>>(new Map());
  const [unread, setUnread] = useState<Set<string>>(new Set());
  const [notes, setNotes] = useState<Note[]>([]);
  const [status, setStatus] = useState<{ state: GatewayState; detail: string | null }>({ state: "connecting", detail: null });
  const [error, setError] = useState<string | null>(null);
  const [replyTo, setReplyTo] = useState<Message | null>(null);
  const [profile, setProfile] = useState<{ user: User; member: Member | null } | null>(null);
  const [overlay, setOverlay] = useState<"settings" | "switcher" | "notes" | null>(null);
  const [search, setSearch] = useState<string | null>(null);
  const [showMembers, setShowMembers] = useState(() => window.innerWidth >= 1000);
  const [showChannels, setShowChannels] = useState(() => window.innerWidth >= 760);
  const [epoch, setEpoch] = useState(0);

  useEffect(() => {
    const narrow = window.matchMedia("(max-width: 759px)"), medium = window.matchMedia("(max-width: 999px)");
    const onNarrow = () => setShowChannels(!narrow.matches);
    const onMedium = () => setShowMembers(!medium.matches);
    narrow.addEventListener("change", onNarrow);
    medium.addEventListener("change", onMedium);
    return () => { narrow.removeEventListener("change", onNarrow); medium.removeEventListener("change", onMedium); };
  }, []);

  const live = useRef({ settings, channelId, guildId, guilds, epoch });
  live.current = { settings, channelId, guildId, guilds, epoch };
  const wanted = useRef<string | null>(null);
  const inflight = useRef(new Set<string>());

  const report = useCallback((e: unknown) => setError(errorText(e)), []);
  const patch = useCallback((id: string, f: (c: ChannelCache) => ChannelCache) => {
    setCaches((all) => {
      const c = all.get(id);
      return c ? new Map(all).set(id, f(c)) : all;
    });
  }, []);

  const load = useCallback(async (id: string, before?: string) => {
    const at = live.current.epoch;
    const key = `${at}:${id}`;
    if (inflight.current.has(key)) return;
    inflight.current.add(key);
    patch(id, (c) => ({ ...c, loading: true, error: null }));
    try {
      const page = await api.messages(id, before);
      if (live.current.epoch !== at) return;
      patch(id, (c) => ({ ...merge(c, page), loading: false, hasMore: before || c.items.length === 0 ? page.length === 50 : c.hasMore }));
    } catch (e) {
      if (live.current.epoch !== at) return;
      patch(id, (c) => ({ ...c, loading: false, error: errorText(e) }));
    } finally {
      inflight.current.delete(key);
    }
  }, [patch]);

  const loadGuilds = useCallback(() => {
    api.guilds().then((g) => {
      setGuilds(g);
      setGuildId((cur) => (cur && g.some((x) => x.id === cur) ? cur : g[0]?.id ?? null));
    }, report);
  }, [report]);

  useEffect(loadGuilds, [loadGuilds, epoch]);

  const [channelsEpoch, setChannelsEpoch] = useState(0);
  useEffect(() => {
    if (!guildId) { setChannels([]); setChannelId(null); return; }
    let current = true;
    api.channels(guildId).then((list) => {
      if (!current) return;
      const sorted = list.sort((a, b) => a.position - b.position);
      setChannels(sorted);
      const usable = sorted.filter((c) => TEXT_KINDS.has(c.type));
      setChannelId((cur) => {
        const target = wanted.current;
        wanted.current = null;
        if (target && usable.some((c) => c.id === target)) return target;
        if (cur && usable.some((c) => c.id === cur)) return cur;
        return (usable.find((c) => c.type !== 2) ?? usable[0])?.id ?? null;
      });
    }, (e) => { if (current) report(e); });
    return () => { current = false; };
  }, [guildId, epoch, channelsEpoch, report]);

  useEffect(() => {
    setReplyTo(null);
    setSearch(null);
    if (!channelId) return;
    setUnread((u) => { if (!u.has(channelId)) return u; const n = new Set(u); n.delete(channelId); return n; });
    setCaches((all) => touch(all, channelId));
  }, [channelId]);

  const needsLoad = channelId ? caches.get(channelId) : undefined;
  const fetched = useRef(new WeakSet<ChannelCache["items"]>());
  useEffect(() => {
    if (channelId && needsLoad && needsLoad.loading && !fetched.current.has(needsLoad.items)) {
      fetched.current.add(needsLoad.items);
      void load(channelId);
    }
  }, [channelId, needsLoad, load]);

  useEffect(() => {
    let sawStatus = false;
    const unlisten = listen<GatewayEvent>("gateway", ({ payload: e }) => {
      switch (e.type) {
        case "status": sawStatus = true; setStatus({ state: e.state, detail: e.detail }); break;
        case "guilds_changed": loadGuilds(); break;
        case "channels_changed": if (e.guild_id === live.current.guildId) setChannelsEpoch((n) => n + 1); break;
        case "resync":
          inflight.current.clear();
          setEpoch((n) => n + 1);
          setCaches(() => (live.current.channelId ? touch(new Map(), live.current.channelId) : new Map()));
          break;
        case "message_update": patch(e.message.channel_id, (c) => (c.items.some((m) => m.id === e.message.id) ? merge(c, [e.message]) : c)); break;
        case "message_delete": patch(e.channel_id, (c) => remove(c, e.ids)); break;
        case "message_create": {
          const m = e.message;
          patch(m.channel_id, (c) => merge(c, [m]));
          if (m.author.id === bot.id) break;
          const visible = m.channel_id === live.current.channelId && document.hasFocus();
          if (m.channel_id !== live.current.channelId) setUnread((u) => new Set(u).add(m.channel_id));
          const { notify_all_messages, desktop_notifications } = live.current.settings;
          const relevant = notify_all_messages || m.mentions.some((u) => u.id === bot.id);
          if (visible || !relevant || !m.guild_id) break;
          const where = live.current.guilds.find((g) => g.id === m.guild_id)?.name ?? "Discord";
          const note: Note = { id: m.id, guildId: m.guild_id, channelId: m.channel_id, title: `${displayName(m.author)} · ${where}`, body: m.content.slice(0, 200) || "New message" };
          setNotes((n) => [note, ...n].slice(0, 50));
          if (desktop_notifications) systemNotify(note.title, note.body).catch(report);
        }
      }
    });
    unlisten
      .then(() => api.gatewayStatus())
      .then((s) => { if (s && !sawStatus) setStatus({ state: s.state, detail: s.detail }); })
      .catch(report);
    return () => { void unlisten.then((f) => f()); };
  }, [bot.id, loadGuilds, patch, report]);

  const openChannel = useCallback((guild: string, channel: string) => {
    if (guild === live.current.guildId) setChannelId(channel);
    else { wanted.current = channel; setGuildId(guild); }
  }, []);
  const pickGuild = useCallback((id: string) => setGuildId(id), []);
  const pickChannel = useCallback((id: string) => {
    setChannelId(id);
    if (window.innerWidth < 760) setShowChannels(false);
  }, []);
  const closeOverlay = useCallback(() => setOverlay(null), []);
  const showProfile = useCallback((user: User) => setProfile({ user, member: null }), []);

  const usable = useMemo(() => channels.filter((c) => TEXT_KINDS.has(c.type)), [channels]);
  const groups = useMemo(() => {
    const cats = channels.filter((c) => c.type === 4);
    const known = new Set(cats.map((c) => c.id));
    return [
      { id: "", name: null as string | null, channels: usable.filter((c) => !c.parent_id || !known.has(c.parent_id)) },
      ...cats.map((cat) => ({ id: cat.id, name: cat.name, channels: usable.filter((c) => c.parent_id === cat.id) })),
    ].filter((g) => g.channels.length);
  }, [channels, usable]);
  const ordered = useMemo(() => groups.flatMap((g) => g.channels), [groups]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const k = e.key.toLowerCase();
      if (e.key === "Escape") {
        if (profile) setProfile(null);
        else if (overlay) setOverlay(null);
        else if (search !== null) setSearch(null);
        else setReplyTo(null);
      } else if (e.ctrlKey && k === "k") { e.preventDefault(); setOverlay("switcher"); }
      else if (e.ctrlKey && !e.shiftKey && k === "f") { e.preventDefault(); if (channelId) setSearch((s) => s ?? ""); }
      else if (e.ctrlKey && e.key === ",") { e.preventDefault(); setOverlay("settings"); }
      else if (e.ctrlKey && e.shiftKey && k === "m") { e.preventDefault(); setShowMembers((v) => !v); }
      else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && ordered.length && !overlay && !profile) {
        e.preventDefault();
        const i = ordered.findIndex((c) => c.id === channelId);
        setChannelId(ordered[(i + (e.key === "ArrowDown" ? 1 : -1) + ordered.length) % ordered.length].id);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [profile, overlay, search, channelId, ordered]);

  const guild = guilds.find((g) => g.id === guildId);
  const channel = usable.find((c) => c.id === channelId);
  const cache = channelId ? caches.get(channelId) ?? emptyCache() : null;
  const images = settings.load_images;

  return (
    <div className="app">
      <nav className="servers" aria-label="Servers">
        {guilds.map((g) => (
          <button key={g.id} className={`server ${g.id === guildId ? "active" : ""}`} title={g.name} aria-label={g.name} onClick={() => setGuildId(g.id)}>
            <GuildIcon id={g.id} name={g.name} icon={g.icon} images={images} />
          </button>
        ))}
        <div className="spacer" />
        <button className="tool" onClick={() => setOverlay("notes")} title="Notifications" aria-label="Notifications">
          🔔{notes.length > 0 && <span className="count">{notes.length}</span>}
        </button>
        <button className="tool" onClick={() => setOverlay("settings")} title="Settings (Ctrl+,)" aria-label="Settings">⚙</button>
      </nav>

      {showChannels && (
        <aside className="channels panel">
          <header>{guild?.name ?? "No server"}</header>
          <div className="channel-scroll">
            {groups.map((g) => (
              <section key={g.id}>
                {g.name && <h4>{g.name}</h4>}
                {g.channels.map((c) => (
                  <button key={c.id} className={`channel ${c.id === channelId ? "active" : ""} ${unread.has(c.id) ? "unread" : ""}`} onClick={() => pickChannel(c.id)}>
                    <span className="hash">{c.type === 2 ? "🔊" : "#"}</span><span className="name">{c.name}</span>
                  </button>
                ))}
              </section>
            ))}
            {guild && !usable.length && <p className="muted pad small">No text channels visible to the bot.</p>}
          </div>
          <footer><span className={`dot ${status.state}`} /> <span className="name">{displayName(bot)}</span></footer>
        </aside>
      )}

      <main className="chat panel">
        <header>
          <button onClick={() => setShowChannels((v) => !v)} title="Show or hide channels" aria-label="Show or hide channels">☰</button>
          <div className="title"><b>{channel ? `# ${channel.name}` : "OpenPhoenix"}</b>{channel?.topic && <span className="muted">{channel.topic}</span>}</div>
          <button onClick={() => setOverlay("switcher")} title="Jump to (Ctrl+K)">Jump</button>
          {channel && <button onClick={() => setSearch((s) => (s === null ? "" : null))} title="Search (Ctrl+F)">Search</button>}
          {guild && <button onClick={() => setShowMembers((v) => !v)} title="Members (Ctrl+Shift+M)">Members</button>}
        </header>
        {status.state !== "connected" && (
          <div className={`status-banner ${status.state}`} role="status">
            {status.state === "connecting" && "Connecting to real-time updates…"}
            {status.state === "reconnecting" && `Reconnecting… ${status.detail ?? ""}`}
            {status.state === "disconnected" && "Real-time updates are off."}
            {status.state === "failed" && <>{status.detail} <button onClick={() => api.reconnectGateway().catch(report)}>Retry</button></>}
          </div>
        )}
        {error && <div className="error banner" role="alert">{error} <button onClick={() => setError(null)}>Dismiss</button></div>}
        {channel && cache ? (
          <>
            <Chat channel={channel} cache={cache} images={images} search={search} onSearch={setSearch}
              onLoadOlder={() => load(channel.id, cache.items[0]?.id)} onRetry={() => load(channel.id)}
              onReply={setReplyTo} onProfile={showProfile} onError={report} />
            <Composer key={channel.id} channel={channel} replyTo={replyTo} onCancelReply={() => setReplyTo(null)}
              onSent={(m) => patch(m.channel_id, (c) => merge(c, [m]))} />
          </>
        ) : (
          <div className="empty muted">
            {guilds.length ? "Select a channel." : <>This bot isn't in any server yet.<br />Open Settings, sign in with Discord and use “Add bot”, or invite it from the Developer Portal.</>}
          </div>
        )}
      </main>

      {showMembers && guildId && <Members key={`${guildId}:${epoch}`} guildId={guildId} images={images} onProfile={(user, member) => setProfile({ user, member })} />}

      {profile && guildId && <Profile {...profile} guildId={guildId} images={images} onClose={() => setProfile(null)} />}
      {overlay === "settings" && <Settings settings={settings} bot={bot} version={version} onSaved={onSettings} onClose={closeOverlay} onDisconnect={onDisconnect} />}
      {overlay === "switcher" && <Switcher guilds={guilds} channels={ordered} onGuild={pickGuild} onChannel={pickChannel} onClose={closeOverlay} />}
      {overlay === "notes" && (
        <div className="modal-back" onClick={closeOverlay}>
          <div className="panel modal notes" role="dialog" aria-label="Notifications" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head"><h2>Notifications</h2><button onClick={closeOverlay} aria-label="Close notifications">✕</button></div>
            {notes.map((n) => (
              <button key={n.id} className="option column" onClick={() => {
                openChannel(n.guildId, n.channelId);
                setNotes((all) => all.filter((x) => x.id !== n.id));
                setOverlay(null);
              }}><b>{n.title}</b><span>{n.body}</span></button>
            ))}
            {notes.length ? <button onClick={() => setNotes([])}>Clear all</button> : <p className="muted">No new notifications.</p>}
          </div>
        </div>
      )}
    </div>
  );
}
