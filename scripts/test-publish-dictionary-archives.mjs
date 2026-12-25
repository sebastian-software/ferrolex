import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";

import { findMissing, parseList, upload } from "./publish-dictionary-archives.mjs";

const content = Buffer.from("archive");
const sha256 = createHash("sha256").update(content).digest("hex");
const url = `https://assets.example/dictionaries/de_DE/${sha256.slice(0, 16)}/de_DE.zip`;
const line = ["de_DE", sha256, content.length, url].join("\t");
const [archive] = parseList(`${line}\n`);
const access = { hostname: "storage.bunnycdn.com", zone: "example", accessKey: "synthetic" };

/** A server that keeps files by their path. */
function server(files = new Map()) {
  const requests = [];
  const fetchImpl = async (address, { method = "GET", body, headers, redirect } = {}) => {
    const { hostname, pathname } = new URL(address);
    // A redirect could send the access key or an archive to another server.
    assert.equal(redirect, "error");
    requests.push(`${method} ${hostname}`);
    if (hostname === access.hostname) assert.equal(headers.AccessKey, access.accessKey);
    else assert.equal(headers, undefined);
    if (method === "PUT") {
      const checksum = createHash("sha256").update(body).digest("hex").toUpperCase();
      assert.equal(headers.Checksum, checksum);
      files.set(pathname, body);
      return new Response(null, { status: 201 });
    }
    return files.has(pathname)
      ? new Response(files.get(pathname))
      : new Response(null, { status: 404 });
  };
  return { files, requests, fetchImpl };
}

const stored = `/example${new URL(url).pathname}`;

test("a list line needs a digest that is part of the address", () => {
  assert.deepEqual(archive, { name: "de_DE.zip", sha256, bytes: content.length, url });
  for (const invalid of [
    "",
    line.replace("de_DE/", "../"),
    line.replace(sha256, sha256.toUpperCase()),
    line.replace(sha256, "0".repeat(64)),
    line.replace(`\t${content.length}\t`, "\t0\t"),
    line.replace(`\t${content.length}\t`, "\t1.5\t"),
    line.replaceAll("de_DE", "de[DE"),
    line.replace("https:", "http:"),
    line.replace("/dictionaries/", "/other/dictionaries/"),
    line.replace("https://", "https://user@"),
    line.replace("de_DE.zip", ""),
    line.replace("de_DE.zip", "de_DE.html"),
    line.replace("de_DE.zip", ".zip"),
    line.replace("de_DE.zip", "a%2Fb.zip"),
    line.replace("de_DE.zip", "other/de_DE.zip"),
    `${line}?download`,
  ])
    assert.throws(() => parseList(invalid), /Invalid archive/, invalid);
});

test("a list also has the archives with the sources, and every name once", () => {
  const source = line.replace("de_DE.zip", "igerman98-20161207.tar.bz2");
  assert.deepEqual(
    parseList(`${line}\n${source}\n`).map(({ name }) => name),
    ["de_DE.zip", "igerman98-20161207.tar.bz2"],
  );
  assert.throws(() => parseList(`${line}\n${line}\n`), /same name/);
});

test("archives that are not served are missing", async () => {
  const path = new URL(url).pathname;
  assert.deepEqual(await findMissing([archive], server().fetchImpl), [archive]);
  assert.deepEqual(await findMissing([archive], server(new Map([[path, content]])).fetchImpl), []);
  const unreachable = async () => {
    throw new TypeError("fetch failed");
  };
  assert.deepEqual(await findMissing([archive], unreachable), [archive]);
  const changed = server(new Map([[path, Buffer.from("changed")]]));
  await assert.rejects(findMissing([archive], changed.fetchImpl), /serves another file/);
});

test("an upload writes a new file once and reads it back", async () => {
  const { files, requests, fetchImpl } = server();
  assert.deepEqual(await upload([archive], async () => content, access, fetchImpl), [archive]);
  assert.deepEqual(files.get(stored), content);
  assert.deepEqual(
    requests.map((request) => request.split(" ")[0]),
    ["GET", "PUT", "GET"],
  );
  assert.deepEqual(await upload([archive], async () => content, access, fetchImpl), []);
  assert.equal(requests.length, 4);
});

test("a dictionary is only uploaded after its sources", async () => {
  const [source] = parseList(line.replace("de_DE.zip", "igerman98-20161207.tar.bz2"));
  const working = server();
  assert.deepEqual(
    await upload([archive, source], async () => content, access, working.fetchImpl),
    [source, archive],
  );

  const { files, fetchImpl } = server();
  const failing = async (address, options) =>
    options.method === "PUT" && address.endsWith(source.name)
      ? new Response(null, { status: 503 })
      : fetchImpl(address, options);
  await assert.rejects(
    upload([archive, source], async () => content, access, failing),
    /HTTP 503/,
  );
  assert.equal(files.size, 0);
});

test("an upload never replaces a file", async () => {
  const { files, requests, fetchImpl } = server(new Map([[stored, Buffer.from("changed")]]));
  await assert.rejects(upload([archive], async () => content, access, fetchImpl), /another file/);
  assert.equal(files.get(stored).toString(), "changed");
  assert.equal(requests.length, 1);
});

test("an upload rejects wrong archives, incomplete writes, and other servers", async () => {
  const wrong = server();
  await assert.rejects(
    upload([archive], async () => Buffer.from("other"), access, wrong.fetchImpl),
    /does not match the list/,
  );
  assert.equal(wrong.files.size, 0);

  const lossy = async (address, options) =>
    options?.method === "PUT"
      ? new Response(null, { status: 201 })
      : new Response(null, { status: 404 });
  await assert.rejects(upload([archive], async () => content, access, lossy), /did not keep/);

  const failing = async () => new Response(null, { status: 500 });
  await assert.rejects(upload([archive], async () => content, access, failing), /HTTP 500/);
  for (const change of [
    { hostname: "storage.example" },
    { hostname: "evil.test/storage.bunnycdn.com" },
    { zone: "../other" },
    { accessKey: "" },
  ])
    await assert.rejects(
      upload([archive], async () => content, { ...access, ...change }, failing),
      /Set BUNNY_STORAGE_HOSTNAME/,
    );
});
