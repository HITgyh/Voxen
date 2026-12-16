import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const scriptPath = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "check-release-exists.ps1",
);

let cachedPowerShell = null;

function normalizeOutput(text) {
  return text
    .replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function findPowerShell() {
  if (cachedPowerShell) return cachedPowerShell;
  const candidates = process.env.VOXEN_POWERSHELL
    ? [process.env.VOXEN_POWERSHELL]
    : process.platform === "win32"
      ? ["pwsh.exe", "powershell.exe"]
      : ["pwsh", "powershell"];
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["-NoProfile", "-Command", "$PSVersionTable.PSVersion.Major"], {
      encoding: "utf8",
    });
    if (probe.status === 0 && /^\d+/.test((probe.stdout ?? "").trim())) {
      cachedPowerShell = candidate;
      return candidate;
    }
  }
  throw new Error(`No supported PowerShell executable found (tried: ${candidates.join(", ")})`);
}

function runWithMockGh({ stdout = "[]", stderr = "", exitCode = 0, repository = "owner/Voxen", tag = "v0.1.0" }) {
  const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "voxen-gh-mock-"));
  try {
    const stdoutPath = path.join(tempDir, "stdout.txt");
    const stderrPath = path.join(tempDir, "stderr.txt");
    const argsPath = path.join(tempDir, "args.txt");
    fs.writeFileSync(stdoutPath, stdout, "utf8");
    fs.writeFileSync(stderrPath, stderr, "utf8");

    let mockCommand;
    if (process.platform === "win32") {
      mockCommand = path.join(tempDir, "mock-gh.cmd");
      const cmd = [
        "@echo off",
        'echo %* > "%~dp0args.txt"',
        'type "%~dp0stdout.txt"',
        'type "%~dp0stderr.txt" 1>&2',
        `exit /b ${exitCode}`,
        "",
      ].join("\r\n");
      fs.writeFileSync(mockCommand, cmd, "ascii");
    } else {
      mockCommand = path.join(tempDir, "mock-gh.sh");
      const sh = [
        "#!/usr/bin/env sh",
        "printf '%s' \"$*\" > \"$(dirname \"$0\")/args.txt\"",
        "cat \"$(dirname \"$0\")/stdout.txt\"",
        "cat \"$(dirname \"$0\")/stderr.txt\" >&2",
        `exit ${exitCode}`,
      ].join("\n");
      fs.writeFileSync(mockCommand, `${sh}\n`, "utf8");
      fs.chmodSync(mockCommand, 0o755);
    }

    const result = spawnSync(
      findPowerShell(),
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        scriptPath,
        "-Repository",
        repository,
        "-Tag",
        tag,
        "-GhCommand",
        mockCommand,
      ],
      { encoding: "utf8" },
    );
    const args = fs.existsSync(argsPath) ? fs.readFileSync(argsPath, "utf8") : "";
    const rawOutput = `${result.stdout ?? ""}\n${result.stderr ?? ""}`;
    return {
      status: result.status,
      output: normalizeOutput(rawOutput),
      rawOutput,
      stdout: result.stdout ?? "",
      stderr: result.stderr ?? "",
      args,
    };
  } finally {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
}

test("Case A: empty release list succeeds for v0.1.0", () => {
  const result = runWithMockGh({ stdout: "[]\n", tag: "v0.1.0" });
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /No existing GitHub Release found for tag 'v0\.1\.0'/);
  assert.match(result.args, /release list/);
  assert.match(result.args, /--repo owner\/Voxen/);
  assert.match(result.args, /--limit 1000/);
  assert.match(result.args, /--json tagName,isDraft/);
  assert.doesNotMatch(result.args, /\btag\b.*--list|git tag/);
});

test("Case B: matching draft release fails clearly", () => {
  const result = runWithMockGh({
    stdout: JSON.stringify([{ tagName: "v0.1.0", isDraft: true }]),
    tag: "v0.1.0",
  });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /A GitHub Release already exists for tag 'v0\.1\.0'/);
  assert.match(result.output, /state: draft/);
  assert.match(result.output, /Refusing to overwrite/);
});

test("Case C: matching published release fails and is never overwritten", () => {
  const result = runWithMockGh({
    stdout: JSON.stringify([{ tagName: "v0.1.0", isDraft: false }]),
    tag: "v0.1.0",
  });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /A GitHub Release already exists for tag 'v0\.1\.0'/);
  assert.match(result.output, /state: published/);
  assert.match(result.output, /Refusing to overwrite/);
  assert.doesNotMatch(result.output, /No existing GitHub Release found/);
});

test("Case D: other tags and exact case-sensitive matches do not conflict; repo is scoped", () => {
  const otherTags = runWithMockGh({
    stdout: JSON.stringify([
      { tagName: "v0.1.0", isDraft: false },
      { tagName: "v0.2.0", isDraft: true },
    ]),
    tag: "v0.1.1",
    repository: "example/voxen-fork",
  });
  assert.equal(otherTags.status, 0, otherTags.output);
  assert.match(otherTags.output, /No existing GitHub Release found for tag 'v0\.1\.1'/);
  assert.match(otherTags.args, /--repo example\/voxen-fork/);
  assert.doesNotMatch(otherTags.args, /--repo owner\/Voxen/);

  const caseMismatch = runWithMockGh({
    stdout: JSON.stringify([{ tagName: "V0.1.0", isDraft: false }]),
    tag: "v0.1.0",
  });
  assert.equal(caseMismatch.status, 0, caseMismatch.output);
  assert.match(caseMismatch.output, /No existing GitHub Release found/);
});

test("Case E: GitHub API/auth failure stops with actual error output", () => {
  const result = runWithMockGh({
    stdout: "",
    stderr: "HTTP 401: Bad credentials (https://api.github.com/repos/owner/Voxen/releases)\n",
    exitCode: 1,
  });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /GitHub API request failed/);
  assert.match(result.output, /exit code 1/);
  assert.match(result.output, /HTTP 401: Bad credentials/);
  assert.doesNotMatch(result.output, /No existing GitHub Release found/);
  assert.doesNotMatch(result.output, /already exists for tag/);
});

test("API failure with stdout diagnostics preserves both streams and is not misclassified", () => {
  const result = runWithMockGh({
    stdout: "partial API error body\n",
    stderr: "gh: HTTP 500 Internal Server Error\n",
    exitCode: 1,
  });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /stdout: partial API error body/);
  assert.match(result.output, /stderr: gh: HTTP 500 Internal Server Error/);
  assert.doesNotMatch(result.output, /already exists for tag/);
});

test("malformed JSON fails safely and reports output", () => {
  const result = runWithMockGh({ stdout: "[{not valid json", exitCode: 0 });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /Failed to parse GitHub Releases JSON/);
  assert.match(result.output, /Actual output: \[{not valid json/);
  assert.doesNotMatch(result.output, /No existing GitHub Release found/);
});

test("empty success output is treated as an API failure, not an absent release", () => {
  const result = runWithMockGh({ stdout: "", exitCode: 0 });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /returned empty output/);
  assert.match(result.output, /Refusing to treat an empty response as an absent release/);
  assert.doesNotMatch(result.output, /No existing GitHub Release found/);
});

test("script assigns no read-only PowerShell automatic variables and never references $IsWindows", () => {
  const scriptSource = fs.readFileSync(scriptPath, "utf8");
  assert.doesNotMatch(scriptSource, /\$iswindows\b/i, "script must not use any casing of $IsWindows");

  const powerShell = findPowerShell();
  const escapedScriptPath = scriptPath.replace(/'/g, "''");
  const command = [
    "$tokens = $null",
    "$parseErrors = $null",
    `$ast = [System.Management.Automation.Language.Parser]::ParseFile('${escapedScriptPath}', [ref]$tokens, [ref]$parseErrors)`,
    "if ($parseErrors.Count -gt 0) { $parseErrors | ForEach-Object { Write-Error $_.Message }; exit 2 }",
    "$assignedNames = @{}",
    "$assignments = $ast.FindAll({ param($node) $node -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true)",
    "foreach ($assignment in $assignments) {",
    "  $left = $assignment.Left",
    "  if ($left -is [System.Management.Automation.Language.VariableExpressionAst]) { $assignedNames[$left.VariablePath.UserPath] = $true }",
    "}",
    "$assignedNames.Keys | Sort-Object",
  ].join("; ");
  const result = spawnSync(powerShell, ["-NoProfile", "-Command", command], {
    encoding: "utf8",
  });
  assert.equal(result.status, 0, `${result.stdout ?? ""}\n${result.stderr ?? ""}`);
  const assignedNames = (result.stdout ?? "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  assert.ok(assignedNames.length > 0, "AST should find script variable assignments");

  const readOnlyAutomaticVariables = new Set([
    "iswindows",
    "islinux",
    "ismacos",
    "iscoreclr",
    "psversiontable",
    "host",
    "pid",
    "home",
    "pwd",
    "psscriptroot",
    "pscommandpath",
    "myinvocation",
    "lastexitcode",
    "error",
    "args",
    "input",
    "matches",
    "psitem",
    "_",
    "true",
    "false",
    "null",
    "stacktrace",
    "executioncontext",
    "nestedpromptlevel",
    "profile",
    "pshome",
    "shellid",
    "psdebugcontext",
    "event",
    "eventargs",
    "eventsubscriber",
    "sender",
    "switch",
    "foreach",
    "this",
    "consolefilename",
    "ofs",
    "outputencoding",
    "maximumhistorycount",
  ]);
  const collisions = assignedNames.filter((name) =>
    readOnlyAutomaticVariables.has(name.toLowerCase()),
  );
  assert.deepEqual(collisions, [], `Script assigns read-only/automatic PowerShell variables: ${collisions.join(", ")}`);
  assert.ok(
    assignedNames.some((name) => name.toLowerCase() === "iswindowsreleaseenvironment"),
    "expected renamed platform variable to be present",
  );
});

test("script executes directly under the detected PowerShell with mocked gh output", () => {
  const powerShell = findPowerShell();
  const versionProbe = spawnSync(
    powerShell,
    ["-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"],
    { encoding: "utf8" },
  );
  assert.equal(versionProbe.status, 0);
  const result = runWithMockGh({ stdout: "[]\n", tag: "v0.1.0" });
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /No existing GitHub Release found/);
});
