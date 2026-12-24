# Theming

Themes are plain CSS files. The app ships a light and a dark theme; anyone can add more.

## Installing a theme

Settings -> **Open themes folder**, drop a `.css` file in, click **Reload**, tick the box.
(Windows: `%APPDATA%\com.fishcord.app\themes`.) Ticked themes are applied in the order they were
enabled, after the app's own CSS, so they win. Try `examples/themes/sand.css`.

A theme can start with a comment so it shows up nicely in the list:

```css
/*
 * @name My Theme
 * @author me
 * @description what it looks like
 */
```

## Two ways to restyle

**1. Change the tokens** (easy, and survives app updates). Every color, the corner radius and the fonts
come from these variables. Override them on `:root`:

| token | what it colors |
|---|---|
| `--background` / `--foreground` | the page and its text |
| `--card` / `--card-foreground` | sidebars, panels, the login card |
| `--muted` / `--muted-foreground` | quiet backgrounds, secondary text |
| `--border`, `--input` | lines; input outlines |
| `--ring` | the focus outline |
| `--primary` / `--primary-foreground` | main buttons and accents |
| `--destructive` / `--destructive-foreground` | errors, dangerous buttons |
| `--success` | the "connected" dot |
| `--radius` | corner roundness (`0px` = square) |
| `--font-sans`, `--font-mono` | typefaces |

The dark theme is the same tokens under `[data-theme="dark"]`. To give your theme a dark variant, write a
second block with that selector. The app sets `<html data-theme="light|dark">` from the Appearance setting.

**2. Target the `data-part` hooks** (full control). Regions of the UI carry a stable `data-part="..."`
attribute. Style those and never the generated Tailwind class names, which change whenever the app does.

| region | `data-part` |
|---|---|
| login screen, card, title, tabs, forms | `auth-screen` `auth-card` `auth-title` `auth-tabs` `login-form` `register-form` `server-field` |
| form pieces | `field` `label` `input` `button` `form-error` `tabs-list` `tabs-trigger` `tabs-content` |
| main window | `app-shell` `sidebar` `server-list` `server-item` `main` `status-bar` `connection-badge` |
| settings | `settings-panel` `theme-list` |
| other screens | `splash` `unreachable` |

`connection-badge` also has `data-status="ready|connecting|reconnecting|..."`.
New features add hooks with the same convention; **renaming a hook is a breaking change for every theme**,
so it gets a line in the changelog.

## Safety notes

* CSS can't run code, so a theme can't read your token or call the API.
* It *can* load images and fonts with `url(...)`, which tells that website your IP, and it can rearrange the
  UI in misleading ways. Only install themes from people you trust.
* The window's content-security policy allows inline `<style>` (that is how themes are injected).
