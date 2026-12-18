import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = file => readFileSync(new URL("../" + file, import.meta.url), "utf8");

test("Windows CI builds both executables without creating installers", () => {
  const ci = read(".github/workflows/ci-windows.yml");
  assert.match(ci, /lite\.mjs build --no-bundle/);
  assert.ok(ci.includes("src-tauri/target/release/voxen.exe"));
  assert.ok(ci.includes("src-tauri/target/lite/release/voxen-lite.exe"));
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
