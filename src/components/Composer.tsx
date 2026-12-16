import { useRef, useState } from "react";
import { api, errorText, type Channel, type Message, type Picked } from "../api";
import { displayName } from "./Avatar";

type Props = {
  channel: Channel; replyTo: Message | null; onCancelReply: () => void; onSent: (m: Message) => void;
};

/** Mounted with key=channel.id, so a draft or attachment can never be sent to another channel. */
export function Composer({ channel, replyTo, onCancelReply, onSent }: Props) {
  const [text, setText] = useState("");
  const [files, setFiles] = useState<Picked[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Reused when retrying unchanged content, so Discord can deduplicate the send.
  const nonce = useRef<string | null>(null);
  const length = [...text].length;
  const canSend = !busy && length <= 2000 && (text.trim().length > 0 || files.length > 0);

  async function send() {
    if (!canSend) return;
    setBusy(true);
    setError(null);
    nonce.current ??= crypto.randomUUID().replace(/-/g, "").slice(0, 25);
    try {
      const m = await api.sendMessage(channel.id, text, replyTo?.id ?? null, files.map((f) => f.handle), nonce.current);
      nonce.current = null;
      setText("");
      setFiles([]);
      onCancelReply();
      onSent(m);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function attach() {
    setError(null);
    try {
      const picked = await api.pickImages();
      nonce.current = null;
      setFiles((f) => [...f, ...picked]);
    } catch (e) {
      setError(errorText(e));
    }
  }

  function drop(handle: number) {
    nonce.current = null;
    setFiles((f) => f.filter((x) => x.handle !== handle));
    api.discardImages([handle]).catch((e) => setError(errorText(e)));
  }

  return (
    <div className="composer">
      {error && <div className="error" role="alert">{error}</div>}
      {replyTo && (
        <div className="chip">Replying to {displayName(replyTo.author)}
          <button onClick={() => { nonce.current = null; onCancelReply(); }} aria-label="Cancel reply">✕</button>
        </div>
      )}
      {files.map((f) => (
        <div className="chip" key={f.handle}>{f.name}
          <button onClick={() => drop(f.handle)} disabled={busy} aria-label={`Remove ${f.name}`}>✕</button>
        </div>
      ))}
      <div className="composer-row">
        <button onClick={attach} disabled={busy} title="Attach images" aria-label="Attach images">＋</button>
        <textarea
          id="composer-input" rows={Math.min(6, text.split("\n").length)} value={text} readOnly={busy}
          placeholder={`Message #${channel.name}`}
          onChange={(e) => { nonce.current = null; setText(e.target.value); }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); }
          }}
        />
        <button className="primary" onClick={send} disabled={!canSend}>{busy ? "Sending…" : "Send"}</button>
      </div>
      {length > 1800 && <div className={`small ${length > 2000 ? "error" : "muted"}`}>{length} / 2000</div>}
    </div>
  );
}
