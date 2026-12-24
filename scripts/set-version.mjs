// Usage: node scripts/set-version.mjs 0.2.0
// Writes the version everywhere it is stored, lock files included.
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  console.error("Expected a version such as 0.2.0");
  process.exit(1);
}

const manifest = readFileSync("Cargo.toml", "utf8");
const updated = manifest.replace(/^version = ".*"$/m, `version = "${version}"`);
writeFileSync("Cargo.toml", updated);

execSync(`npm version ${version} --no-git-tag-version --allow-same-version`, { stdio: "inherit" });
execSync("cargo update --workspace --offline", { stdio: "inherit" });
