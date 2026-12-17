#!/usr/bin/env node
// Builds the npm packages from release archives.
//
//   node npm/build-packages.mjs <version> <dist-dir> <out-dir>
//
// <dist-dir> holds the release archives (tidy-v<version>-<target>.tar.gz / .zip).
// Writes one platform package per target plus the main @izaakwhite/tidy package
// into <out-dir>, each ready for `npm publish`.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..");
const [version, distDir, outDir] = process.argv.slice(2);
if (!version || !distDir || !outDir) {
  console.error("usage: build-packages.mjs <version> <dist-dir> <out-dir>");
  process.exit(1);
}
const ver = version.replace(/^v/, "");

const targets = [
  { target: "x86_64-pc-windows-msvc", os: "win32", cpu: "x64", ext: "zip", exe: "tidy.exe" },
  { target: "aarch64-apple-darwin", os: "darwin", cpu: "arm64", ext: "tar.gz", exe: "tidy" },
  { target: "x86_64-apple-darwin", os: "darwin", cpu: "x64", ext: "tar.gz", exe: "tidy" },
  { target: "x86_64-unknown-linux-gnu", os: "linux", cpu: "x64", libc: "glibc", ext: "tar.gz", exe: "tidy" },
  { target: "x86_64-unknown-linux-musl", os: "linux", cpu: "x64", libc: "musl", ext: "tar.gz", exe: "tidy" },
];

fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });

const optionalDependencies = {};

for (const t of targets) {
  const name = `@izaakwhite/tidy-${t.os}-${t.cpu}${t.libc === "musl" ? "-musl" : ""}`;
  const archive = path.join(distDir, `tidy-v${ver}-${t.target}.${t.ext}`);
  if (!fs.existsSync(archive)) throw new Error(`missing release archive: ${archive}`);

  const pkgDir = path.join(outDir, name.replace("@izaakwhite/", ""));
  const binDir = path.join(pkgDir, "bin");
  const tmp = path.join(outDir, `.extract-${t.target}`);
  fs.mkdirSync(binDir, { recursive: true });
  fs.mkdirSync(tmp, { recursive: true });

  if (t.ext === "zip") {
    // unzip on Linux/macOS CI; bsdtar (Windows tar.exe) reads zips too.
    try {
      execFileSync("unzip", ["-q", archive, "-d", tmp], { stdio: "ignore" });
    } catch {
      execFileSync("tar", ["-xf", archive, "-C", tmp]);
    }
  } else execFileSync("tar", ["xzf", archive, "-C", tmp]);

  const src = path.join(tmp, `tidy-v${ver}-${t.target}`, t.exe);
  fs.copyFileSync(src, path.join(binDir, t.exe));
  fs.chmodSync(path.join(binDir, t.exe), 0o755);
  fs.rmSync(tmp, { recursive: true, force: true });

  const pkg = {
    name,
    version: ver,
    description: `${t.target} binary for @izaakwhite/tidy`,
    license: "MIT",
    repository: { type: "git", url: "git+https://github.com/izaakwhite/tidy.git" },
    os: [t.os],
    cpu: [t.cpu],
    ...(t.libc ? { libc: [t.libc] } : {}),
    files: [`bin/${t.exe}`],
    preferUnplugged: true,
  };
  fs.writeFileSync(path.join(pkgDir, "package.json"), JSON.stringify(pkg, null, 2) + "\n");
  fs.writeFileSync(
    path.join(pkgDir, "README.md"),
    `# ${name}\n\nPlatform binary for [@izaakwhite/tidy](https://www.npmjs.com/package/@izaakwhite/tidy). Install that package instead.\n`
  );
  optionalDependencies[name] = ver;
  console.log(`built ${name}@${ver}`);
}

// Main package
const mainSrc = path.join(here, "tidy");
const mainOut = path.join(outDir, "tidy");
fs.cpSync(mainSrc, mainOut, { recursive: true });
fs.copyFileSync(path.join(root, "README.md"), path.join(mainOut, "README.md"));
fs.copyFileSync(path.join(root, "LICENSE"), path.join(mainOut, "LICENSE"));
const mainPkgPath = path.join(mainOut, "package.json");
const mainPkg = JSON.parse(fs.readFileSync(mainPkgPath, "utf8"));
mainPkg.version = ver;
mainPkg.optionalDependencies = optionalDependencies;
fs.writeFileSync(mainPkgPath, JSON.stringify(mainPkg, null, 2) + "\n");
console.log(`built @izaakwhite/tidy@${ver}`);
