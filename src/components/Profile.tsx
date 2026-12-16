import { useEffect, useState } from "react";
import { api, errorText, type Member, type Role, type User } from "../api";
import { Avatar, displayName } from "./Avatar";

type Props = { user: User; member: Member | null; guildId: string; images: boolean; onClose: () => void };

export function Profile({ user, member, guildId, images, onClose }: Props) {
  const [fresh, setFresh] = useState(user);
  const [roles, setRoles] = useState<Role[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    const fail = (e: unknown) => { if (live) setError(errorText(e)); };
    api.userProfile(user.id).then((u) => { if (live) setFresh(u); }, fail);
    if (member?.roles.length)
      api.roles(guildId).then((all) => {
        if (live) setRoles(all.filter((r) => member.roles.includes(r.id)).sort((a, b) => b.position - a.position));
      }, fail);
    return () => { live = false; };
  }, [user.id, member, guildId]);

  const created = new Date(Number((BigInt(user.id) >> 22n) + 1420070400000n));
  return (
    <div className="modal-back" onClick={onClose}>
      <div className="panel modal profile" role="dialog" aria-label="User profile" onClick={(e) => e.stopPropagation()}>
        <Avatar user={fresh} size={72} images={images} />
        <h2>{member?.nick || displayName(fresh)}</h2>
        <div className="muted">@{fresh.username} {fresh.bot && <span className="badge">BOT</span>}</div>
        <dl>
          <dt>User ID</dt><dd>{user.id}</dd>
          <dt>Account created</dt><dd>{created.toLocaleDateString()}</dd>
          {member?.joined_at && <><dt>Joined server</dt><dd>{new Date(member.joined_at).toLocaleDateString()}</dd></>}
        </dl>
        {roles.length > 0 && <div className="roles">{roles.map((r) => (
          <span key={r.id} className="role" style={r.color ? { borderColor: `#${r.color.toString(16).padStart(6, "0")}` } : undefined}>{r.name}</span>
        ))}</div>}
        {error && <div className="error" role="alert">{error}</div>}
        <button onClick={onClose}>Close</button>
      </div>
    </div>
  );
}
