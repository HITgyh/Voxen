import { parseReleaseTag } from "./version-sync.mjs";

export function editionConfig({ version, app }, lite, build) {
  const preview = parseReleaseTag("v" + version).prerelease;
  // All beta/RC revisions upgrade the same preview installation.
  const productName = "Voxen" + (lite ? " Lite" : "") + (preview ? " Beta" : "");
  const identifier = "com.voxen." + (lite ? "lite" : "desktop") + (preview ? ".beta" : "");
  const windows = app.windows.map(window => ({
    ...window,
    title: window.title.replace(/^Voxen/, productName),
    ...(lite && window.label === "main" ? { width: 400, height: 480, minWidth: 350, minHeight: 410 } : {}),
  }));
  const config = { identifier, productName, app: { windows } };
  if (build && (lite || preview)) config.mainBinaryName = productName.toLowerCase().replaceAll(" ", "-");
  return config;
}
