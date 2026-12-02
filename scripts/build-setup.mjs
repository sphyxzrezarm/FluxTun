import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const appTarget = join(root, "src-tauri", "target");
const uninstallTarget = join(root, "uninstaller", "src-tauri", "target");
const setupTarget = join(root, "setup", "src-tauri", "target");
const payload = join(root, "setup", "src-tauri", "payload");

function run(command, args, env = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: "inherit",
    env: { ...process.env, ...env },
  });
  if (result.error) {
    console.error(result.error.message);
    process.exit(1);
  }
  if (result.status !== 0) process.exit(result.status ?? 1);
}

function cargo(manifest, targetDir, extra = []) {
  run("cargo", ["build", "--release", "--manifest-path", manifest, "--target-dir", targetDir, ...extra], {
    CARGO_TARGET_DIR: targetDir,
  });
}

console.log("1/4 fluxtun.exe");
run(process.execPath, [join(root, "node_modules", "typescript", "lib", "tsc.js"), "--noEmit"]);
run(process.execPath, [join(root, "node_modules", "vite", "bin", "vite.js"), "build"]);
cargo(join(root, "src-tauri", "Cargo.toml"), appTarget, ["--features", "custom-protocol"]);

console.log("2/4 uninstall.exe");
run(process.execPath, [join(root, "node_modules", "typescript", "lib", "tsc.js"), "-p", "uninstaller/tsconfig.json", "--noEmit"]);
run(process.execPath, [join(root, "node_modules", "vite", "bin", "vite.js"), "build", "--config", "uninstaller/vite.config.ts"]);
cargo(join(root, "uninstaller", "src-tauri", "Cargo.toml"), uninstallTarget, ["--features", "custom-protocol"]);

console.log("3/4 payload and installer frontend");
mkdirSync(payload, { recursive: true });
const files = [
  [join(appTarget, "release", "fluxtun.exe"), join(payload, "fluxtun.exe")],
  [join(uninstallTarget, "release", "uninstall.exe"), join(payload, "uninstall.exe")],
  [join(root, "src-tauri", "resources", "sing-box.exe"), join(payload, "sing-box.exe")],
  [join(root, "src-tauri", "resources", "wintun.dll"), join(payload, "wintun.dll")],
  [join(root, "src-tauri", "resources", "xray.exe"), join(payload, "xray.exe")],
  [join(root, "src-tauri", "resources", "geoip.dat"), join(payload, "geoip.dat")],
  [join(root, "src-tauri", "resources", "geosite.dat"), join(payload, "geosite.dat")],
];
for (const [from, to] of files) {
  if (!existsSync(from)) {
    console.error(`missing ${from}`);
    process.exit(1);
  }
  cpSync(from, to);
}

run(process.execPath, [join(root, "node_modules", "typescript", "lib", "tsc.js"), "-p", "setup/tsconfig.json", "--noEmit"]);
run(process.execPath, [join(root, "node_modules", "vite", "bin", "vite.js"), "build", "--config", "setup/vite.config.ts"]);

console.log("4/4 FluxTun-Setup.exe");
cargo(join(root, "setup", "src-tauri", "Cargo.toml"), setupTarget, ["--features", "custom-protocol"]);

const built = join(setupTarget, "release", "fluxtun-setup.exe");
if (!existsSync(built)) {
  console.error(`missing ${built}`);
  process.exit(1);
}
const outDir = join(root, "dist-setup");
mkdirSync(outDir, { recursive: true });
const out = join(outDir, "FluxTun-Setup.exe");
cpSync(built, out);
const size = statSync(out).size;
console.log(`${out} (${size} bytes)`);
