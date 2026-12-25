// Completes the npm packages that `napi create-npm-dirs` starts in `npm/`.
//
// It adds the license files to the package of every platform and creates `npm/root`, the
// package that users install. Only that copy depends on the platform packages. The
// manifest in the repository cannot, because npm has them only after a release, and then
// they no longer match the lockfile.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = resolve(packageRoot, "../..");
const npmRoot = join(packageRoot, "npm");
const stagedRoot = join(npmRoot, "root");
const licenses = ["LICENSE", "NOTICE"];

const readManifest = (directory) =>
  JSON.parse(readFileSync(join(directory, "package.json"), "utf8"));
const writeManifest = (directory, manifest) =>
  writeFileSync(join(directory, "package.json"), `${JSON.stringify(manifest, null, 2)}\n`);
const addLicenses = (directory) => {
  for (const license of licenses) cpSync(join(workspaceRoot, license), join(directory, license));
};

rmSync(stagedRoot, { force: true, recursive: true });
const root = readManifest(packageRoot);
for (const field of ["private", "scripts", "devDependencies"]) delete root[field];

const optionalDependencies = {};
for (const platform of readdirSync(npmRoot).toSorted()) {
  const directory = join(npmRoot, platform);
  const manifest = readManifest(directory);
  if (manifest.version !== root.version) {
    throw new Error(`${manifest.name} has version ${manifest.version}, not ${root.version}`);
  }
  manifest.files = [...new Set([...manifest.files, ...licenses])];
  manifest.publishConfig = { ...manifest.publishConfig, provenance: true };
  writeManifest(directory, manifest);
  addLicenses(directory);
  optionalDependencies[manifest.name] = manifest.version;
}
if (Object.keys(optionalDependencies).length !== root.napi.targets.length) {
  throw new Error("npm/ does not have one package for every target");
}

mkdirSync(stagedRoot);
for (const file of root.files.filter((name) => !licenses.includes(name))) {
  cpSync(join(packageRoot, file), join(stagedRoot, file));
}
addLicenses(stagedRoot);
writeManifest(stagedRoot, { ...root, optionalDependencies });
