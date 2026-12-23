import { editionConfig } from "./edition.mjs";
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = file => readFileSync(new URL("../" + file, import.meta.url), "utf8");

test("Windows CI builds both executables without creating installers", () => {
  const ci = read(".github/workflows/ci-windows.yml");
  assert.match(ci, /lite\.mjs build --no-bundle/);
  assert.ok(ci.includes("src-tauri/target/release/voxen${{ env.SHORT_SUFFIX }}.exe"));
  assert.ok(ci.includes("src-tauri/target/lite/release/voxen-lite${{ env.SHORT_SUFFIX }}.exe"));
});

test("the tagged release checks both editions before publishing one draft", () => {
  const build = read("scripts/windows-installer/build.ps1");
  const release = read(".github/workflows/release.yml");
  assert.match(build, /-OnlineOpenMP -OutputDir[\s\S]*lite\.mjs build[\s\S]*-OnlineOpenMP -Lite/);
  for (const edition of ["Voxen", "Voxen-Lite"]) {
    assert.ok(release.includes("Name = '" + edition + "'"));
  }
  const steps = ["$checksums.Count -ne 2", "$checksums -cnotcontains", "Installation failed",
    "Create draft", "$assets.Count -ne 3", "Draft hash mismatch", "--draft=false", "Public hash mismatch"];
  let last = -1;
  for (const step of steps) {
    const index = release.indexOf(step);
    assert.ok(index > last, step);
    last = index;
  }
});

test("each edition has a unique install identity; preview updates reuse their own identity", () => {
  const base = JSON.parse(read("src-tauri/tauri.conf.json"));
  for (const [lite, version, product, identifier] of [
    [false, "0.4.1", "Voxen", "com.voxen.desktop"],
    [true, "0.4.1", "Voxen Lite", "com.voxen.lite"],
    [false, "0.5.0-beta.1", "Voxen Beta", "com.voxen.desktop.beta"],
    [true, "0.5.0-beta.1", "Voxen Lite Beta", "com.voxen.lite.beta"],
  ]) {
    const config = editionConfig({ ...base, version }, lite, true);
    assert.equal(config.identifier, identifier);
    assert.equal(config.productName, product);
    assert.equal(config.mainBinaryName ?? "voxen", product.toLowerCase().replaceAll(" ", "-"));
    assert.equal(config.app.windows.find(w => w.label === "main").title, product);
    assert.equal(editionConfig({ ...base, version }, lite, false).identifier, identifier);
    for (const next of version.includes("-") ? ["0.5.0-beta.2", "0.5.0-rc.1"] : ["0.5.0"]) {
      assert.deepEqual(editionConfig({ ...base, version: next }, lite, true), config);
    }
  }
});
