import { useState } from "react";
import { api, errorText, type User } from "../api";

export function Connect({ onConnected, initialError }: { onConnected: (u: User) => void; initialError: string | null }) {
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(initialError);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onConnected(await api.connectBot(token));
    } catch (err) {
      setError(errorText(err));
      setBusy(false);
    }
  }

  return (
    <div className="connect">
      <form className="panel connect-card" onSubmit={submit}>
        <img src="/icon.svg" alt="" width={64} height={64} />
        <h1>OpenPhoenix</h1>
        <p className="muted">
          Discord only lets third-party apps read and send server messages as a <b>bot account</b>.
          Enter the token of a bot you own. It is stored in your system credential store.
        </p>
        <label>
          Bot token
          <input type="password" value={token} onChange={(e) => setToken(e.target.value)} autoComplete="off" autoFocus spellCheck={false} />
        </label>
        {error && <div className="error" role="alert">{error}</div>}
        <button className="primary" disabled={busy || !token.trim()}>{busy ? "Connecting…" : "Connect"}</button>
        <button type="button" className="link" onClick={() => api.openExternal("https://discord.com/developers/applications").catch((x) => setError(errorText(x)))}>
          Open the Discord Developer Portal
        </button>
        <p className="muted small">Never enter a user-account token. OpenPhoenix does not support self-bots.</p>
      </form>
    </div>
  );
}
