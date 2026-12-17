import { captionLayout } from "../src/services/subtitleStyle.ts";
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  acceptsTranslation,
  appendFinal,
  translationProblem,
  isTranslationToggleDisabled,
  normalizeTranslationDisplayMode,
  segmentDisplayTexts,
  translationRouteForLanguage,
} from "../src/services/translation.ts";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const locales = {
  "en-US": JSON.parse(
    fs.readFileSync(path.join(ROOT, "src/i18n/locales/en-US.json"), "utf8"),
  ),
  "zh-CN": JSON.parse(
    fs.readFileSync(path.join(ROOT, "src/i18n/locales/zh-CN.json"), "utf8"),
  ),
};

function leafKeys(value, prefix = "") {
  const keys = [];
  for (const [key, child] of Object.entries(value)) {
    const next = prefix ? `${prefix}.${key}` : key;
    if (child && typeof child === "object" && !Array.isArray(child)) {
      keys.push(...leafKeys(child, next));
    } else {
      keys.push(next);
    }
  }
  return keys;
}

const completed = (text) => ({
  status: "completed",
  translatedText: text,
});

test("translation routes match the six supported routes, Chinese passthrough, and Korean unavailable", () => {
  assert.deepEqual(translationRouteForLanguage("en").modelIds, ["opus-mt-en-zh"]);
  assert.deepEqual(translationRouteForLanguage("de").modelIds, ["opus-mt-de-ZH"]);
  assert.deepEqual(translationRouteForLanguage("es").modelIds, [
    "opus-tatoeba-es-zh",
  ]);
  for (const [lang, stage1] of [
    ["ja", "opus-mt-ja-en"],
    ["pt", "opus-mt-ROMANCE-en"],
    ["fr", "opus-mt-fr-en"],
  ]) {
    const route = translationRouteForLanguage(lang);
    assert.equal(route.supported, true, lang);
    assert.equal(route.passthrough, false, lang);
    assert.deepEqual(route.modelIds, [stage1, "opus-mt-en-zh"], lang);
  }
  const zh = translationRouteForLanguage("zh-CN");
  assert.equal(zh.supported, true);
  assert.equal(zh.passthrough, true);
  assert.deepEqual(zh.modelIds, []);

  const ko = translationRouteForLanguage("ko");
  assert.equal(ko.supported, false);
  assert.equal(ko.passthrough, false);
  assert.deepEqual(ko.modelIds, []);
  assert.match(ko.label, /not available/i);
  assert.equal(translationRouteForLanguage("auto").supported, false);
});

test("translation toggle is disabled when models are unavailable unless already enabled", () => {
  // Disabled by default; missing models / Korean / corrupted files disable turning on.
  assert.equal(isTranslationToggleDisabled(false, false), true);
  assert.equal(isTranslationToggleDisabled(false, true), false);
  // A previously enabled toggle can always be switched off safely.
  assert.equal(isTranslationToggleDisabled(true, false), false);
  assert.equal(isTranslationToggleDisabled(true, true), false);
});

test("three subtitle display modes select original, bilingual, and translated text", () => {
  const original = "The model runs locally.";
  const translation = completed("模型在本地运行。");
  const bilingual = segmentDisplayTexts(original, translation, true, "bilingual");
  assert.equal(bilingual.original, original);
  assert.equal(bilingual.translated, "模型在本地运行。");
  assert.deepEqual(bilingual.lines, [original, "模型在本地运行。"]);

  const originalMode = segmentDisplayTexts(original, translation, true, "original");
  assert.deepEqual(originalMode.lines, [original]);

  const translationMode = segmentDisplayTexts(
    original,
    translation,
    true,
    "translation",
  );
  assert.deepEqual(translationMode.lines, ["模型在本地运行。"]);

  // Translation disabled always shows original only.
  assert.deepEqual(
    segmentDisplayTexts(original, translation, false, "translation").lines,
    [original],
  );
  // A final result cannot be reused for a partial.
  assert.deepEqual(
    segmentDisplayTexts(original, translation, true, "translation", false).lines,
    [original],
  );
  // Pending/failed/missing translation falls back to original safely.
  assert.deepEqual(
    segmentDisplayTexts(original, undefined, true, "translation").lines,
    [original],
  );
  assert.deepEqual(
    segmentDisplayTexts(
      original,
      { status: "failed", translatedText: null },
      true,
      "bilingual",
    ).lines,
    [original],
  );
  // Chinese passthrough duplicate is not rendered twice in bilingual mode.
  assert.deepEqual(
    segmentDisplayTexts("中文。", completed("中文。"), true, "bilingual").lines,
    ["中文。"],
  );
  // Default and unknown display modes normalize to bilingual.
  assert.equal(normalizeTranslationDisplayMode(undefined), "bilingual");
  assert.equal(normalizeTranslationDisplayMode("nonsense"), "bilingual");
  for (const mode of ["original", "bilingual", "translation"]) {
    assert.equal(normalizeTranslationDisplayMode(mode), mode);
  }
});

test("translation locale keys are complete and do not advertise Korean translation", () => {
  const enKeys = new Set(leafKeys(locales["en-US"]));
  const zhKeys = new Set(leafKeys(locales["zh-CN"]));
  assert.deepEqual([...enKeys].filter((key) => !zhKeys.has(key)), []);
  assert.deepEqual([...zhKeys].filter((key) => !enKeys.has(key)), []);
  for (const locale of ["en-US", "zh-CN"]) {
    const t = locales[locale].translation;
    for (const key of [
      "toggle",
      "modeOriginal",
      "modeBilingual",
      "modeTranslation",
      "missingModels",
      "languageNotAvailable",
      "openModelEntry",
      "settingsTitle",
    ]) {
      assert.equal(typeof t[key], "string", `${locale} translation.${key}`);
      assert.ok(t[key].trim().length > 0, `${locale} translation.${key} non-empty`);
    }
    assert.equal(
      typeof locales[locale].settings.section.translation,
      "string",
    );
    assert.equal(typeof locales[locale].models.corrupt, "string");
    const available = (locale === "en-US" ? t.languageNotAvailable : t.languageNotAvailable);
    assert.match(locale === "en-US" ? available : locales[locale].translation.settingsNotice, /Korean|韩语/);
    assert.doesNotMatch(
      JSON.stringify(t),
      /Korean translation is supported|Korean translation is available|(?<!不)支持韩语翻译|Korean → Simplified Chinese|ko→zh/i,
    );
  }
  assert.equal(locales["en-US"].translation.modeBilingual, "Bilingual");
  assert.equal(locales["zh-CN"].translation.modeBilingual, "双语");
});

test("partial translations replace by revision and stop at final", () => {
  const partial = { segmentId: "a", text: "hello" };
  const state = { partial, finals: [], translations: {} };
  const first = { ...completed("你好"), segmentId: "a", originalText: "hello", revisionId: 1, isFinal: false };
  assert.ok(acceptsTranslation(state, first));
  state.translations.a = first;
  partial.text = "hello world";
  assert.deepEqual(segmentDisplayTexts(partial.text, first, true, "bilingual", false).lines, ["hello world", "你好"]);
  const next = { ...first, originalText: partial.text, revisionId: 2, translatedText: "你好世界" };
  assert.ok(acceptsTranslation(state, next));
  state.translations.a = next;
  assert.deepEqual(segmentDisplayTexts(partial.text, next, true, "translation", false).lines, ["你好世界"]);
  assert.equal(acceptsTranslation(state, first), false);
  const final = { ...next, isFinal: true };
  state.finals.push(partial);
  assert.ok(acceptsTranslation(state, final));
  state.translations.a = final;
  assert.equal(acceptsTranslation(state, next), false);
  assert.equal(acceptsTranslation(state, final), false);
});

test("short captions retain the newest bilingual pair without clipping", () => {
  const settings = { fontSize: 30, lineHeight: 1.35, maxLines: 5 };
  for (const height of [56, 118, 181, 182, 230]) {
    const { rows, rowHeight, gap } = captionLayout([2, 2], height, settings);
    assert.equal(rows.length, height >= 223 ? 2 : 1);
    assert.ok(rows.every(pair => pair.length === 2));
    assert.ok(rows.flat().reduce((sum, n) => sum + n * rowHeight + gap, -gap) <= height);
  }
  const smaller = { ...settings, fontSize: 18 };
  assert.deepEqual(captionLayout([2, 2], 120, smaller).rows, [[2, 2]]);
  assert.deepEqual(captionLayout([2, 2], 200, { ...smaller, maxLines: 6 }).rows, [[2, 2], [1, 1]]);
  assert.deepEqual(captionLayout([1, 2], 135, settings).rows, [[1], [1, 1]]);
});

test("8 simulated hours of one final per second keep the overlay bounded", () => {
  let state = { finals: [], translations: {} };
  for (let i = 0; i < 8 * 3600; i++) {
    const event = {segmentId: String(i), segmentIndex: i, isFinal: true};
    state = appendFinal(state, event, 64);
    state.translations[event.segmentId] = event;
  }
  assert.equal(state.finals.length, 64);
  assert.equal(Object.keys(state.translations).length, 64);
  assert.equal(acceptsTranslation(state, {segmentId: "0", isFinal: true}), false);
});
test("runtime, missing and corrupt model warnings remain distinct", () => {
  assert.equal(translationProblem({runtimeAvailable:false, missingModels:["a"],corruptModels:["b"]}, key=>key),
    "translation.runtimeMissing translation.corruptModels translation.missingModels");
});

test("all release tags use the verified online OpenMP installer", () => {
  const workflow = fs.readFileSync(path.join(ROOT, ".github/workflows/release.yml"), "utf8");
  assert.doesNotMatch(workflow, /v0\.3\.0|485957600|installer-v030/);
  const steps = ["GITHUB_SHA", "stage-translation-runtime.ps1", "scripts/check.ps1",
    "stage-nemo-runtime.ps1", "windows-installer/build.ps1", "Test installation",
    "Create draft", "Draft hash mismatch", "--draft=false", "Verify public downloads"];
  let position = -1;
  for (const step of steps) {
    const next = workflow.indexOf(step, position + 1);
    assert.ok(next > position, step);
    position = next;
  }
  const build = fs.readFileSync(path.join(ROOT, "scripts/windows-installer/build.ps1"), "utf8");
  assert.match(build, /libiomp5md\.dll/);
  assert.match(build, /-OnlineOpenMP/);
  assert.match(build, /finally/);
});
