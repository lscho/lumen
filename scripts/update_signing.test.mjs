import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { createHash, randomBytes } from "node:crypto";
import {
  publicKey,
  signBytes,
  signFeed,
  signingKey,
  verificationKey,
  verifyFeed,
} from "./update_signing.mjs";
import { PLATFORMS, signUpdates } from "./sign_updates.mjs";

test("publicKey derives RFC 8032 Ed25519 test vector 1 public key", () => {
  const seedHex = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
  const pubHex = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
  const key = signingKey({ UPDATE_PRIVATE_KEY: Buffer.from(seedHex, "hex").toString("base64") });
  assert.equal(publicKey(key), Buffer.from(pubHex, "hex").toString("base64"));
});

test("signingKey rejects malformed seeds and legacy 96-byte exports", () => {
  for (const bad of [
    "",
    "abc",
    "A".repeat(44),
    randomBytes(96).toString("base64"),
    `-----BEGIN PRIVATE KEY-----\n${randomBytes(32).toString("base64")}\n-----END PRIVATE KEY-----`,
    `${randomBytes(32).toString("base64")}\n${randomBytes(32).toString("base64")}`,
  ]) {
    assert.throws(() => signingKey({ UPDATE_PRIVATE_KEY: bad }), /UPDATE_PRIVATE_KEY|base64/i);
  }
});

test("signBytes and feed signing detect any tampering", () => {
  const key = signingKey({ UPDATE_PRIVATE_KEY: randomBytes(32).toString("base64") });
  const verifyKey = verificationKey(publicKey(key));
  const message = Buffer.from("lumen update payload");
  const sig = Buffer.from(signBytes(message, key), "base64");
  assert.equal(sig.length, 64);

  const feed = signFeed("<rss><channel>你好</channel></rss>", key);
  assert.ok(verifyFeed(Buffer.from(feed, "utf8"), verifyKey));
  const tampered = Buffer.from(feed.replace("你好", "再见"), "utf8");
  assert.equal(verifyFeed(tampered, verifyKey), false);
  assert.equal(verifyFeed("unsigned xml", verifyKey), false);

  const feedNoNewline = signFeed("<rss/>", key);
  assert.ok(verifyFeed(Buffer.from(feedNoNewline), verifyKey));
});

test("signUpdates produces signed appcasts, SHA256SUMS, and rejects wrong private key", () => {
  const root = mkdtempSync(join(tmpdir(), "lumen-sign-test-"));
  try {
    const input = join(root, "in");
    const output = join(root, "out");
    mkdirSync(input, { recursive: true });
    const version = "0.2.0-beta.1";
    writeFileSync(
      join(input, `Lumen-${version}-macos-arm64.dmg`),
      Buffer.from("fake dmg arm64"),
    );
    for (const platform of PLATFORMS) {
      for (const spec of platform.packages) {
        writeFileSync(join(input, spec.file(version)), randomBytes(4096));
      }
    }
    const privateKeyBase64 = randomBytes(32).toString("base64");
    const pub = publicKey(signingKey({ UPDATE_PRIVATE_KEY: privateKeyBase64 }));
    const summary = signUpdates({
      inputDir: input,
      outputDir: output,
      version,
      repo: "lscho/lumen",
      privateKeyBase64,
      publicKeyPinned: pub,
      notes: "测试更新说明 & 包含特殊字符",
    });
    assert.equal(summary.feeds.length, 4);
    assert.ok(summary.files.includes("Lumen-0.2.0-beta.1-macos-arm64.dmg"));
    assert.ok(summary.files.includes("SHA256SUMS"));

    const verifyKey = verificationKey(pub);
    for (const feedName of summary.feeds) {
      const feedBytes = readFileSync(join(output, feedName));
      assert.ok(verifyFeed(feedBytes, verifyKey), `${feedName} signature must verify`);
      const text = feedBytes.toString("utf8");
      assert.ok(text.includes(`<sparkle:shortVersionString>${version}</sparkle:shortVersionString>`));
      assert.ok(text.includes("releases/download/v0.2.0-beta.1/"));
    }

    // SHA256SUMS matches every file in outputDir.
    const sums = readFileSync(join(output, "SHA256SUMS"), "utf8").trim().split("\n");
    assert.equal(sums.length, summary.files.length - 1);
    for (const line of sums) {
      const [hash, name] = line.split("  ");
      const actual = createHash("sha256").update(readFileSync(join(output, name))).digest("hex");
      assert.equal(hash, actual);
    }

    // Wrong private key is rejected before signing anything.
    assert.throws(
      () =>
        signUpdates({
          inputDir: input,
          outputDir: join(root, "out2"),
          version,
          privateKeyBase64: randomBytes(32).toString("base64"),
          publicKeyPinned: pub,
        }),
      /does not match/,
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
