import { execFileSync } from "node:child_process";
import { createWriteStream, existsSync, mkdirSync, readdirSync, rmSync, statSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const resources = join(root, "src-tauri", "resources");

async function latestZip(repo, match) {
  const response = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
    headers: { "User-Agent": "FluxTun", Accept: "application/vnd.github+json" },
  });
  if (!response.ok) {
    throw new Error(`${repo}: HTTP ${response.status}`);
  }
  const release = await response.json();
  const asset = (release.assets || []).find((item) => match(item.name));
  if (!asset) {
    throw new Error(`${repo}: zip not found in ${release.tag_name}`);
  }
  return { url: asset.browser_download_url, name: asset.name, tag: release.tag_name };
}

async function download(url, dest) {
  const response = await fetch(url, { headers: { "User-Agent": "FluxTun" } });
  if (!response.ok || !response.body) {
    throw new Error(`download failed: HTTP ${response.status}`);
  }
  await pipeline(Readable.fromWeb(response.body), createWriteStream(dest));
}

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, out);
    else out.push(path);
  }
  return out;
}

function extract(zip, dest) {
  mkdirSync(dest, { recursive: true });
  execFileSync("tar", ["-xf", zip, "-C", dest], { stdio: "inherit" });
}

async function take(repo, match, names) {
  const asset = await latestZip(repo, match);
  console.log(`${repo} ${asset.tag} ${asset.name}`);
  const work = join(tmpdir(), `fluxtun-${repo.replaceAll("/", "-")}`);
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  const zip = join(work, asset.name);
  await download(asset.url, zip);
  const unpacked = join(work, "out");
  extract(zip, unpacked);
  const files = walk(unpacked);
  for (const name of names) {
    const found = files.find((path) => basename(path).toLowerCase() === name.toLowerCase());
    const target = join(resources, name);
    if (!found) {
      if (existsSync(target)) {
        console.log(`  ${name} kept (not in this zip)`);
        continue;
      }
      throw new Error(`${asset.name} does not contain ${name}`);
    }
    copyFileSync(found, target);
    console.log(`  ${name}`);
  }
  rmSync(work, { recursive: true, force: true });
}

mkdirSync(resources, { recursive: true });

try {
  await take(
    "SagerNet/sing-box",
    (name) => /windows-amd64\.zip$/i.test(name) && !/legacy/i.test(name),
    ["sing-box.exe", "wintun.dll"],
  );
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  if (!existsSync(join(resources, "sing-box.exe")) || !existsSync(join(resources, "wintun.dll"))) {
    process.exit(1);
  }
  console.log("kept existing sing-box.exe and wintun.dll");
}

await take("XTLS/Xray-core", (name) => name === "Xray-windows-64.zip", ["xray.exe", "geoip.dat", "geosite.dat"]);
