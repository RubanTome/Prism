// Usage: node scripts/update-manifest.mjs https://example.com/folder
// Writes latest.json next to the signed installer: Prism reads it to find updates.
import { readFileSync, writeFileSync } from "node:fs";

const [folder] = process.argv.slice(2);
if (!folder) {
  console.error("Expected the address of the folder that serves the installer");
  process.exit(1);
}

const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const bundle = "target/release/bundle/nsis";
const installer = `Prism_${version}_x64-setup.exe`;
const signature = readFileSync(`${bundle}/${installer}.sig`, "utf8").trim();
const manifest = {
  version,
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": { signature, url: `${folder}/${installer}` } },
};
writeFileSync(`${bundle}/latest.json`, JSON.stringify(manifest, null, 2));
