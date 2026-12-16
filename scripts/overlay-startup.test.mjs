import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (relative) => fs.readFileSync(path.join(repoRoot, relative), "utf8");

test("all Tauri windows defer creation until setup after AppState is managed", () => {
  const config = JSON.parse(read("src-tauri/tauri.conf.json"));
  const windows = config.app.windows;
  assert.deepEqual(
    windows.map((window) => window.label),
    ["main", "overlay", "quick-panel"],
  );
  for (const window of windows) {
    assert.equal(
      window.create,
      false,
      `window ${window.label} must have create=false so its webview cannot call commands before AppState is managed`,
    );
  }
});

test("setup registers AppState and window managers before creating dependent webviews", () => {
  const source = read("src-tauri/src/lib.rs");
  const setupStart = source.indexOf(".setup(|app| {");
  const setupEnd = source.indexOf(".on_window_event(", setupStart);
  assert.ok(setupStart >= 0 && setupEnd > setupStart, "setup block should exist");
  const setup = source.slice(setupStart, setupEnd);
  const indexOf = (needle) => {
    const index = setup.indexOf(needle);
    assert.ok(index >= 0, `expected setup to contain ${needle}`);
    return index;
  };

  const manageState = indexOf("app.manage(state);");
  const createOverlay = indexOf("create_configured_window(app, OVERLAY_LABEL)?;");
  const manageOverlay = indexOf("app.manage(overlay);");
  const createQuick = indexOf("create_configured_window(app, QUICK_PANEL_LABEL)?;");
  const manageQuick = indexOf("app.manage(quick_panel);");
  const createMain = indexOf("create_configured_window(app, MAIN_LABEL)?;");
  const manageShortcuts = indexOf("app.manage(shortcuts);");

  assert.ok(manageState < createOverlay, "AppState must be managed before overlay window creation");
  assert.ok(createOverlay < manageOverlay, "overlay window must exist before OverlayManager::new");
  assert.ok(manageOverlay < createQuick, "OverlayManager must be managed before Quick Panel creation");
  assert.ok(createQuick < manageQuick, "Quick Panel window must exist before QuickPanelManager::new");
  assert.ok(manageQuick < createMain, "QuickPanelManager must be managed before main window creation");
  assert.ok(manageOverlay < createMain, "OverlayManager must be managed before main window creation");
  assert.ok(manageShortcuts < createMain, "shortcut manager should be managed before main window creation");
});

test("overlay initialization supports retry and explicit readiness/visibility recovery", () => {
  const overlay = read("src/overlay/OverlayApp.tsx");
  assert.match(overlay, /const loadSettings = useCallback\(async \(\) =>/);
  assert.match(overlay, /"overlay-state"/);
  assert.match(overlay, /next\.visible && !settingsRef\.current/);
  assert.match(overlay, /t\("common\.retry"\)/);
  assert.match(overlay, /console\.error\("\[voxen\] overlay settings initialization failed:", cause\)/);
});

test("AppStore no longer relies on a timeout retry for unmanaged state", () => {
  const store = read("src/stores/AppStore.tsx");
  assert.doesNotMatch(store, /state not managed|not managed/i);
  assert.doesNotMatch(store, /window\.setTimeout\(resolve, 200\)/);
});
