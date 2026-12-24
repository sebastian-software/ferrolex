"use strict";

const CONFIGURATION_SECTION = "ferrolex";
const DEFAULT_COMMAND = "ferrolex-lsp";

let client;

function stringList(value) {
  return Array.isArray(value) ? value.filter((item) => typeof item === "string") : [];
}

function readSettings(vscode) {
  const configuration = vscode.workspace.getConfiguration(CONFIGURATION_SECTION);
  const userDictionaryPath = configuration.get("userDictionaryPath", "");

  return {
    command: configuration.get("lsp.command", DEFAULT_COMMAND),
    words: stringList(configuration.get("dictionary.words", ["ferrolex"])),
    ignoredWords: stringList(configuration.get("ignoredWords", [])),
    commentPrefix: configuration.get("commentPrefix", "//"),
    userDictionaryPath:
      typeof userDictionaryPath === "string" && userDictionaryPath.length > 0
        ? userDictionaryPath
        : undefined,
  };
}

function createServerOptions(vscode, transport) {
  const { command } = readSettings(vscode);
  return { command, args: [], transport };
}

function createClientOptions(vscode) {
  const settings = readSettings(vscode);
  return {
    documentSelector: [{ scheme: "file" }, { scheme: "untitled" }],
    initializationOptions: {
      ferrolex: {
        words: settings.words,
        ignoredWords: settings.ignoredWords,
        commentPrefix: settings.commentPrefix,
        ...(settings.userDictionaryPath === undefined
          ? {}
          : { userDictionaryPath: settings.userDictionaryPath }),
      },
    },
    synchronize: {
      configurationSection: CONFIGURATION_SECTION,
    },
  };
}

async function startClient(context, vscode, LanguageClient, TransportKind) {
  // A client keeps the executable and initialization options it was built with,
  // so every launch builds a new one from the current settings.
  async function launch() {
    client = new LanguageClient(
      "ferrolex",
      "Ferrolex Language Server",
      createServerOptions(vscode, TransportKind.stdio),
      createClientOptions(vscode),
    );
    await client.start();
    return client;
  }

  async function restart() {
    await disposeClient();
    await launch();
  }

  let pending = Promise.resolve();
  // Registered before the first launch: when the configured command cannot
  // start, correcting it and restarting must not need a window reload.
  context.subscriptions.push(
    { dispose: () => void disposeClient() },
    vscode.commands.registerCommand("ferrolex.restartLanguageServer", () => {
      // Queue behind a restart in progress, whether or not that one succeeds.
      pending = pending.then(restart, restart);
      return pending;
    }),
  );

  const started = launch();
  pending = started;
  return started;
}

async function disposeClient() {
  const previous = client;
  client = undefined;
  try {
    await previous?.dispose();
  } catch {
    // The client rejects when its server never started, crashed, or missed the
    // shutdown timeout. It reports that itself, and none of it may keep a
    // replacement from starting.
  }
}

async function activate(context) {
  const vscode = require("vscode");
  const { LanguageClient, TransportKind } = require("vscode-languageclient/node");
  return startClient(context, vscode, LanguageClient, TransportKind);
}

async function deactivate() {
  await disposeClient();
}

module.exports = {
  DEFAULT_COMMAND,
  activate,
  createClientOptions,
  createServerOptions,
  deactivate,
  readSettings,
  startClient,
};
