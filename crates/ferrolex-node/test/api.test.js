"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const { SpellChecker } = require("../index.js");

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

const suggestFirst = (checker, context) =>
  checker.suggest("cet", { maxResults: 1, timeLimitMs: Infinity, ...context }).suggestions;

test("matching word pairs affect the first suggestion only with context", () => {
  withHunspellFiles("SET UTF-8\n", "2\ncat\ncut\n", (aff, dic) => {
    const file = (name) => path.join(path.dirname(aff), name);
    fs.renameSync(aff, file("en_US.aff"));
    fs.renameSync(dic, file("en_US.dic"));
    const load = () => SpellChecker.fromHunspell(file("en_US.aff"), file("en_US.dic"));
    const digest = "# Source SHA-256: " + "a".repeat(64);
    fs.writeFileSync(
      file("en.freq.tsv"),
      `# ferrolex-frequency-v1 en\n${digest}\ncat\t5\ncut\t100\n`,
    );
    fs.writeFileSync(
      file("en.errors-v2.tsv"),
      "ferrolex-errors-v2\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
    );
    const left = { previousWord: "The" };
    assert.deepEqual(suggestFirst(load(), left), ["cut"]);
    const pairs = `# ferrolex-pairs-v1 en\n${digest}\ncat\tsleeps\t5\nthe\tcat\t5\n`;
    fs.writeFileSync(file("en.pairs.tsv"), pairs);
    const checker = load();
    assert.deepEqual(suggestFirst(checker, left), ["cat"]);
    assert.deepEqual(suggestFirst(checker, { nextWord: "sleeps" }), ["cat"]);
    assert.deepEqual(suggestFirst(checker, {}), ["cut"]);
    fs.writeFileSync(file("en.pairs.tsv"), pairs.replace("aaa", "bbb"));
    assert.deepEqual(suggestFirst(load(), left), ["cut"]);
  });
});
