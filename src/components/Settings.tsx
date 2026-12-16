import { useEffect, useState } from "react";
import { api, errorText, type Account, type Settings as S, type User } from "../api";
import { displayName } from "./Avatar";

type Props = {
  settings: S; bot: User; version: string;
  onSaved: (s: S) => void; onClose: () => void; onDisconnect: () => void;
};

const MANAGE_GUILD = 1n << 5n;
// View Channel, Send Messages, Embed Links, Attach Files, Read Message History.
const INVITE_PERMISSIONS = "117760";

export function Settings({ settings, bot, version, onSaved, onClose, onDisconnect }: Props) {
  const [draft, setDraft] = useState(settings);
  const [port, setPort] = useState(String(settings.redirect_port));
  const [account, setAccount] = useState<Account | null>(null);
  const [busy, setBusy] = useState<string | null>("Checking Discord sign-in…");
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);

  useEffect(() => {
    api.oauthAccount().then(setAccount, (e) => setError(errorText(e))).finally(() => setBusy(null));
  }, []);

  async function save(): Promise<boolean> {
    setError(null);
    setNote(null);
    const n = Number(port);
    if (!Number.isInteger(n) || n < 1024 || n > 65535) { setError("Redirect port must be between 1024 and 65535."); return false; }
    const next = { ...draft, client_id: draft.client_id.trim(), redirect_port: n };
    try {
      await api.saveSettings(next);
      if (next.message_content_intent !== settings.message_content_intent) await api.reconnectGateway();
      onSaved(next);
      setNote("Settings saved.");
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    }
  }

  async function login() {
    if (!(await save())) return;
    setNote(null);
    setBusy("Waiting for authorization in your browser…");
    try { setAccount(await api.oauthLogin()); }
    catch (e) { setError(errorText(e)); }
    finally { setBusy(null); }
  }

  async function logout() {
    setError(null);
    try { setNote(await api.oauthLogout()); setAccount(null); }
    catch (e) { setError(errorText(e)); }
  }

  function invite(guildId: string) {
    const q = new URLSearchParams({ client_id: draft.client_id, scope: "bot", permissions: INVITE_PERMISSIONS, guild_id: guildId });
    api.openExternal(`https://discord.com/oauth2/authorize?${q}`).catch((e) => setError(errorText(e)));
  }

  const toggle = (key: "message_content_intent" | "desktop_notifications" | "notify_all_messages" | "load_images", label: string, help: string) => (
    <label className="toggle">
      <input type="checkbox" checked={draft[key]} onChange={(e) => setDraft({ ...draft, [key]: e.target.checked })} />
      <span>{label}<small className="muted">{help}</small></span>
    </label>
  );

  return (
    <div className="modal-back" onClick={onClose}>
      <div className="panel modal settings" role="dialog" aria-label="Settings" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head"><h2>Settings</h2><button onClick={onClose} aria-label="Close settings">✕</button></div>

        <h3>Bot account</h3>
        <p>Connected as <b>{displayName(bot)}</b> <span className="muted">({bot.id})</span></p>
        {confirming
          ? <div className="row"><span>Remove the saved token from this computer?</span><button className="danger" onClick={onDisconnect}>Disconnect</button><button onClick={() => setConfirming(false)}>Keep</button></div>
          : <div><button className="danger" onClick={() => setConfirming(true)}>Disconnect bot</button></div>}

        <h3>Preferences</h3>
        {toggle("message_content_intent", "Message Content intent", "Required to read other people's message text in real time. Must also be enabled in the Developer Portal.")}
        {toggle("desktop_notifications", "Desktop notifications", "Show a system notification for new mentions.")}
        {toggle("notify_all_messages", "Notify for every message", "Not only messages that mention the bot.")}
        {toggle("load_images", "Load images and avatars", "Turn off to save memory and bandwidth.")}

        <h3>Discord sign-in (OAuth2)</h3>
        <p className="muted small">Optional. Lists the servers on your personal account so you can add your bot to them. Requires Public Client enabled and the redirect URI <code>http://127.0.0.1:{port}/callback</code> registered for your application.</p>
        <label>Application ID<input value={draft.client_id} inputMode="numeric" onChange={(e) => setDraft({ ...draft, client_id: e.target.value })} /></label>
        <label>Redirect port<input value={port} inputMode="numeric" onChange={(e) => setPort(e.target.value)} /></label>
        {busy ? (
          <div className="row"><span className="muted">{busy}</span>{busy.startsWith("Waiting") && <button onClick={() => api.oauthCancel()}>Cancel</button>}</div>
        ) : account ? (
          <>
            <div className="row"><span>Signed in as <b>{displayName(account.user)}</b></span><button onClick={logout}>Sign out</button></div>
            <ul className="guild-list">
              {account.guilds.map((g) => {
                const can = g.owner || (BigInt(g.permissions || "0") & (MANAGE_GUILD | 8n)) !== 0n;
                return (
                  <li key={g.id}><span>{g.name}</span>
                    {can ? <button onClick={() => invite(g.id)} disabled={!draft.client_id}>Add bot</button>
                         : <span className="muted small">Needs Manage Server</span>}
                  </li>
                );
              })}
            </ul>
          </>
        ) : (
          <div><button onClick={login} disabled={!draft.client_id.trim()}>Sign in with Discord</button></div>
        )}

        <h3>Keyboard shortcuts</h3>
        <dl className="shortcuts">
          <dt><kbd>Ctrl K</kbd></dt><dd>Jump to a server or channel</dd>
          <dt><kbd>Ctrl F</kbd></dt><dd>Search loaded messages</dd>
          <dt><kbd>Alt ↑ / Alt ↓</kbd></dt><dd>Previous / next channel</dd>
          <dt><kbd>Ctrl Shift M</kbd></dt><dd>Show or hide members</dd>
          <dt><kbd>Ctrl ,</kbd></dt><dd>Settings</dd>
          <dt><kbd>Esc</kbd></dt><dd>Close dialogs and search</dd>
        </dl>

        {error && <div className="error" role="alert">{error}</div>}
        {note && <div className="ok" role="status">{note}</div>}
        <div className="modal-foot"><span className="muted small">OpenPhoenix {version}</span><button className="primary" onClick={save}>Save</button></div>
      </div>
    </div>
  );
}
