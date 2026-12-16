// Friendly application names for everyday selectors (Live Transcript / Quick Panel).
// Technical identity (PID, executable path, session/process scope) stays in Dashboard diagnostics.

const FRIENDLY_NAMES: Record<string, string> = {
  chrome: "Google Chrome",
  "google chrome": "Google Chrome",
  msedge: "Microsoft Edge",
  "microsoft edge": "Microsoft Edge",
  edge: "Microsoft Edge",
  firefox: "Mozilla Firefox",
  "mozilla firefox": "Mozilla Firefox",
  vlc: "VLC Media Player",
  "vlc media player": "VLC Media Player",
  spotify: "Spotify",
  opera: "Opera",
  "opera gx": "Opera GX",
  brave: "Brave",
  code: "Visual Studio Code",
  "visual studio code": "Visual Studio Code",
  spotifywebhelper: "Spotify",
  powershell: "PowerShell",
  pwsh: "PowerShell",
  windowsterminal: "Windows Terminal",
  "windows terminal": "Windows Terminal",
  cmd: "Command Prompt",
  explorer: "File Explorer",
  "file explorer": "File Explorer",
  notepad: "Notepad",
  teams: "Microsoft Teams",
  "ms-teams": "Microsoft Teams",
  "microsoft teams": "Microsoft Teams",
  discord: "Discord",
  slack: "Slack",
  zoom: "Zoom",
  steam: "Steam",
  music: "Music",
  "apple music": "Apple Music",
  itunes: "iTunes",
  wmplayer: "Windows Media Player",
  "windows media player": "Windows Media Player",
  foobar2000: "foobar2000",
  obs64: "OBS Studio",
  obs: "OBS Studio",
};

function normaliseKey(value: string): string {
  return value
    .trim()
    .toLowerCase()
    .replace(/\.exe$/i, "")
    .replace(/\s+/g, " ");
}

export function friendlyApplicationName(
  source: { displayName?: string | null; processName?: string | null } | string | null | undefined,
): string {
  if (!source) return "";
  const display = typeof source === "string" ? source : (source.displayName ?? source.processName ?? "");
  const processName = typeof source === "string" ? source : (source.processName ?? "");
  for (const candidate of [display, processName]) {
    const key = normaliseKey(candidate);
    if (!key) continue;
    if (FRIENDLY_NAMES[key]) return FRIENDLY_NAMES[key];
  }
  const trimmed = display.trim();
  if (!trimmed) return "";
  return trimmed.charAt(0).toUpperCase() + trimmed.slice(1);
}
