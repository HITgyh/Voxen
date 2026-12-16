import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  normalizeVersionInput,
  parseReleaseTag,
  readVersions,
  setVersion,
  verifyVersions,
} from "./version-sync.mjs";

test("accepts stable release tags", () => {
  for (const tag of ["v0.1.0", "v0.2.0", "v1.0.0", "v1.0.1"]) {
    const parsed = parseReleaseTag(tag);
    assert.equal(parsed.tag, tag);
    assert.equal(parsed.version, tag.slice(1));
    assert.equal(parsed.prerelease, false);
  }
});

test("accepts supported prerelease tags", () => {
  const beta = parseReleaseTag("v0.1.0-beta.1");
  assert.equal(beta.version, "0.1.0-beta.1");
  assert.equal(beta.prerelease, true);
  assert.equal(beta.prereleaseChannel, "beta");
  assert.equal(beta.prereleaseNumber, 1);

  const rc = parseReleaseTag("v0.1.0-rc.1");
  assert.equal(rc.version, "0.1.0-rc.1");
  assert.equal(rc.prerelease, true);
  assert.equal(rc.prereleaseChannel, "rc");
});

test("rejects malformed release tags", () => {
  const malformed = [
    "",
    "0.1.0",
    "v1",
    "v1.0",
    "v1.0.0.0",
    "v01.0.0",
    "v1.0.0-beta",
    "v1.0.0-beta.0",
    "v1.0.0-alpha.01",
    "v1.0.0-dev.1",
    "release-v1.0.0",
    "v1.0.0-rc.1+build.2",
  ];
  for (const tag of malformed) {
    assert.throws(() => parseReleaseTag(tag), /Malformed release tag/, `expected reject: ${tag}`);
  }
});

test("normalizes version input with or without leading v", () => {
  assert.equal(normalizeVersionInput("0.2.0").tag, "v0.2.0");
  assert.equal(normalizeVersionInput("v0.2.0-rc.1").version, "0.2.0-rc.1");
  assert.throws(() => normalizeVersionInput("vbad"), /Malformed release tag/);
});

test("repository manifests are version-synchronized", () => {
  const versions = readVersions();
  assert.match(versions.packageJson, /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)/);
  const checked = verifyVersions(versions.packageJson);
  assert.equal(checked.packageLock, versions.packageJson);
  assert.equal(checked.cargoToml, versions.packageJson);
  assert.equal(checked.tauriConfig, versions.packageJson);
  assert.equal(checked.cargoLock, versions.packageJson);
});

test("setVersion synchronizes all manifests in a workspace", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "voxen-version-sync-"));
  try {
    fs.mkdirSync(path.join(root, "src-tauri"), { recursive: true });
    fs.writeFileSync(
      path.join(root, "package.json"),
      JSON.stringify({ name: "voxen", version: "0.1.0" }, null, 2) + "\n",
    );
    fs.writeFileSync(
      path.join(root, "package-lock.json"),
      JSON.stringify(
        { name: "voxen", version: "0.1.0", lockfileVersion: 3, packages: { "": { name: "voxen", version: "0.1.0" } } },
        null,
        2,
      ) + "\n",
    );
    fs.writeFileSync(
      path.join(root, "src-tauri", "tauri.conf.json"),
      JSON.stringify({ productName: "Voxen", version: "0.1.0" }, null, 2) + "\n",
    );
    fs.writeFileSync(
      path.join(root, "src-tauri", "Cargo.toml"),
      '[package]\nname = "voxen"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\nserde = "1"\n',
    );
    fs.writeFileSync(
      path.join(root, "src-tauri", "Cargo.lock"),
      'version = 4\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n\n[[package]]\nname = "voxen"\nversion = "0.1.0"\n',
    );
    const versions = setVersion("0.2.0-beta.1", root);
    assert.deepEqual(versions, {
      packageJson: "0.2.0-beta.1",
      packageLock: "0.2.0-beta.1",
      tauriConfig: "0.2.0-beta.1",
      cargoToml: "0.2.0-beta.1",
      cargoLock: "0.2.0-beta.1",
    });
    const cargoLock = fs.readFileSync(path.join(root, "src-tauri", "Cargo.lock"), "utf8");
    assert.match(cargoLock, /name = "serde"\nversion = "1\.0\.0"/);
    assert.match(cargoLock, /name = "voxen"\nversion = "0\.2\.0-beta\.1"/);
    assert.throws(() => verifyVersions("0.2.0", root), /Version mismatch/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
