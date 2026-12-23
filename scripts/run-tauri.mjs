import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

import { editionConfig } from "./edition.mjs";

export function runTauri(lite) {
  const [command, ...args] = process.argv.slice(2);
  const build = command === "build";
  const base = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  const config = editionConfig(base, lite, build);
  if (build && !args.includes("--no-bundle")) {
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
    config.bundle = { ...bundle, resources };
  }
  const cli = createRequire(import.meta.url).resolve("@tauri-apps/cli/tauri.js");
  if (build || command === "dev") args.push("--config", JSON.stringify(config));
  const result = spawnSync(process.execPath, [cli, command, ...args], {
    stdio: "inherit", env: !lite ? process.env : { ...process.env, CARGO_TARGET_DIR: process.env.VOXEN_LITE_TARGET_DIR || process.cwd() + "/src-tauri/target/lite" },
  });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}
