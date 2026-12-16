# OpenPhoenix

A lightweight desktop chat client for Discord **bot accounts**, built with Rust, Tauri 2, React and TypeScript. No Electron.

OpenPhoenix is an independent project and is not affiliated with or endorsed by Discord Inc.

## What it does

- Lists the servers your bot is in and their text, announcement and voice-chat channels
- Message history with a virtualized list and scroll-up pagination
- Real-time new, edited and deleted messages over the Discord Gateway, with heartbeat, resume and backoff
- Sending messages, replies, and PNG/JPEG/GIF/WebP attachments (10 files, 10 MiB total)
- Member list, user profiles with roles
- In-app and system notifications for mentions (optionally for all messages)
- Search within loaded messages, quick switcher for servers and channels
- Optional OAuth2 (PKCE) sign-in that lists your personal servers so you can add your bot to them

## Limitations

These come from what Discord's official API allows, or are not implemented.

| Capability | Status |
|---|---|
| Reading or sending as your personal user account | Not possible. User OAuth2 tokens cannot access server messages, and using a user token in a custom client (self-botting) violates Discord's Terms of Service. Everything is sent **as your bot**. |
| Friends list, personal DMs, group DMs | Not available to bots or to standard OAuth2 scopes. |
| Voice and video calls | Not implemented. Voice channels open as their text chat. |
| Online presence in the member list | Not implemented (needs the privileged Presence intent). |
| Full-history search | Not implemented. Search covers messages loaded in the current channel; use "Load older" to widen it. |
| Threads, forum channels, DMs with the bot | Not implemented. |
| Reactions, editing/deleting from the client, markdown rendering, custom emoji | Not implemented. |
| `@everyone`, `@here`, role pings | Deliberately disabled on outgoing messages. |

The client shows whatever the **bot** can see, which may be more than your own account can see in the same server. Protect the token accordingly.

## Installation (Windows 10/11, x64)

1. Open the repository's **Actions** tab and pick the latest successful **Build** run.
2. Download `OpenPhoenix-windows-x64-setup-exe` (NSIS) or `OpenPhoenix-windows-x64-msi`.
3. Unzip and run the installer. The builds are unsigned, so SmartScreen will ask for confirmation.

OpenPhoenix uses the Microsoft Edge WebView2 runtime. It ships with Windows 11 and most Windows 10 systems; the installer downloads it if it is missing.

## Setup

1. Create an application at <https://discord.com/developers/applications>.
2. **Bot** page: copy the token. Under *Privileged Gateway Intents*, enable **Message Content Intent** (message text) and **Server Members Intent** (member list).
3. Invite the bot to a server with the permissions View Channels, Send Messages, Embed Links, Attach Files and Read Message History.
4. Start OpenPhoenix and paste the bot token.

If you don't enable Message Content Intent, turn it off in OpenPhoenix settings too; otherwise Discord closes the Gateway connection with code 4014.

### Optional: OAuth2 sign-in

1. On the application's **OAuth2** page, enable **Public Client** and add the redirect `http://127.0.0.1:53134/callback`.
2. In OpenPhoenix, open **Settings**, enter the Application ID and click **Sign in with Discord**.

No client secret is used or stored. If you change the port in Settings, change the registered redirect to match.

## Configuration

| Data | Location |
|---|---|
| Bot token, OAuth2 tokens | Windows Credential Manager, service `dev.xlaysdev.openphoenix` |
| Application ID, port, preferences | `%APPDATA%\dev.xlaysdev.openphoenix\settings.json` |

| Setting | Default | Meaning |
|---|---|---|
| `client_id` | empty | Discord Application ID, only needed for OAuth2 |
| `redirect_port` | `53134` | Loopback port for the OAuth2 callback |
| `message_content_intent` | `true` | Request the privileged Message Content intent |
| `desktop_notifications` | `true` | Show system notifications |
| `notify_all_messages` | `false` | Notify for all messages, not only mentions |
| `load_images` | `true` | Load avatars, icons and image attachments |

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Jump to a server or channel |
| `Ctrl+F` | Search loaded messages |
| `Alt+Up` / `Alt+Down` | Previous / next channel |
| `Ctrl+Shift+M` | Show or hide members |
| `Ctrl+,` | Settings |
| `Enter` / `Shift+Enter` | Send / new line |
| `Esc` | Close dialog, search or reply |

## Building from source

Requires Node.js 22, stable Rust, and on Windows the Visual Studio C++ Build Tools.

```sh
npm ci
npm run tauri dev            # development
npm test                     # frontend tests
cargo test -p phoenix-core   # Rust tests (no WebView needed)
npm run tauri build          # release build + NSIS and MSI in target/release/bundle/
```

Windows is the supported target. The code also compiles on Linux (needs `libwebkit2gtk-4.1-dev`) for development; there the credential store is the kernel keyring, which does not survive a reboot.

## Architecture

```
crates/phoenix-core/   Discord logic, no UI or Tauri dependency
  rest.rs              REST client with per-route and global rate-limit handling
  gateway.rs           WebSocket session: identify, heartbeat, resume, backoff
  oauth.rs             Authorization code flow with PKCE and a loopback listener
  attachments.rs       Size limits and image content sniffing
  settings.rs          Validated, atomically saved preferences
src-tauri/             Thin desktop layer: commands, credential store, event bridge
src/                   React UI; lib/messages.ts holds the pure message-cache logic
public/                Static assets
```

Security properties:

- Stored tokens are never returned to the webview. All Discord API calls happen in Rust.
- The webview cannot read arbitrary files: attachments are picked in a native dialog and referenced by opaque handles.
- Message content is rendered as text, under a restrictive Content Security Policy. Only `https://` links can be opened externally.
- OAuth2 uses a random `state` and a fresh S256 code verifier per attempt, and listens on 127.0.0.1 only.

## Performance

The design choices aimed at low-end hardware are the system WebView instead of bundled Chromium, a virtualized message list and member list, lazy-loaded images, an 8-channel message cache, on-demand member loading, and the minimum Gateway intents. No RAM or startup figures are claimed here, because none have been measured on the target hardware.

## License

MIT
