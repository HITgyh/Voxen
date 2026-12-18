import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

const command = process.argv[2];
if (!["dev", "build"].includes(command)) throw Error("Expected dev or build");
const { app } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const windows = app.windows.map(window => window.label === "main" ? {
  ...window, title: "Voxen Lite",
  width: 400, height: 480, minWidth: 350, minHeight: 410,
} : window);
const config = { identifier: "com.voxen.lite", productName: "Voxen Lite", app: { windows } };
const ciBuild = command === "build" && process.argv.includes("--no-bundle");
if (command === "build") config.mainBinaryName = "voxen-lite";
if (command === "build" && !ciBuild) {
  const { bundle } = JSON.parse(readFileSync("scripts/windows-installer/bundle.json", "utf8"));
  // Tauri merges JSON patches. Drop the development directory including Intel OpenMP.
  const resources = { "resources/translation/": null };
  for (const name of ["ctranslate2.dll", "voxen_translation_bridge.dll", "absl_LICENSE.txt",
    "CTRANSLATE2_LICENSE.txt", "darts_clone_LICENSE.txt", "protobuf-lite_LICENSE.txt",
    "SENTENCEPIECE_LICENSE.txt", "THIRD_PARTY_NOTICES.md"]) {
    resources["resources/translation/" + name] = "translation/" + name;
  }
  resources["../scripts/windows-installer/Install-OpenMP.ps1"] = "translation/Install-OpenMP.ps1";
  resources["../scripts/windows-installer/Intel-notice.txt"] = "translation/INTEL_OPENMP_NOTICE.txt";
  resources["../scripts/windows-installer/translation-readme.md"] = "translation/README.md";
  bundle.windows.nsis.compression = "zlib";
  config.bundle = { ...bundle, resources };
}
const cli = createRequire(import.meta.url).resolve("@tauri-apps/cli/tauri.js");
const result = spawnSync(process.execPath, [cli, command, "--config", JSON.stringify(config), ...(ciBuild ? ["--no-bundle"] : [])], {
  stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: process.env.VOXEN_LITE_TARGET_DIR || process.cwd() + "/src-tauri/target/lite" },
});
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
