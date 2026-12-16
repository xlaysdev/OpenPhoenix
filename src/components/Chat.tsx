import { memo, useMemo, useState } from "react";
import { Virtuoso } from "react-virtuoso";
import { api, type Channel, type Message, type User } from "../api";
import type { ChannelCache } from "../lib/messages";
import { Avatar, displayName } from "./Avatar";

type RowProps = {
  m: Message; images: boolean;
  onReply: (m: Message) => void; onProfile: (u: User) => void; onError: (e: unknown) => void;
};

function body(m: Message) {
  return m.content.replace(/<@!?(\d+)>/g, (raw, id: string) => {
    const u = m.mentions.find((x) => x.id === id);
    return u ? `@${displayName(u)}` : raw;
  });
}

const Row = memo(function Row({ m, images, onReply, onProfile, onError }: RowProps) {
  const open = (url: string) => api.openExternal(url).catch(onError);
  return (
    <div className="message" data-message-id={m.id}>
      <button className="bare" onClick={() => onProfile(m.author)} aria-label={`Profile of ${displayName(m.author)}`}>
        <Avatar user={m.author} images={images} />
      </button>
      <div className="message-main">
        {m.referenced_message && (
          <div className="reply-context">↪ {displayName(m.referenced_message.author)}: {body(m.referenced_message).slice(0, 140)}</div>
        )}
        <div className="message-head">
          <b>{displayName(m.author)}</b>
          {m.author.bot && <span className="badge">BOT</span>}
          <time>{new Date(m.timestamp).toLocaleString()}</time>
          {m.edited_timestamp && <span className="muted small">(edited)</span>}
          <button className="reply-btn" onClick={() => onReply(m)}>Reply</button>
        </div>
        {m.content && <div className="content">{body(m)}</div>}
        {!m.content && !m.attachments.length && !m.embeds.length && (
          <div className="content muted">[No text available: system message, unsupported content, or the Message Content intent is off]</div>
        )}
        {m.embeds.map((e, i) =>
          e.title || e.description ? (
            <div className="embed" key={i}>
              {e.title && (e.url?.startsWith("https://")
                ? <button className="link" onClick={() => open(e.url!)}>{e.title}</button>
                : <b>{e.title}</b>)}
              {e.description && <div className="content">{e.description}</div>}
            </div>
          ) : null,
        )}
        {m.attachments.map((a) => {
          const isImage = images && a.content_type?.startsWith("image/") && a.proxy_url?.startsWith("https://media.discordapp.net/");
          if (!isImage)
            return <button key={a.id} className="file" onClick={() => open(a.url)}>📎 {a.filename}</button>;
          // Reserving the final size up front keeps the virtual list from jumping.
          const w = a.width || 320, h = a.height || 240, scale = Math.min(1, 360 / w, 260 / h);
          return (
            <button key={a.id} className="bare attachment" onClick={() => open(a.url)} title={a.filename}>
              <img src={a.proxy_url!} alt={a.filename} loading="lazy" decoding="async" width={Math.round(w * scale)} height={Math.round(h * scale)} />
            </button>
          );
        })}
      </div>
    </div>
  );
});

type Props = {
  channel: Channel; cache: ChannelCache; images: boolean; search: string | null;
  onSearch: (q: string | null) => void; onLoadOlder: () => void; onRetry: () => void;
  onReply: (m: Message) => void; onProfile: (u: User) => void; onError: (e: unknown) => void;
};

export function Chat({ channel, cache, images, search, onSearch, onLoadOlder, onRetry, ...row }: Props) {
  const [atBottom, setAtBottom] = useState(true);
  const q = search?.trim().toLocaleLowerCase() ?? "";
  const results = useMemo(
    () => (q ? cache.items.filter((m) => `${body(m)} ${displayName(m.author)}`.toLocaleLowerCase().includes(q)) : null),
    [q, cache.items],
  );
  const render = (m: Message) => <Row m={m} images={images} {...row} />;

  return (
    <>
      {search !== null && (
        <div className="searchbar">
          <input autoFocus placeholder="Search loaded messages" value={search} onChange={(e) => onSearch(e.target.value)} />
          <span className="muted small">{results ? `${results.length} of ${cache.items.length} loaded` : `${cache.items.length} loaded`}</span>
          <button onClick={onLoadOlder} disabled={!cache.hasMore || cache.loading}>Load older</button>
          <button onClick={() => onSearch(null)} aria-label="Close search">✕</button>
        </div>
      )}
      {cache.error && (
        <div className="error banner" role="alert">{cache.error} <button onClick={onRetry}>Retry</button></div>
      )}
      {cache.items.length === 0 ? (
        <div className="empty muted">{cache.loading ? "Loading messages…" : cache.error ? "" : `No messages in #${channel.name} yet.`}</div>
      ) : results ? (
        <Virtuoso className="messages" key={`search-${channel.id}`} data={results} computeItemKey={(_, m) => m.id} itemContent={(_, m) => render(m)} />
      ) : (
        <Virtuoso
          className="messages"
          key={channel.id}
          data={cache.items}
          firstItemIndex={cache.firstIndex}
          initialTopMostItemIndex={{ index: "LAST", align: "end" }}
          computeItemKey={(_, m) => m.id}
          itemContent={(_, m) => render(m)}
          followOutput={atBottom ? "auto" : false}
          atBottomStateChange={setAtBottom}
          startReached={() => { if (cache.hasMore && !cache.loading && !cache.error) onLoadOlder(); }}
          increaseViewportBy={200}
        />
      )}
    </>
  );
}
