// Sparkle-compatible Ed25519 update signing helpers (pure Node.js, no external packages).
// Private key format: base64 of a 32-byte Ed25519 seed (44 characters ending with '=').
// Public key format:  base64 of the 32-byte raw Ed25519 public key.
import { createPrivateKey, createPublicKey, sign, verify } from "node:crypto";

export const PRIVATE_KEY_ENV = "UPDATE_PRIVATE_KEY";
export const PUBLIC_KEY_ENV = "UPDATE_PUBLIC_KEY";

const PKCS8_ED25519_PREFIX = Buffer.from("302e020100300506032b657004220420", "hex");
const SPKI_ED25519_PREFIX = Buffer.from("302a300506032b6570032100", "hex");
const BASE64_SEED = /^[A-Za-z0-9+/]{43}=$/;

export function signingKey(env = process.env) {
  const encoded = (env[PRIVATE_KEY_ENV] ?? "").trim();
  if (!BASE64_SEED.test(encoded)) {
    throw new Error(
      `${PRIVATE_KEY_ENV} must be a base64-encoded 32-byte Ed25519 seed (44 chars ending with '=', got length ${encoded.length})`,
    );
  }
  const seed = Buffer.from(encoded, "base64");
  if (seed.length !== 32 || seed.toString("base64") !== encoded) {
    throw new Error(`Invalid base64 in ${PRIVATE_KEY_ENV}`);
  }
  return createPrivateKey({
    key: Buffer.concat([PKCS8_ED25519_PREFIX, seed]),
    format: "der",
    type: "pkcs8",
  });
}

export function publicKey(privateKey) {
  return createPublicKey(privateKey)
    .export({ format: "der", type: "spki" })
    .subarray(-32)
    .toString("base64");
}

export function verificationKey(encoded) {
  const text = (encoded ?? "").trim();
  if (!BASE64_SEED.test(text)) {
    throw new Error("Update public key must be a base64-encoded 32-byte Ed25519 key");
  }
  const bytes = Buffer.from(text, "base64");
  if (bytes.length !== 32) throw new Error("Invalid update public key length");
  return createPublicKey({
    key: Buffer.concat([SPKI_ED25519_PREFIX, bytes]),
    format: "der",
    type: "spki",
  });
}

export function signBytes(bytes, key) {
  const signature = sign(null, bytes, key);
  if (!verify(null, bytes, createPublicKey(key), signature)) {
    throw new Error("Update signature self-verification failed");
  }
  return signature.toString("base64");
}

export function signFeed(xml, key) {
  const text = xml.endsWith("\n") ? xml : `${xml}\n`;
  const bytes = Buffer.from(text, "utf8");
  return `${text}<!-- sparkle-signatures:\nedSignature: ${signBytes(bytes, key)}\nlength: ${bytes.length}\n-->\n`;
}

export function verifyFeed(feed, key) {
  const bytes = Buffer.isBuffer(feed) ? feed : Buffer.from(feed);
  const marker = Buffer.from("<!-- sparkle-signatures:");
  let at = -1;
  for (let i = bytes.length - marker.length; i >= 0; i--) {
    if (bytes.subarray(i, i + marker.length).equals(marker)) {
      at = i;
      break;
    }
  }
  if (at < 0) return false;
  const block = bytes.subarray(at).toString("utf8");
  const end = block.indexOf("-->");
  if (end < 0) return false;
  const body = block.slice(0, end);
  const length = Number(/^length: (\d+)\s*$/m.exec(body)?.[1]);
  const signature = /^edSignature: ([A-Za-z0-9+/=]+)\s*$/m.exec(body)?.[1];
  if (!Number.isSafeInteger(length) || length < 0 || length > at || !signature) return false;
  try {
    return verify(null, bytes.subarray(0, length), key, Buffer.from(signature, "base64"));
  } catch {
    return false;
  }
}
