// Builds the Windows release: dismantlr.exe, the MCP server (dismantlr-mcp.exe, which Tauri bundles
// as the package's second program) and the installers.
//
//   npm run release
//
// Rust embeds the source paths of its crates in compiled programs (panic messages). They are
// remapped here, so the exes hold no path from the machine that built them (user name included).
import { execFileSync } from "node:child_process";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const app = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repo = resolve(app, "..");
const cargoHome = process.env.CARGO_HOME || join(homedir(), ".cargo");

// Later remaps win, so the most specific prefixes come last.
const remaps = [
  [homedir(), "~"],
  [join(cargoHome, "registry", "src"), "crates"],
  [repo, "dismantlr"],
];
const flags = [process.env.CARGO_ENCODED_RUSTFLAGS, ...remaps.map(([from, to]) => `--remap-path-prefix=${from}=${to}`)]
  .filter(Boolean)
  .join("\x1f");

// A target folder of its own: the remapped flags would otherwise rebuild everything that dev builds
// use, and a dismantlr-mcp.exe in target/release may be locked by MCP clients that are running.
const targetDir = join(app, "src-tauri", "target", "dist");
const env = { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags, CARGO_TARGET_DIR: targetDir };
delete env.RUSTFLAGS;

const run = (cmd, args) => execFileSync(cmd, args, { cwd: app, env, stdio: "inherit", shell: process.platform === "win32" });

// Tauri embeds the window icon at compile time without telling Cargo, so a changed icon would be
// missed; recompiling just this crate (not its dependencies) keeps every release up to date.
run("cargo", ["clean", "--release", "-p", "dismantlr", "--manifest-path", "src-tauri/Cargo.toml"]);
run("npx", ["tauri", "build", "--config", "src-tauri/tauri.release.conf.json"]);
console.log(`\nInstallers: ${join(targetDir, "release", "bundle")}`);
