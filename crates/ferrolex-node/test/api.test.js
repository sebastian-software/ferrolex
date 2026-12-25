"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const { SpellChecker, dictionaryCatalog } = require("../index.js");

test("word lists expose deterministic checking and suggestions", () => {
  const checker = new SpellChecker("ferrolex\nFerris");

  assert.equal(checker.check("ferrolex"), true);
  assert.equal(checker.check("ferolex"), false);
  assert.deepEqual(checker.suggest("ferolex"), {
    suggestions: ["ferrolex"],
    completeness: "complete",
  });
});

test("normalization, suggestion bounds, and user words are explicit", () => {
  const checker = new SpellChecker("café\n", { normalization: "nfc" });

  assert.equal(checker.check("cafe\u0301"), true);
  assert.equal(checker.addUserWord("projectword"), true);
  assert.equal(checker.check("projectword"), true);
  assert.deepEqual(checker.userWords(), ["projectword"]);
  assert.deepEqual(checker.suggest("projectwrod", { maxResults: 1 }), {
    suggestions: ["projectword"],
    completeness: "complete",
  });
  assert.equal(checker.removeUserWord("projectword"), true);
});

function withHunspellFiles(affix, dictionary, run) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "ferrolex-node-"));
  const affPath = path.join(directory, "test.aff");
  const dicPath = path.join(directory, "test.dic");
  fs.writeFileSync(affPath, affix);
  fs.writeFileSync(dicPath, dictionary);
  try {
    run(affPath, dicPath);
  } finally {
    fs.rmSync(directory, { recursive: true });
  }
}

test("Hunspell files provide recognition and suggestions", () => {
  const affix = "SET UTF-8\nREP 1\nREP recieve receive\nSFX S Y 1\nSFX S 0 s .\n";
  withHunspellFiles(affix, "2\nreceive/S\nferrolex\n", (affPath, dicPath) => {
    const checker = SpellChecker.fromHunspell(affPath, dicPath);
    assert.equal(checker.check("receives"), true);
    const { suggestions, completeness } = checker.suggest("recieve", { timeLimitMs: Infinity });
    assert.equal(suggestions[0], "receive");
    assert.equal(completeness, "complete");
    assert.throws(() => checker.suggest("recieve", { timeLimitMs: -1 }), /timeLimitMs/);
  });
});

test("slightly malformed Hunspell files need the tolerant option", () => {
  const affix = "SET UTF-8\nREP 1\nREP a b\nREP c d\n";
  withHunspellFiles(affix, "1\nferrolex\n", (affPath, dicPath) => {
    assert.throws(() => SpellChecker.fromHunspell(affPath, dicPath), /test\.aff:4: /);
    const checker = SpellChecker.fromHunspell(affPath, dicPath, { tolerant: true });
    assert.equal(checker.check("ferrolex"), true);
  });
});

test("the managed catalog exposes pinned source and license metadata", () => {
  const english = dictionaryCatalog().find(({ locale }) => locale === "en_US");

  assert.ok(english);
  assert.match(english.revision, /^[0-9a-f]{40}$/);
  assert.notEqual(english.license, "");
  assert.match(english.licenseNoticeUrl, /^https:\/\//);
});

test(
  "a pre-populated managed cache is verified and loaded off the event loop",
  { skip: !process.env.FERROLEX_NODE_MANAGED_CACHE },
  async () => {
    const checker = await SpellChecker.install("en_US", process.env.FERROLEX_NODE_MANAGED_CACHE);

    assert.equal(checker.check("colors"), true);
    assert.equal(checker.check("ferrolexcompatnotaword"), false);
  },
);
