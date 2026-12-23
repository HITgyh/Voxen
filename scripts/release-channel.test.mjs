import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { parseReleaseTag } from "./version-sync.mjs";

const workflow = readFileSync(new URL("../.github/workflows/release.yml", import.meta.url), "utf8")
  .replaceAll("\r\n", "\n");

function step(name) {
  const block = workflow.split("      - name: " + name + "\n")[1]?.split("\n      - name:")[0];
  const script = block?.split("        run: |\n")[1];
  assert.ok(script, name);
  return script.replace(/^          /gm, "");
}

// Run the actual workflow code with local stand-ins. Never contact GitHub.
function simulate(tag, scenario = "") {
  const command = `
$env:GH_REPO = "test/voxen"
$env:RELEASE_TAG = "${parseReleaseTag(tag).tag}"
$scenario = "${scenario}"
$global:LASTEXITCODE = 0
function git { "commit" }
function gh {
  if ($args[0] -eq 'api') {
    if ($args[1] -like '*/commits/*') { return "commit" }
    if ($args[1] -notlike '*/releases/latest') { throw 'Unexpected endpoint' }
    if ($scenario -eq 'missing') { return }
    if ($scenario -eq 'changed' -and $script:edited) { return $env:RELEASE_TAG }
    return "v0.4.1"
  }
  switch ($args[1]) {
    'create' { Write-Host "CREATE $args" }
    'edit' { $script:edited = $true; Write-Host "EDIT $args" }
    'view' {
      @{isDraft = !$script:edited; isPrerelease = (($env:RELEASE_TAG -match '-') -xor ($scenario -eq 'wrong'))} | ConvertTo-Json
    }
    default { throw 'Unexpected gh command' }
  }
}
${step("Create draft GitHub Release for the tag")}
${step("Publish GitHub Release")}
`;
  const result = spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-Command", command],
    { encoding: "utf8", env: { ...process.env, NO_COLOR: "1" } });
  if (result.error) throw result.error;
  return result;
}

test("preview publication keeps Latest stable through beta and RC", () => {
  for (const tag of ["v0.5.0-beta.1", "v0.5.0-beta.2", "v0.5.0-rc.1"]) {
    const result = simulate(tag);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /CREATE .*--prerelease/);
    assert.match(result.stdout, /EDIT .*--draft=false .*--prerelease --latest=false/);
    assert.match(result.stdout, /Stable release remains v0\.4\.1/);
  }
});

test("stable publication preserves normal Latest behavior", () => {
  const result = simulate("v0.5.0");
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /EDIT .*--draft=false/);
  assert.doesNotMatch(result.stdout, /--prerelease|--latest=false/);
});

test("unknown stable baseline blocks publication, channel and Latest drift fail verification", () => {
  const missing = simulate("v0.5.0-beta.1", "missing");
  assert.notEqual(missing.status, 0);
  assert.doesNotMatch(missing.stdout, /EDIT /);
  assert.match(missing.stderr, /Cannot establish/);
  for (const [scenario, error] of [["wrong", /channel does not match/], ["changed", /Latest changed/]]) {
    const result = simulate("v0.5.0-beta.1", scenario);
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, error);
  }
});
