import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  DEFAULT_RECOGNITION_LANGUAGE,
  ENGLISH_MODEL_ID,
  MULTILINGUAL_MODEL_ID,
  RECOGNITION_LANGUAGE_CODES,
  isKnownRecognitionLanguage,
  normalizeRecognitionLanguage,
  routedModelId,
} from "../src/services/recognitionLanguages.ts";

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

test("recognition language values match the backend contract", () => {
  assert.deepEqual(RECOGNITION_LANGUAGE_CODES, [
    "en",
    "zh-CN",
    "ja",
    "de",
    "pt",
    "fr",
    "es",
    "ko",
  ]);
  assert.equal(DEFAULT_RECOGNITION_LANGUAGE, "en");
  for (const code of RECOGNITION_LANGUAGE_CODES) {
    assert.equal(normalizeRecognitionLanguage(code), code);
    assert.equal(isKnownRecognitionLanguage(code), true);
  }
  // Removed legacy auto-detection value and unknown values fall back to English.
  assert.equal(normalizeRecognitionLanguage("auto"), "en");
  assert.equal(normalizeRecognitionLanguage("AUTO"), "en");
  assert.equal(normalizeRecognitionLanguage("zh"), "en");
  assert.equal(normalizeRecognitionLanguage(""), "en");
  assert.equal(normalizeRecognitionLanguage(undefined), "en");
  assert.equal(isKnownRecognitionLanguage("auto"), false);
  assert.equal(isKnownRecognitionLanguage("it"), false);
});

test("manual English routes to the English model; the other seven manual languages route to Nemotron 3.5", () => {
  assert.equal(routedModelId("en"), ENGLISH_MODEL_ID);
  assert.equal(routedModelId("en"), "nemotron-streaming-en-0.6b-q8_0");
  assert.equal(
    routedModelId("zh-CN"),
    MULTILINGUAL_MODEL_ID,
  );
  assert.equal(MULTILINGUAL_MODEL_ID, "nemotron-3.5-asr-streaming-0.6b-q8_0");
  for (const code of ["zh-CN", "ja", "de", "pt", "fr", "es", "ko"]) {
    assert.equal(routedModelId(code), MULTILINGUAL_MODEL_ID, code);
  }
  // Removed auto value and invalid values fall back to the English route.
  for (const invalid of ["auto", "AUTO", "not-a-language", "", undefined]) {
    assert.equal(routedModelId(invalid), ENGLISH_MODEL_ID, String(invalid));
  }
});

test("interface locales have identical keys and localized recognition-language options", () => {
  const enKeys = new Set(leafKeys(locales["en-US"]));
  const zhKeys = new Set(leafKeys(locales["zh-CN"]));
  assert.deepEqual(
    [...enKeys].filter((key) => !zhKeys.has(key)),
    [],
    "en-US keys missing from zh-CN",
  );
  assert.deepEqual(
    [...zhKeys].filter((key) => !enKeys.has(key)),
    [],
    "zh-CN keys missing from en-US",
  );

  for (const locale of ["en-US", "zh-CN"]) {
    const labels = locales[locale].recognitionLanguage;
    for (const code of RECOGNITION_LANGUAGE_CODES) {
      assert.equal(typeof labels[code], "string", `${locale} label ${code}`);
      assert.ok(labels[code].trim().length > 0, `${locale} label ${code} non-empty`);
    }
    assert.equal(labels.auto, undefined);
    assert.equal(labels.detected, undefined);
    assert.equal(labels.detecting, undefined);
    assert.equal(labels.unknown, undefined);
    assert.equal(typeof labels.appliesNextSession, "string");
    assert.equal(typeof labels.recordingLock, "string");
    assert.equal(typeof labels.missingModel, "string");
    assert.equal(typeof locales[locale].errors.language_change_while_capturing, "string");
    assert.equal(typeof locales[locale].models.activeForLanguage, "string");
    assert.equal(typeof locales[locale].settings.recognition.routedModel, "string");
  }
  assert.equal(locales["en-US"].recognitionLanguage.en, "English");
  assert.equal(locales["zh-CN"].recognitionLanguage.en, "英语");
  // Native language names remain available and localized labels differ between UI locales.
  assert.equal(locales["en-US"].recognitionLanguage.ja, "日本語");
  assert.equal(locales["zh-CN"].recognitionLanguage.ja, "日语");
  assert.notEqual(
    locales["en-US"].recognitionLanguage["zh-CN"],
    locales["en-US"].recognitionLanguage.ko,
  );
});

test("automatic-detection and detected-language UI are absent from locales and UI source", () => {
  const enText = JSON.stringify(locales["en-US"]);
  const zhText = JSON.stringify(locales["zh-CN"]);
  for (const pattern of [
    /Auto Detect/i,
    /auto-detect/i,
    /automatic language detection/i,
    /detected language/i,
    /not detected/i,
    /detecting\.\.\./i,
  ]) {
    assert.equal(pattern.test(enText), false, `en-US contains ${pattern}`);
  }
  for (const pattern of [/自动检测/, /自动语言检测/, /检测到的语言/, /未知\s*\/\s*未检测到/]) {
    assert.equal(pattern.test(zhText), false, `zh-CN contains ${pattern}`);
  }
  const uiFiles = [
    "src/features/transcription/LivePage.tsx",
    "src/quick-panel/QuickPanelApp.tsx",
    "src/features/settings/SettingsPage.tsx",
    "src/features/history/TranscriptViewer.tsx",
    "src/features/settings/ModelManagerSection.tsx",
    "src/services/recognitionLanguages.ts",
  ];
  for (const file of uiFiles) {
    const content = fs.readFileSync(path.join(ROOT, file), "utf8");
    assert.equal(/Auto Detect/.test(content), false, `${file} mentions Auto Detect`);
    assert.equal(/detectedLanguage|detected_language/.test(content), false, `${file} references detected language`);
    assert.equal(/recognitionLanguage\.(auto|detected|detecting|unknown)/.test(content), false, `${file} references removed labels`);
  }
});
