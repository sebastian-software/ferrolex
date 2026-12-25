// Puts the dictionaries and their sources on the download server and checks what is there.
//
//   node scripts/publish-dictionary-archives.mjs missing <list>
//   node scripts/publish-dictionary-archives.mjs upload <list> <directory>
//   node scripts/publish-dictionary-archives.mjs verify <list>
//
// <list> is the output of `dictionary_archives list`, and <directory> has the files
// from `dictionary_archives build`. See docs/dictionary-fetching.md#as-a-zip-archive.
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

/** The archives of a list with locale, SHA-256, size, and address in each line. */
export function parseList(text) {
  const archives = text
    .trimEnd()
    .split("\n")
    .map((line) => {
      const [locale, sha256, bytes, url] = line.split("\t");
      const address = URL.canParse(url) ? new URL(url) : null;
      const name = address?.pathname.split("/").at(-1);
      if (
        !/^[A-Za-z]+(?:_[A-Z]+)?$/.test(locale) ||
        !/^[0-9a-f]{64}$/.test(sha256) ||
        !/^[1-9][0-9]*$/.test(bytes) ||
        !/^[A-Za-z0-9][A-Za-z0-9._-]*\.(?:zip|tar\.gz|tar\.bz2|tar\.xz)$/.test(name) ||
        // Nothing but the protocol, the server, and exactly this path.
        address.protocol !== "https:" ||
        url !== `${address.origin}/dictionaries/${locale}/${sha256.slice(0, 16)}/${name}`
      )
        throw new Error(`Invalid archive: ${line}`);
      return { name, sha256, bytes: Number(bytes), url };
    });
  // The files are next to each other in the directory for the upload.
  if (new Set(archives.map(({ name }) => name)).size !== archives.length)
    throw new Error("Two archives have the same name");
  return archives;
}

function matches({ sha256, bytes }, content) {
  return (
    content.length === bytes && createHash("sha256").update(content).digest("hex") === sha256
  );
}

const limits = () => ({ redirect: "error", signal: AbortSignal.timeout(120_000) });

/**
 * The archives that the public address does not serve. Another content than the listed one
 * is an error, because an address must never change its content.
 */
export async function findMissing(archives, fetchImpl = fetch) {
  const missing = [];
  for (const archive of archives) {
    let response;
    try {
      response = await fetchImpl(archive.url, limits());
    } catch (error) {
      console.error(`${archive.url}: ${error.cause?.message ?? error.message}`);
      missing.push(archive);
      continue;
    }
    if (!response.ok) {
      await response.body?.cancel();
      console.error(`${archive.url}: HTTP ${response.status}`);
      missing.push(archive);
    } else if (!matches(archive, Buffer.from(await response.arrayBuffer()))) {
      throw new Error(`${archive.url} serves another file`);
    }
  }
  return missing;
}

/**
 * Uploads the archives that are not in the storage yet. A file that is there is only
 * compared and never replaced, so the upload can be repeated at any time. The sources come
 * first, and the first error ends the upload. So no dictionary is there without its sources.
 */
export async function upload(archives, readArchive, { hostname, zone, accessKey }, fetchImpl = fetch) {
  if (
    !/^(?:[a-z0-9-]+\.)?storage\.bunnycdn\.com$/.test(hostname ?? "") ||
    !/^[a-z0-9-]+$/.test(zone ?? "") ||
    !accessKey
  )
    throw new Error("Set BUNNY_STORAGE_HOSTNAME, BUNNY_STORAGE_ZONE, and BUNNY_STORAGE_ACCESS_KEY");
  const headers = { AccessKey: accessKey };
  const uploaded = [];
  const isDictionary = ({ name }) => name.endsWith(".zip");
  for (const archive of [
    ...archives.filter((archive) => !isDictionary(archive)),
    ...archives.filter(isDictionary),
  ]) {
    const target = `https://${hostname}/${zone}${new URL(archive.url).pathname}`;
    const stored = async () => {
      const response = await fetchImpl(target, { headers, ...limits() });
      if (response.status === 404) {
        await response.body?.cancel();
        return null;
      }
      if (!response.ok) throw new Error(`Storage lookup failed: HTTP ${response.status}`);
      return Buffer.from(await response.arrayBuffer());
    };
    const existing = await stored();
    if (existing) {
      if (!matches(archive, existing))
        throw new Error(`The storage has another file for ${archive.name}`);
      continue;
    }
    const content = await readArchive(archive);
    if (!matches(archive, content))
      throw new Error(`${archive.name} does not match the list`);
    const response = await fetchImpl(target, {
      method: "PUT",
      headers: {
        ...headers,
        "Content-Type": "application/octet-stream",
        Checksum: archive.sha256.toUpperCase(),
      },
      body: content,
      ...limits(),
    });
    await response.body?.cancel();
    if (!response.ok) throw new Error(`Storage upload failed: HTTP ${response.status}`);
    const written = await stored();
    if (!written || !matches(archive, written))
      throw new Error(`The storage did not keep ${archive.name}`);
    uploaded.push(archive);
  }
  return uploaded;
}

async function main([command, list, directory]) {
  if (!list || !["missing", "upload", "verify"].includes(command) || (command === "upload" && !directory))
    throw new Error("usage: missing <list> | upload <list> <directory> | verify <list>");
  const archives = parseList(await readFile(list, "utf8"));
  if (command === "missing") {
    for (const { name } of await findMissing(archives)) console.log(name);
  } else if (command === "upload") {
    const file = ({ name }) => path.join(directory, name);
    const built = archives.filter((archive) => existsSync(file(archive)));
    const uploaded = await upload(built, (archive) => readFile(file(archive)), {
      hostname: process.env.BUNNY_STORAGE_HOSTNAME,
      zone: process.env.BUNNY_STORAGE_ZONE,
      accessKey: process.env.BUNNY_STORAGE_ACCESS_KEY,
    });
    console.log(`Uploaded ${uploaded.length} archives; ${built.length - uploaded.length} were there.`);
  } else {
    // The servers near us can remember for a moment that a file was missing.
    let missing = archives;
    for (let attempt = 1; missing.length > 0 && attempt <= 6; attempt++) {
      if (attempt > 1) await sleep(20_000);
      missing = await findMissing(missing);
    }
    if (missing.length > 0)
      throw new Error(`Not available: ${missing.map(({ name }) => name).join(", ")}`);
    console.log(`All ${archives.length} archives are available.`);
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main(process.argv.slice(2));
