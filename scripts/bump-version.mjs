#!/usr/bin/env node
// Usage: node scripts/bump-version.mjs [<version>]
// With a version: updates package.json, src-tauri/Cargo.toml and src-tauri/tauri.conf.json.
// Without: prints current versions and exits non-zero if they differ.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const files = {
  "package.json": join(root, "package.json"),
  "src-tauri/Cargo.toml": join(root, "src-tauri", "Cargo.toml"),
  "src-tauri/tauri.conf.json": join(root, "src-tauri", "tauri.conf.json"),
};

const SEMVER =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+([0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?$/;

// Matches `version = "x"` only inside the [package] table.
const CARGO_PACKAGE_VERSION = /(\[package\][^[]*?\r?\n\s*version\s*=\s*")([^"]*)(")/;
const JSON_VERSION = /^(\s*"version"\s*:\s*")([^"]*)(")/m;

const patterns = {
  "package.json": JSON_VERSION,
  "src-tauri/Cargo.toml": CARGO_PACKAGE_VERSION,
  "src-tauri/tauri.conf.json": JSON_VERSION,
};

function readVersion(name) {
  const match = readFileSync(files[name], "utf8").match(patterns[name]);
  if (!match) throw new Error(`Could not find a version in ${name}`);
  return match[2];
}

const next = process.argv[2];

if (next === undefined) {
  const versions = Object.keys(files).map((name) => [name, readVersion(name)]);
  for (const [name, version] of versions) console.log(`${name}: ${version}`);
  if (new Set(versions.map(([, v]) => v)).size !== 1) {
    console.error("Version mismatch between files.");
    process.exit(1);
  }
} else {
  if (!SEMVER.test(next)) {
    console.error(`Invalid semver version: ${next}`);
    process.exit(1);
  }
  for (const name of Object.keys(files)) {
    const content = readFileSync(files[name], "utf8");
    writeFileSync(files[name], content.replace(patterns[name], `$1${next}$3`));
    console.log(`${name}: ${next}`);
  }
}
