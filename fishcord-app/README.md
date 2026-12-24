# fishcord-app

Desktop client: **Tauri 2** (Rust shell + system webview) running a **React 19 + TypeScript** app, built with
**Bun + Vite + Tailwind 4**, components in the **shadcn/ui style on Radix primitives**.
There is no frontend server. `tauri build` bakes the React app into the executable.

What's done: log in, register (with the invite token), saved login in the OS credential vault, the live
WebSocket gateway (connect, heartbeat, reconnect, events), presence, theming (light/dark/custom CSS files).
What's a placeholder: `features/shell/AppShell.tsx`, which is where servers, channels and messages go next.

## Run it

You need [Bun](https://bun.sh). For the desktop app also Rust (`rustup`) and, on Windows, the
"Desktop development with C++" build tools. WebView2 is already part of Windows 11.

```
bun install
bun run dev            # in a browser tab at http://localhost:1420: fastest for UI work
bun run tauri dev      # the real desktop app (first build compiles Rust: a few minutes)
bun run tauri build    # an installer in src-tauri/target/release/bundle/
bun run test           # 32 tests
bun run typecheck
```

The server address defaults to `http://127.0.0.1:8000` (`VITE_API_BASE` in `.env`) and can be changed on the
login screen. The gateway is expected at `<server>/api/v1/gateway`. Your backend's CORS list must include
`http://tauri.localhost` (the desktop app's origin on Windows) and `http://localhost:1420` (dev).
Browser dev mode keeps the token in localStorage; the desktop app uses the OS vault.

## How the code is organized (read in this order)

```
src/main.tsx            starts React
src/App.tsx             picks a screen: loading / can't reach server / login / the app
src/features/auth/      login + register forms        src/features/shell/   the main window (placeholder)
src/stores/             app state (zustand): session.ts = who's logged in, settings.ts = saved preferences
src/api/                talking HTTP: client.ts is the generic part, auth.ts the endpoints, types.ts the DTOs
src/gateway/            the WebSocket: client.ts = connection logic (no React), store.ts = feeds it into state
src/platform/           everything that differs per OS (see below)
src/themes/             applying themes          src/components/ui/   button, input, ... (shadcn style)
src-tauri/              the Rust side: credential vault commands + plugin setup + window/security config
```

**React in four sentences.** A component is a function that returns UI. State that belongs to one component
lives in `useState`. State shared across the app lives in a *store* (`src/stores`), and a component reads it with
`useSession((s) => s.user)`: it re-renders when that value changes. Anything that isn't UI (HTTP, the socket)
lives outside components and writes into a store.

**Adding a feature, the pattern:** add the DTO type to `api/types.ts`, an endpoint function in `api/`, a store
that holds the data and listens for the gateway events that change it (`gateway/events.ts` lists them all),
then components that read the store. Put a `data-part="..."` on the main regions so themes can reach them.

## Cross-platform

Anything OS-specific sits behind `Platform` (`src/platform/types.ts`): settings file, secret storage, the themes
folder. UI code never imports Tauri directly. For Linux/macOS the same code runs, and the Rust side already picks
the right credential-vault backend per OS. Android later means: `tauri android init`, an Android Keystore
implementation in `src-tauri/src/lib.rs` (the stub is there), a responsive layout, and push notifications.

## What has been tested

Type-check clean, 32 automated tests (gateway reconnect/heartbeat logic against a fake socket, the API client,
and the whole login -> gateway -> logout flow of the real React app against a fake backend), the production build,
and `cargo check` of `src-tauri`. **Not yet done:** opening the window (nobody has looked at the UI yet), running
against your real backend, and the Windows credential-vault commands at runtime.
