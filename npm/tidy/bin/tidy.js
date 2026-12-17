#!/usr/bin/env node
"use strict";

// Thin launcher: runs the prebuilt tidy binary from the platform package
// npm installed alongside this one (via optionalDependencies).

const { spawnSync } = require("node:child_process");
const path = require("node:path");

function isMusl() {
  if (process.platform !== "linux") return false;
  try {
    const report = process.report && process.report.getReport();
    const header = report && (typeof report === "string" ? JSON.parse(report) : report).header;
    return !(header && header.glibcVersionRuntime);
  } catch {
    return false;
  }
}

function packageName() {
  const { platform, arch } = process;
  const suffix = isMusl() ? "-musl" : "";
  return `@izaakwhite/tidy-${platform}-${arch}${suffix}`;
}

function binaryPath() {
  const pkg = packageName();
  const exe = process.platform === "win32" ? "tidy.exe" : "tidy";
  try {
    const pkgJson = require.resolve(`${pkg}/package.json`);
    return path.join(path.dirname(pkgJson), "bin", exe);
  } catch {
    // glibc package as a fallback on Linux if the musl one isn't present, and vice versa.
    if (process.platform === "linux") {
      const alt = pkg.endsWith("-musl") ? pkg.slice(0, -5) : `${pkg}-musl`;
      try {
        return path.join(path.dirname(require.resolve(`${alt}/package.json`)), "bin", exe);
      } catch {}
    }
    console.error(
      `tidy: no prebuilt binary for ${process.platform}-${process.arch} (expected package ${pkg}).\n` +
        `Supported: win32-x64, darwin-arm64, darwin-x64, linux-x64 (glibc/musl).\n` +
        `If you installed with --no-optional / --omit=optional, reinstall without it,\n` +
        `or install from source: cargo install --git https://github.com/izaakwhite/tidy`
    );
    process.exit(2);
  }
}

const result = spawnSync(binaryPath(), process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error(`tidy: failed to run binary: ${result.error.message}`);
  process.exit(2);
}
if (result.signal) process.kill(process.pid, result.signal);
process.exit(result.status ?? 1);
