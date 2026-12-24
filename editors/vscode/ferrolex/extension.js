"use strict";

const CONFIGURATION_SECTION = "ferrolex";
const DEFAULT_COMMAND = "ferrolex-lsp";
const SERVER_NAME = "Ferrolex Language Server";
/** How long a launch may still take once a restart or the shutdown waits for it. */
const SUPERSEDED_LAUNCH_GRACE_MS = 1000;

/** Stops the running server for good; set while the extension is active. */
let shutDown;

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

function createClientOptions(vscode, outputChannel) {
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
    outputChannel,
    synchronize: {
      configurationSection: CONFIGURATION_SECTION,
    },
  };
}

async function startClient(context, vscode, { LanguageClient, State, TransportKind }) {
  // Shared by every client: a client that failed to start never disposes a
  // channel of its own.
  const outputChannel = vscode.window.createOutputChannel(SERVER_NAME);
  let client;
  let closing = false;
  let waiting = 0;
  let onWaiting = () => {};

  // A client keeps the executable and initialization options it was built with,
  // so every launch builds a new one from the current settings.
  async function launch() {
    if (closing) return undefined;
    const launched = new LanguageClient(
      "ferrolex",
      SERVER_NAME,
      createServerOptions(vscode, TransportKind.stdio),
      createClientOptions(vscode, outputChannel),
    );
    client = launched;
    disposeIfReplacedWhileStarting(launched);
    await settledOrSuperseded(launched.start());
    return launched;
  }

  // `dispose()` cannot stop a client that is still starting, whether for the
  // first time or because the client restarts a crashed server on its own.
  // Should a replaced client come up after all, it must not keep running.
  function disposeIfReplacedWhileStarting(launched) {
    launched.onDidChangeState(({ newState }) => {
      if (newState !== State.Starting) return;
      // While a start is under way, `start()` returns that start's promise. The
      // launch and the client itself report a failure.
      launched
        .start()
        .then(() => (client === launched ? undefined : launched.dispose()))
        .catch(() => {});
    });
  }

  // The client waits for the server's `initialize` response without a limit, so
  // a command that never answers must not block the operations behind it.
  async function settledOrSuperseded(start) {
    let timer;
    const superseded = new Promise((resolve) => {
      onWaiting = () => {
        timer ??= setTimeout(resolve, SUPERSEDED_LAUNCH_GRACE_MS);
      };
    });
    if (waiting > 0) onWaiting();
    try {
      await Promise.race([start, superseded]);
    } finally {
      onWaiting = () => {};
      clearTimeout(timer);
    }
  }

  async function disposeClient() {
    const previous = client;
    client = undefined;
    try {
      await previous?.dispose();
    } catch {
      // The client rejects when its server never started, crashed, or missed
      // the shutdown timeout. It ends the process and reports the problem
      // itself, and none of it may keep a replacement from starting. It can
      // leave its diagnostics behind, though.
      previous.diagnostics?.dispose();
    }
  }

  async function restart() {
    await disposeClient();
    await launch();
  }

  // Launches and disposals run one at a time, whether or not the last one
  // succeeded.
  let pending = Promise.resolve();
  function enqueue(operation) {
    const run = () => {
      waiting -= 1;
      return operation();
    };
    waiting += 1;
    onWaiting();
    pending = pending.then(run, run);
    return pending;
  }

  shutDown = () => {
    closing = true;
    return enqueue(disposeClient);
  };
  // Registered before the first launch: when the configured command cannot
  // start, correcting it and restarting must not need a window reload.
  context.subscriptions.push(
    outputChannel,
    vscode.commands.registerCommand("ferrolex.restartLanguageServer", () => enqueue(restart)),
  );

  return enqueue(launch);
}

async function activate(context) {
  const vscode = require("vscode");
  return startClient(context, vscode, require("vscode-languageclient/node"));
}

async function deactivate() {
  await shutDown?.();
  shutDown = undefined;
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
