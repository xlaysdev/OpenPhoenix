import { invoke } from "@tauri-apps/api/core";

export type User = { id: string; username: string; global_name: string | null; avatar: string | null; bot: boolean };
export type Guild = { id: string; name: string; icon: string | null; owner: boolean; permissions: string | null };
export type Channel = { id: string; type: number; name: string | null; topic: string | null; parent_id: string | null; position: number };
export type Attachment = { id: string; filename: string; url: string; proxy_url: string | null; size: number; content_type: string | null; width: number | null; height: number | null };
export type Embed = { title: string | null; description: string | null; url: string | null };
export type Message = {
  id: string; channel_id: string; guild_id: string | null; author: User; content: string;
  timestamp: string; edited_timestamp: string | null; type: number;
  attachments: Attachment[]; embeds: Embed[]; mentions: User[]; mention_everyone: boolean;
  referenced_message: Message | null;
};
export type Member = { user: User; nick: string | null; roles: string[]; joined_at: string | null };
export type Role = { id: string; name: string; color: number; position: number };
export type Settings = {
  client_id: string; redirect_port: number; message_content_intent: boolean;
  desktop_notifications: boolean; notify_all_messages: boolean; load_images: boolean;
};
export type Account = { user: User; guilds: Guild[] };
export type Picked = { handle: number; name: string };
export type GatewayState = "connecting" | "connected" | "reconnecting" | "failed" | "disconnected";
export type GatewayEvent =
  | { type: "status"; state: GatewayState; detail: string | null }
  | { type: "message_create" | "message_update"; message: Message }
  | { type: "message_delete"; channel_id: string; ids: string[] }
  | { type: "guilds_changed" }
  | { type: "channels_changed"; guild_id: string }
  | { type: "resync" };

export const api = {
  bootstrap: () => invoke<{ settings: Settings; has_bot_token: boolean; version: string }>("bootstrap"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  connectBot: (token: string) => invoke<User>("connect_bot", { token }),
  resumeBot: () => invoke<User>("resume_bot"),
  disconnectBot: () => invoke<void>("disconnect_bot"),
  reconnectGateway: () => invoke<void>("reconnect_gateway"),
  gatewayStatus: () => invoke<Extract<GatewayEvent, { type: "status" }> | null>("gateway_status"),
  guilds: () => invoke<Guild[]>("guilds"),
  channels: (guildId: string) => invoke<Channel[]>("channels", { guildId }),
  messages: (channelId: string, before?: string) => invoke<Message[]>("messages", { channelId, before: before ?? null }),
  members: (guildId: string, after?: string) => invoke<Member[]>("members", { guildId, after: after ?? null }),
  roles: (guildId: string) => invoke<Role[]>("roles", { guildId }),
  userProfile: (userId: string) => invoke<User>("user_profile", { userId }),
  pickImages: () => invoke<Picked[]>("pick_images"),
  discardImages: (handles: number[]) => invoke<void>("discard_images", { handles }),
  sendMessage: (channelId: string, content: string, replyTo: string | null, handles: number[], nonce: string) =>
    invoke<Message>("send_message", { channelId, content, replyTo, handles, nonce }),
  oauthLogin: () => invoke<Account>("oauth_login"),
  oauthCancel: () => invoke<void>("oauth_cancel"),
  oauthLogout: () => invoke<string | null>("oauth_logout"),
  oauthAccount: () => invoke<Account | null>("oauth_account"),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
};

export function errorText(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
