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
  const outputChannel = {};
  assert.deepEqual(createClientOptions(vscode, outputChannel), {
    documentSelector: [{ scheme: "file" }, { scheme: "untitled" }],
    initializationOptions: {
      ferrolex: {
        words: ["ferrolex", "Project"],
        ignoredWords: ["generated"],
        commentPrefix: "#",
        userDictionaryPath: "/tmp/ferrolex-words.txt",
      },
    },
    outputChannel,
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

const State = { Stopped: 1, Running: 2, Starting: 3 };

/** Starts the extension against a fake client; `values` can change between restarts. */
function startWith(values, { failingCommands = [], hangingCommands = [], disposeGate } = {}) {
  const clients = [];
  const channels = [];
  const events = [];
  // Mirrors vscode-languageclient 9: a client whose server never started, or is
  // still starting, rejects `dispose()` and keeps its diagnostics. A disposed
  // client refuses further starts, but one already under way still completes.
  class FakeLanguageClient {
    constructor(id, name, serverOptions, clientOptions) {
      Object.assign(this, { id, name, serverOptions, clientOptions });
      clients.push(this);
    }

    onDidChangeState(listener) {
      this.listener = listener;
    }

    async start() {
      if (this.disposed) throw new Error("Client got disposed and can't be restarted.");
      if (this.starting === undefined) {
        this.starting = Promise.resolve().then(() => this.initialize());
        this.listener({ newState: State.Starting });
      }
      return this.starting;
    }

    /** The server exits and the client restarts it, as the library does by default. */
    crash() {
      this.running = false;
      this.starting = undefined;
      this.start().catch(() => {});
    }

    async initialize() {
      events.push(`start ${this.serverOptions.command}`);
      this.diagnostics = { dispose: () => (this.diagnostics = undefined) };
      if (failingCommands.includes(this.serverOptions.command)) throw new Error("spawn ENOENT");
      if (hangingCommands.includes(this.serverOptions.command)) {
        await new Promise((resolve) => {
          this.answer = resolve;
        });
      }
      this.running = true;
    }

    async dispose() {
      this.disposed = true;
      events.push(`dispose ${this.serverOptions.command}`);
      if (!this.running) throw new Error("Client is not running and can't be stopped.");
      await disposeGate;
      this.running = false;
      this.diagnostics = undefined;
    }
  }

  const commands = new Map();
  const vscode = {
    ...vscodeWith(values),
    window: {
      createOutputChannel(name) {
        channels.push(name);
        return { dispose() {} };
      },
    },
    commands: {
      registerCommand(command, handler) {
        commands.set(command, handler);
        return { dispose() {} };
      },
    },
  };
  const context = { subscriptions: [] };
  const started = startClient(context, vscode, {
    LanguageClient: FakeLanguageClient,
    State,
    TransportKind: { stdio: "stdio" },
  });
  return { channels, clients, commands, context, events, started };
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
  const { channels, clients, commands, events, started } = startWith(values, {
    failingCommands: ["/missing"],
  });
  await assert.rejects(started, /ENOENT/);
  await assert.rejects(commands.get(RESTART)(), /ENOENT/);

  values["lsp.command"] = "/fixed";
  await commands.get(RESTART)();
  assert.deepEqual(events, [
    "start /missing",
    "dispose /missing",
    "start /missing",
    "dispose /missing",
    "start /fixed",
  ]);
  assert.deepEqual(channels, ["Ferrolex Language Server"], "retries share one output channel");
  assert.deepEqual(
    clients.map((client) => client.diagnostics !== undefined),
    [false, false, true],
    "failed clients keep no diagnostics",
  );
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

test("deactivation during a restart leaves no server running", async () => {
  let finishDisposal;
  const disposeGate = new Promise((resolve) => {
    finishDisposal = resolve;
  });
  const { clients, commands, events, started } = startWith(
    { "lsp.command": "server" },
    { disposeGate },
  );
  await started;

  const restarted = commands.get(RESTART)();
  await new Promise(setImmediate);
  const deactivated = deactivate();
  finishDisposal();
  await Promise.all([restarted, deactivated]);

  assert.deepEqual(events, ["start server", "dispose server"]);
  assert.equal(clients[0].running, false);
});

test("a server that never answers blocks neither a restart nor deactivation", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const elapse = async () => {
    await new Promise(setImmediate);
    t.mock.timers.tick(1000);
  };
  const values = { "lsp.command": "/hanging" };
  const { clients, commands, events } = startWith(values, { hangingCommands: ["/hanging"] });

  const stillHanging = commands.get(RESTART)();
  await elapse();
  await new Promise(setImmediate);
  values["lsp.command"] = "/fixed";
  const fixed = commands.get(RESTART)();
  await elapse();
  await Promise.all([stillHanging, fixed]);
  assert.deepEqual(events, [
    "start /hanging",
    "dispose /hanging",
    "start /hanging",
    "dispose /hanging",
    "start /fixed",
  ]);
  assert.equal(clients[2].running, true);

  clients[0].answer();
  await new Promise(setImmediate);
  assert.equal(clients[0].running, false, "a late answer does not revive a replaced client");
  assert.equal(clients[2].running, true);
  assert.equal(events.pop(), "dispose /hanging");

  values["lsp.command"] = "/hanging";
  void commands.get(RESTART)();
  await new Promise(setImmediate);
  const deactivated = deactivate();
  await elapse();
  await deactivated;
  assert.deepEqual(events.slice(5), ["dispose /fixed", "start /hanging", "dispose /hanging"]);
});

test("an automatic restart that outlives its client leaves one server running", async () => {
  const values = { "lsp.command": "/old" };
  const hangingCommands = [];
  const { clients, commands, events, started } = startWith(values, { hangingCommands });
  await started;

  hangingCommands.push("/old");
  clients[0].crash();
  await new Promise(setImmediate);
  values["lsp.command"] = "/new";
  await commands.get(RESTART)();
  clients[0].answer();
  await new Promise(setImmediate);

  assert.deepEqual(
    clients.map((client) => client.running),
    [false, true],
  );
  assert.deepEqual(events, [
    "start /old",
    "start /old",
    "dispose /old",
    "start /new",
    "dispose /old",
  ]);
});

test("an automatic restart keeps the current client", async () => {
  const { clients, events, started } = startWith({ "lsp.command": "server" });
  await started;

  clients[0].crash();
  await new Promise(setImmediate);

  assert.equal(clients[0].running, true);
  assert.deepEqual(events, ["start server", "start server"]);
});
