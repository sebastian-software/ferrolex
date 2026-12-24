"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");

const {
  DEFAULT_COMMAND,
  createClientOptions,
  createServerOptions,
  deactivate,
  readSettings,
  startClient,
} = require("../extension");

function vscodeWith(values) {
  return {
    workspace: {
      getConfiguration(section) {
        assert.equal(section, "ferrolex");
        return {
          get(key, fallback) {
            return Object.hasOwn(values, key) ? values[key] : fallback;
          },
        };
      },
    },
  };
}

test("uses the PATH server and small default dictionary", () => {
  const settings = readSettings(vscodeWith({}));

  assert.deepEqual(settings, {
    command: DEFAULT_COMMAND,
    words: ["ferrolex"],
    ignoredWords: [],
    commentPrefix: "//",
    userDictionaryPath: undefined,
  });
});

test("maps VS Code settings into LSP initialization and stdio options", () => {
  const vscode = vscodeWith({
    "lsp.command": "/opt/ferrolex/bin/ferrolex-lsp",
    "dictionary.words": ["ferrolex", "Project"],
    ignoredWords: ["generated"],
    commentPrefix: "#",
    userDictionaryPath: "/tmp/ferrolex-words.txt",
  });

  assert.deepEqual(createServerOptions(vscode, "stdio"), {
    command: "/opt/ferrolex/bin/ferrolex-lsp",
    args: [],
    transport: "stdio",
  });
  assert.deepEqual(createClientOptions(vscode), {
    documentSelector: [{ scheme: "file" }, { scheme: "untitled" }],
    initializationOptions: {
      ferrolex: {
        words: ["ferrolex", "Project"],
        ignoredWords: ["generated"],
        commentPrefix: "#",
        userDictionaryPath: "/tmp/ferrolex-words.txt",
      },
    },
    synchronize: { configurationSection: "ferrolex" },
  });
});

test("does not forward malformed word-list settings", () => {
  const options = createClientOptions(
    vscodeWith({ "dictionary.words": "ferrolex", ignoredWords: [42, "kept"] }),
  );

  assert.deepEqual(options.initializationOptions.ferrolex.words, []);
  assert.deepEqual(options.initializationOptions.ferrolex.ignoredWords, ["kept"]);
});

/** Starts the extension against a fake client; `values` can change between restarts. */
function startWith(values, { failingCommands = [], disposeError } = {}) {
  const clients = [];
  const events = [];
  class FakeLanguageClient {
    constructor(id, name, serverOptions, clientOptions) {
      Object.assign(this, { id, name, serverOptions, clientOptions });
      clients.push(this);
    }

    async start() {
      events.push(`start ${this.serverOptions.command}`);
      if (failingCommands.includes(this.serverOptions.command)) throw new Error("spawn ENOENT");
    }

    async dispose() {
      events.push(`dispose ${this.serverOptions.command}`);
      if (disposeError) throw disposeError;
    }
  }

  const commands = new Map();
  const vscode = {
    ...vscodeWith(values),
    commands: {
      registerCommand(command, handler) {
        commands.set(command, handler);
        return { dispose() {} };
      },
    },
  };
  const context = { subscriptions: [] };
  const started = startClient(context, vscode, FakeLanguageClient, { stdio: "stdio" });
  return { clients, commands, context, events, started };
}

const RESTART = "ferrolex.restartLanguageServer";

test("starts an stdio language client and wires the restart command", async () => {
  const { clients, commands, context, events, started } = startWith({});
  const languageClient = await started;

  assert.equal(languageClient, clients[0]);
  assert.equal(languageClient.id, "ferrolex");
  assert.equal(languageClient.name, "Ferrolex Language Server");
  assert.equal(languageClient.serverOptions.command, DEFAULT_COMMAND);
  assert.equal(languageClient.serverOptions.transport, "stdio");
  assert.deepEqual([...commands.keys()], [RESTART]);
  assert.equal(context.subscriptions.length, 2);
  assert.deepEqual(events, [`start ${DEFAULT_COMMAND}`]);
});

test("restart launches the current command with the current settings", async () => {
  const values = { "lsp.command": "/old/ferrolex-lsp", "dictionary.words": ["before"] };
  const { clients, commands, events, started } = startWith(values);
  await started;

  values["lsp.command"] = "/new/ferrolex-lsp";
  values["dictionary.words"] = ["after"];
  await commands.get(RESTART)();

  assert.deepEqual(events, [
    "start /old/ferrolex-lsp",
    "dispose /old/ferrolex-lsp",
    "start /new/ferrolex-lsp",
  ]);
  assert.deepEqual(clients[1].clientOptions.initializationOptions.ferrolex.words, ["after"]);
});

test("restart recovers after the configured command failed to start", async () => {
  const values = { "lsp.command": "/missing" };
  const { commands, events, started } = startWith(values, {
    failingCommands: ["/missing"],
    disposeError: new Error("Client is not running"),
  });
  await assert.rejects(started, /ENOENT/);

  values["lsp.command"] = "/fixed";
  await commands.get(RESTART)();
  assert.deepEqual(events, ["start /missing", "dispose /missing", "start /fixed"]);
});

test("overlapping restarts run one after another", async () => {
  const { clients, commands, events, started } = startWith({ "lsp.command": "server" });
  const restart = commands.get(RESTART);
  await Promise.all([started, restart(), restart()]);

  assert.equal(clients.length, 3);
  assert.deepEqual(events, [
    "start server",
    "dispose server",
    "start server",
    "dispose server",
    "start server",
  ]);
});

test("deactivation disposes the running client", async () => {
  const { events, started } = startWith({ "lsp.command": "server" });
  await started;
  await deactivate();

  assert.deepEqual(events, ["start server", "dispose server"]);
});
