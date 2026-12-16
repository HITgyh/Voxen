#!/usr/bin/env node
// Voxen version synchronization and release-tag validation.
//
// Single source of truth workflow:
//   package.json version is propagated to package-lock.json (root versions),
//   src-tauri/tauri.conf.json, src-tauri/Cargo.toml and the voxen entry in
//   src-tauri/Cargo.lock.
//
// Usage:
//   node scripts/version-sync.mjs check [vX.Y.Z[-alpha.N|-beta.N|-rc.N]]
//   node scripts/version-sync.mjs set <X.Y.Z[-alpha.N|-beta.N|-rc.N]>
//   node scripts/version-sync.mjs print

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

// Strict release tag format: vMAJOR.MINOR.PATCH with optional alpha/beta/rc.N.
const RELEASE_TAG_RE =
  /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.([1-9]\d*))?$/;

export function parseReleaseTag(tag) {
  if (typeof tag !== "string") {
    throw new Error("Release tag must be a string.");
  }
  const match = RELEASE_TAG_RE.exec(tag.trim());
  if (!match) {
    throw new Error(
      `Malformed release tag "${tag}". Expected vMAJOR.MINOR.PATCH or ` +
        `vMAJOR.MINOR.PATCH-(alpha|beta|rc).N (for example v0.1.0, v0.2.0, ` +
        `v1.0.1, v0.1.0-beta.1, v0.1.0-rc.1).`,
    );
  }
  const [, major, minor, patch, channel, prereleaseNumber] = match;
  const version = tag.trim().slice(1);
  return {
    tag: `v${version}`,
    version,
    prerelease: Boolean(channel),
    prereleaseChannel: channel ?? null,
    prereleaseNumber: prereleaseNumber ? Number(prereleaseNumber) : null,
  };
}

export function normalizeVersionInput(input) {
  if (typeof input !== "string" || !input.trim()) {
    throw new Error("Version is required (for example 0.2.0 or v0.2.0).");
  }
  const trimmed = input.trim();
  const tagLike = trimmed.startsWith("v") ? trimmed : `v${trimmed}`;
  return parseReleaseTag(tagLike);
}

function readJson(filePath) {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function writeJson(filePath, value) {
  fs.writeFileSync(filePath, `${JSON.stringify(value, null, 2)}\n`, "utf8");
}

function readCargoToml(rootDir) {
  const filePath = path.join(rootDir, "src-tauri", "Cargo.toml");
  const text = fs.readFileSync(filePath, "utf8");
  return { filePath, text };
}

function extractCargoTomlVersion(text) {
  const lines = text.split(/\r?\n/);
  let inPackage = false;
  for (const line of lines) {
    const section = /^\s*\[([^\]]+)\]\s*$/.exec(line);
    if (section) {
      inPackage = section[1].trim() === "package";
      continue;
    }
    if (!inPackage) continue;
    const versionLine = /^\s*version\s*=\s*"([^"]+)"\s*$/.exec(line);
    if (versionLine) return versionLine[1];
  }
  throw new Error("Could not find [package] version in src-tauri/Cargo.toml.");
}

function replaceCargoTomlVersion(text, version) {
  const lines = text.split(/\r?\n/);
  let inPackage = false;
  let replaced = false;
  for (let i = 0; i < lines.length; i += 1) {
    const section = /^\s*\[([^\]]+)\]\s*$/.exec(lines[i]);
    if (section) {
      inPackage = section[1].trim() === "package";
      continue;
    }
    if (!inPackage) continue;
    if (/^\s*version\s*=\s*"[^"]+"\s*$/.test(lines[i])) {
      lines[i] = `version = "${version}"`;
      replaced = true;
      break;
    }
  }
  if (!replaced) {
    throw new Error("Could not update [package] version in src-tauri/Cargo.toml.");
  }
  return lines.join("\n");
}

function readCargoLockVoxenVersion(rootDir) {
  const filePath = path.join(rootDir, "src-tauri", "Cargo.lock");
  const text = fs.readFileSync(filePath, "utf8");
  const blocks = text.split(/(?=^\[\[package\]\]\s*$)/m);
  const voxenBlock = blocks.find(
    (block) => /^\[\[package\]\]\s*$/m.test(block) && /^name = "voxen"\s*$/m.test(block),
  );
  if (!voxenBlock) {
    throw new Error("Could not find package `voxen` in src-tauri/Cargo.lock.");
  }
  const match = /^version = "([^"]+)"\s*$/m.exec(voxenBlock);
  if (!match) {
    throw new Error("Could not find version for package `voxen` in src-tauri/Cargo.lock.");
  }
  return { filePath, text, version: match[1] };
}

function replaceCargoLockVoxenVersion(text, version) {
  const blocks = text.split(/(?=^\[\[package\]\]\s*$)/m);
  let replaced = false;
  const next = blocks.map((block) => {
    if (replaced) return block;
    if (!/^\[\[package\]\]\s*$/m.test(block) || !/^name = "voxen"\s*$/m.test(block)) {
      return block;
    }
    replaced = true;
    return block.replace(/^version = "[^"]+"\s*$/m, `version = "${version}"`);
  });
  if (!replaced) {
    throw new Error("Could not update package `voxen` version in src-tauri/Cargo.lock.");
  }
  return next.join("");
}

export function readVersions(rootDir = REPO_ROOT) {
  const packageJsonPath = path.join(rootDir, "package.json");
  const packageLockPath = path.join(rootDir, "package-lock.json");
  const tauriConfigPath = path.join(rootDir, "src-tauri", "tauri.conf.json");
  const packageJson = readJson(packageJsonPath);
  const packageLock = readJson(packageLockPath);
  const tauriConfig = readJson(tauriConfigPath);
  const cargoToml = readCargoToml(rootDir);
  const cargoLock = readCargoLockVoxenVersion(rootDir);
  const packageLockRootVersion = packageLock.packages?.[""]?.version;
  if (packageLockRootVersion !== packageLock.version) {
    throw new Error(
      `package-lock.json root versions disagree: top-level=${packageLock.version}, packages[""]=${packageLockRootVersion}`,
    );
  }
  return {
    packageJson: packageJson.version,
    packageLock: packageLock.version,
    tauriConfig: tauriConfig.version,
    cargoToml: extractCargoTomlVersion(cargoToml.text),
    cargoLock: cargoLock.version,
  };
}

export function verifyVersions(expectedVersion, rootDir = REPO_ROOT) {
  const versions = readVersions(rootDir);
  const mismatches = Object.entries(versions).filter(([, value]) => value !== expectedVersion);
  if (mismatches.length > 0) {
    const lines = [
      `Version mismatch: expected ${expectedVersion} (from release tag / package version).`,
      ...Object.entries(versions).map(([name, value]) => `  - ${name}: ${value}`),
      `Run \`npm run version:set -- ${expectedVersion}\` and commit the synchronized manifests before tagging.`,
    ];
    throw new Error(lines.join("\n"));
  }
  return versions;
}

export function setVersion(version, rootDir = REPO_ROOT) {
  const packageJsonPath = path.join(rootDir, "package.json");
  const packageLockPath = path.join(rootDir, "package-lock.json");
  const tauriConfigPath = path.join(rootDir, "src-tauri", "tauri.conf.json");
  const packageJson = readJson(packageJsonPath);
  packageJson.version = version;
  writeJson(packageJsonPath, packageJson);

  const packageLock = readJson(packageLockPath);
  packageLock.version = version;
  if (packageLock.packages?.[""]) {
    packageLock.packages[""].version = version;
  }
  writeJson(packageLockPath, packageLock);

  const tauriConfig = readJson(tauriConfigPath);
  tauriConfig.version = version;
  writeJson(tauriConfigPath, tauriConfig);

  const cargoToml = readCargoToml(rootDir);
  fs.writeFileSync(cargoToml.filePath, replaceCargoTomlVersion(cargoToml.text, version), "utf8");

  const cargoLock = readCargoLockVoxenVersion(rootDir);
  fs.writeFileSync(
    cargoLock.filePath,
    replaceCargoLockVoxenVersion(cargoLock.text, version),
    "utf8",
  );
  return verifyVersions(version, rootDir);
}

function main(argv) {
  const [command, argument] = argv;
  try {
    if (command === "check") {
      const expected = argument ? parseReleaseTag(argument) : null;
      const expectedVersion = expected ? expected.version : readVersions().packageJson;
      if (expected) {
        console.log(
          `Release tag OK: ${expected.tag} (${expected.prerelease ? "prerelease" : "stable"})`,
        );
      }
      const versions = verifyVersions(expectedVersion);
      console.log(`All version sources match ${expectedVersion}:`, versions);
      return 0;
    }
    if (command === "set") {
      const parsed = normalizeVersionInput(argument);
      const versions = setVersion(parsed.version);
      console.log(`Synchronized Voxen version to ${parsed.version}:`, versions);
      console.log(`Next: tag the release with \`git tag v${parsed.version}\`.`);
      return 0;
    }
    if (command === "print") {
      console.log(JSON.stringify(readVersions(), null, 2));
      return 0;
    }
    console.error(
      "Usage: node scripts/version-sync.mjs check [release-tag] | set <version> | print",
    );
    return 2;
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
}

const invokedDirectly =
  process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
if (invokedDirectly) {
  process.exitCode = main(process.argv.slice(2));
}
