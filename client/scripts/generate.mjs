// Generates the TypeScript of ../contract/session.ws into src/generated, which is not checked in. `npm ci` and the
// commands that read it run this first (package.json). It does nothing while the output is up to date, so a running
// dev server does not reload when another command starts.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const path = (relative) => fileURLToPath(new URL(relative, import.meta.url));

const wirespec = path("../node_modules/@flock/wirespec");
const generated = path("../src/generated");
const stamp = `${generated}/.inputs`;

const inputs = [path("../../contract/session.ws"), `${wirespec}/package.json`, path("generate.mjs"), path("patch-generated.mjs")];
const hash = inputs.reduce((sum, file) => sum.update(readFileSync(file)), createHash("sha256")).digest("hex");

if (!existsSync(stamp) || readFileSync(stamp, "utf8") !== hash) {
  rmSync(generated, { recursive: true, force: true });
  const args = ["compile", "-i", path("../../contract"), "-o", generated, "-l", "TypeScript", "--shared"];
  execFileSync(process.execPath, [`${wirespec}/wirespec-bin.mjs`, ...args], { stdio: ["ignore", "ignore", "inherit"] });
  await import("./patch-generated.mjs");
  writeFileSync(stamp, hash);
}
