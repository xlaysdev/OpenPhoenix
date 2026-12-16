import { useState } from "react";
import type { User } from "../api";

function Img({ src, label, size, className }: { src: string | null; label: string; size: number; className: string }) {
  const [failed, setFailed] = useState<string | null>(null);
  const style = { width: size, height: size };
  if (!src || failed === src)
    return <span className={`avatar fallback ${className}`} style={style} aria-hidden>{[...label][0]?.toUpperCase() ?? "?"}</span>;
  return <img className={`avatar ${className}`} style={style} src={src} alt="" loading="lazy" decoding="async" onError={() => setFailed(src)} />;
}

export function Avatar({ user, size = 36, images }: { user: User; size?: number; images: boolean }) {
  const src = images && user.avatar ? `https://cdn.discordapp.com/avatars/${user.id}/${user.avatar}.webp?size=64` : null;
  return <Img src={src} label={displayName(user)} size={size} className="round" />;
}

export function GuildIcon({ id, name, icon, images }: { id: string; name: string; icon: string | null; images: boolean }) {
  const src = images && icon ? `https://cdn.discordapp.com/icons/${id}/${icon}.webp?size=96` : null;
  return <Img src={src} label={name} size={44} className="guild-icon" />;
}

export const displayName = (u: User) => u.global_name || u.username;
