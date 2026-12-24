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
  // Mirrors vscode-languageclient 9: `dispose()` rejects and keeps the
  // diagnostics unless the client is running. During a start it still ends the
  // server process, but only one that has been spawned.
  class FakeLanguageClient {
    constructor(id, name, serverOptions, clientOptions) {
      Object.assign(this, { id, name, serverOptions, clientOptions, state: State.Stopped });
      clients.push(this);
    }

    async start(spawnGate) {
      const { command } = this.serverOptions;
      events.push(`start ${command}`);
      this.state = State.Starting;
      this.diagnostics = { dispose: () => (this.diagnostics = undefined) };
      await spawnGate;
      if (failingCommands.includes(command)) {
        this.state = State.Stopped;
        throw new Error("spawn ENOENT");
      }
      this.process = true;
      if (hangingCommands.includes(command)) await new Promise(() => {});
      this.state = State.Running;
    }

    async dispose() {
      events.push(`dispose ${this.serverOptions.command}`);
      if (this.state !== State.Running) {
        if (this.process) this.exit();
        throw new Error("Client is not running and can't be stopped.");
      }
      await disposeGate;
      this.exit();
      this.diagnostics = undefined;
    }

    exit() {
      this.process = false;
      this.state = State.Stopped;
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
  assert.equal(clients[0].process, false);
});

/** Lets pending work settle, then moves the mocked clock on by one second. */
async function elapse(t) {
  await new Promise(setImmediate);
  t.mock.timers.tick(1000);
  await new Promise(setImmediate);
}

test("a server that never answers blocks neither a restart nor deactivation", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const values = { "lsp.command": "/hanging" };
  const { clients, commands, events } = startWith(values, { hangingCommands: ["/hanging"] });

  const stillHanging = commands.get(RESTART)();
  await elapse(t);
  values["lsp.command"] = "/fixed";
  const fixed = commands.get(RESTART)();
  await elapse(t);
  await Promise.all([stillHanging, fixed]);
  assert.deepEqual(events, [
    "start /hanging",
    "dispose /hanging",
    "start /hanging",
    "dispose /hanging",
    "start /fixed",
  ]);
  assert.deepEqual(
    clients.map((client) => client.process),
    [false, false, true],
  );

  values["lsp.command"] = "/hanging";
  void commands.get(RESTART)();
  await new Promise(setImmediate);
  const deactivated = deactivate();
  await elapse(t);
  await deactivated;
  assert.deepEqual(events.slice(5), ["dispose /fixed", "start /hanging", "dispose /hanging"]);
});

for (const [behavior, hangingCommands] of [
  ["answers", []],
  ["never answers", ["/old"]],
]) {
  test(`a replaced client is stopped when its late server ${behavior}`, async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const values = { "lsp.command": "/old" };
    const hanging = [];
    const { clients, commands, started } = startWith(values, { hangingCommands: hanging });
    await started;

    // The server crashes. The client starts it again on its own, but the
    // process doesn't exist yet when the user restarts.
    hanging.push(...hangingCommands);
    let spawn;
    clients[0].exit();
    void clients[0].start(
      new Promise((resolve) => {
        spawn = resolve;
      }),
    );
    values["lsp.command"] = "/new";
    await commands.get(RESTART)();
    await elapse(t);
    spawn();
    await new Promise(setImmediate);
    assert.equal(clients[0].process, true);

    await elapse(t);
    assert.deepEqual(
      clients.map((client) => client.process),
      [false, true],
    );
  });
}
