// Generate signed per-platform Sparkle appcast XML feeds and SHA256SUMS for a release.
import { createHash, randomBytes } from "node:crypto";
import {
  copyFileSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { pathToFileURL } from "node:url";
import {
  publicKey,
  signBytes,
  signFeed,
  signingKey,
  verificationKey,
  verifyFeed,
} from "./update_signing.mjs";

export const DEFAULT_REPO = "lscho/lumen";
export const APP_NAME = "Lumen";
export const MIN_MACOS_VERSION = "13.0";

// Feed file names use `<os>-<rust ARCH>` so the Rust client can build its own feed name from
// std::env::consts::{OS, ARCH} without any special casing. Download archive names keep the
// historical `arm64`/`x64` labels produced by package_macos.sh.
export const PLATFORMS = [
  {
    key: "macos-aarch64",
    os: "macos",
    arch: "aarch64",
    feed: "appcast-macos-aarch64.xml",
    packages: [{ file: (v) => `Lumen-${v}-macos-arm64.zip`, installer: "app" }],
  },
  {
    key: "macos-x86_64",
    os: "macos",
    arch: "x86_64",
    feed: "appcast-macos-x86_64.xml",
    packages: [{ file: (v) => `Lumen-${v}-macos-x64.zip`, installer: "app" }],
  },
  {
    key: "windows-x86_64",
    os: "windows",
    arch: "x86_64",
    feed: "appcast-windows-x86_64.xml",
    packages: [{ file: (v) => `Lumen-${v}-windows-x64-setup.exe`, installer: "nsis" }],
  },
  {
    key: "linux-x86_64",
    os: "linux",
    arch: "x86_64",
    feed: "appcast-linux-x86_64.xml",
    packages: [{ file: (v) => `Lumen-${v}-linux-x86_64.AppImage`, installer: "appimage" }],
  },
];

export const channelBase = (repo) => `https://github.com/${repo}/releases/latest/download`;
export const downloadBase = (repo, version) => `https://github.com/${repo}/releases/download/v${version}`;
export const feedUrlFor = (repo, os, arch) => `${channelBase(repo)}/appcast-${os}-${arch}.xml`;

export function cargoVersion(root = fileURLToPath(new URL("..", import.meta.url))) {
  const toml = readFileSync(join(root, "Cargo.toml"), "utf8");
  const match = /^version = "([^"]+)"\r?$/m.exec(toml);
  if (!match) throw new Error("Could not read package version from Cargo.toml");
  return match[1];
}

export function assertVersion(value) {
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(value)) {
    throw new Error(`Expected a semver version such as 0.2.0, got "${value}"`);
  }
  return value;
}

function escapeXml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function cdata(value) {
  return `<![CDATA[${String(value).replaceAll("]]>", "]]]]><![CDATA[>")}]]>`;
}

export function buildAppcast({ version, platform, items, notes }) {
  const body = items
    .map((item) => {
      const minOs =
        platform.os === "macos"
          ? `      <sparkle:minimumSystemVersion>${MIN_MACOS_VERSION}</sparkle:minimumSystemVersion>\n`
          : "";
      return (
        "    <item>\n" +
        `      <title>${escapeXml(version)}</title>\n` +
        `      <sparkle:version>${escapeXml(version)}</sparkle:version>\n` +
        `      <sparkle:shortVersionString>${escapeXml(version)}</sparkle:shortVersionString>\n` +
        `      <description>${cdata(notes || `${APP_NAME} ${version}`)}</description>\n` +
        minOs +
        `      <enclosure url="${escapeXml(item.url)}" length="${item.length}" type="application/octet-stream" sparkle:os="${platform.os}" arch="${platform.arch}" installer="${item.installer}" sparkle:edSignature="${item.signature}"/>\n` +
        "    </item>\n"
      );
    })
    .join("");
  return (
    `<?xml version="1.0" encoding="utf-8"?>\n` +
    `<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">\n` +
    `  <channel>\n    <title>${APP_NAME}</title>\n${body}  </channel>\n</rss>`
  );
}

export function sha256Hex(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

/**
 * Copy release packages into outputDir, sign updater packages and feeds, and write SHA256SUMS.
 * When publicKeyPinned is non-empty, refuses to sign with a private key that does not match it.
 */
export function signUpdates({
  inputDir,
  outputDir,
  version,
  repo = process.env.LUMEN_UPDATE_REPO || DEFAULT_REPO,
  privateKeyBase64,
  publicKeyPinned = "",
  notes = "",
  allowPartial = false,
}) {
  version = assertVersion(version);
  const key = signingKey({ UPDATE_PRIVATE_KEY: privateKeyBase64 });
  const derivedPublic = publicKey(key);
  if (publicKeyPinned && publicKeyPinned.trim() !== derivedPublic) {
    throw new Error(
      `UPDATE_PRIVATE_KEY does not match the public key pinned in release/updates.pub (derived ${derivedPublic}, expected ${publicKeyPinned.trim()})`,
    );
  }

  mkdirSync(outputDir, { recursive: true });
  const verifyKey = verificationKey(derivedPublic);
  const baseUrl = downloadBase(repo, version);
  const feeds = [];
  const staged = new Set();

  for (const platform of PLATFORMS) {
    const items = [];
    for (const spec of platform.packages) {
      const name = spec.file(version);
      const from = join(inputDir, name);
      try {
        if (!statSync(from).isFile()) throw new Error("not a file");
      } catch {
        if (allowPartial) continue;
        throw new Error(`Missing release package for ${platform.key}: ${name}`);
      }
      if (staged.has(name)) throw new Error(`Duplicate staged package name: ${name}`);
      staged.add(name);
      const bytes = readFileSync(from);
      const to = join(outputDir, name);
      if (resolve(from) !== resolve(to)) copyFileSync(from, to);
      items.push({
        installer: spec.installer,
        url: `${baseUrl}/${encodeURIComponent(name)}`,
        length: bytes.length,
        signature: signBytes(bytes, key),
      });
    }
    if (items.length === 0) {
      if (allowPartial) continue;
      throw new Error(`No update packages found for ${platform.key}`);
    }
    const xml = buildAppcast({ version, platform, items, notes });
    const feed = signFeed(xml, key);
    if (!verifyFeed(Buffer.from(feed), verifyKey)) {
      throw new Error(`Self-verification failed for ${platform.feed}`);
    }
    writeFileSync(join(outputDir, platform.feed), feed, "utf8");
    feeds.push(platform.feed);
  }

  // Copy non-update download assets (DMG, portable zip, deb, LICENSE/notes if staged) into outputDir.
  const existingOutputs = new Set(readdirSync(outputDir));
  for (const name of readdirSync(inputDir).sort()) {
    const from = join(inputDir, name);
    if (!statSync(from).isFile()) continue;
    if (name.endsWith(".xml") || name === "SHA256SUMS") continue;
    if (existingOutputs.has(name)) continue;
    copyFileSync(from, join(outputDir, name));
  }

  const checksumFiles = readdirSync(outputDir)
    .filter((name) => name !== "SHA256SUMS" && statSync(join(outputDir, name)).isFile())
    .sort();
  const sums = checksumFiles
    .map((name) => `${sha256Hex(readFileSync(join(outputDir, name)))}  ${name}\n`)
    .join("");
  writeFileSync(join(outputDir, "SHA256SUMS"), sums, "utf8");

  return {
    version,
    repo,
    channelBase: channelBase(repo),
    publicKey: derivedPublic,
    feeds,
    files: [...checksumFiles, "SHA256SUMS"].sort(),
  };
}

function argValue(args, flag) {
  const index = args.indexOf(flag);
  return index >= 0 ? args[index + 1] : undefined;
}

function main() {
  const args = process.argv.slice(2);
  const root = fileURLToPath(new URL("..", import.meta.url));
  const inputDir = argValue(args, "--input");
  const outputDir = argValue(args, "--output");
  if (!inputDir || !outputDir) {
    throw new Error("Usage: node scripts/sign_updates.mjs --input <dir> --output <dir> [--version X.Y.Z] [--ephemeral-key]");
  }
  const version = argValue(args, "--version") || cargoVersion(root);
  const ephemeral = args.includes("--ephemeral-key");
  let privateKeyBase64 = (process.env.UPDATE_PRIVATE_KEY || "").trim();
  let publicKeyPinned = "";
  if (ephemeral) {
    privateKeyBase64 = randomBytes(32).toString("base64");
  } else {
    if (!privateKeyBase64) throw new Error("UPDATE_PRIVATE_KEY environment variable is required");
    const keyFile = argValue(args, "--public-key-file") || join(root, "release/updates.pub");
    publicKeyPinned = readFileSync(keyFile, "utf8").trim();
  }
  const notesFile = argValue(args, "--notes-file");
  const notes = notesFile ? readFileSync(notesFile, "utf8") : "";
  const repo = argValue(args, "--repo") || process.env.LUMEN_UPDATE_REPO || DEFAULT_REPO;
  const summary = signUpdates({
    inputDir: resolve(inputDir),
    outputDir: resolve(outputDir),
    version,
    repo,
    privateKeyBase64,
    publicKeyPinned,
    notes,
    allowPartial: args.includes("--allow-partial"),
  });
  process.stdout.write(`${JSON.stringify({ ...summary, ephemeral }, null, 2)}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
