// Everything that differs between "running in Tauri" and "running in a plain browser" (or, later,
// on Android/Linux) goes behind these interfaces. UI code only ever talks to `Platform`.

export interface KeyValueStore {
  get<T>(key: string): Promise<T | undefined>;
  set<T>(key: string, value: T): Promise<void>;
  delete(key: string): Promise<void>;
}

/** Where the login token lives. Tauri: the OS credential vault. Web (dev only): localStorage. */
export interface SecretStore {
  get(account: string): Promise<string | null>;
  set(account: string, value: string): Promise<void>;
  delete(account: string): Promise<void>;
}

export interface UserTheme {
  /** the file name, e.g. "nier.css"; also the id stored in settings */
  id: string;
  name: string;
  author?: string;
  description?: string;
  css: string;
}

export interface ThemeFiles {
  /** false in a plain browser: there is no themes folder */
  supported: boolean;
  list(): Promise<UserTheme[]>;
  openFolder(): Promise<void>;
}

export interface Platform {
  kind: "tauri" | "web";
  settings: KeyValueStore;
  secrets: SecretStore;
  themeFiles: ThemeFiles;
  /** open a link in the user's real browser (never inside the app window) */
  openExternal(url: string): Promise<void>;
}
