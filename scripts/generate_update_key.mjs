// Generate a dedicated Ed25519 update keypair for Lumen.
// Public key is written to release/updates.pub; private key (base64 32-byte seed) is written
// outside the repository with mode 0600 and never printed to stdout.
import { randomBytes } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { publicKey, signingKey } from "./update_signing.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const args = process.argv.slice(2);
const outIndex = args.indexOf("--private-out");
const privateOut = outIndex >= 0 && args[outIndex + 1]
  ? resolve(args[outIndex + 1])
  : join(homedir(), ".lumen-update-private-key");
const force = args.includes("--force");

const seed = randomBytes(32).toString("base64");
const derivedPublic = publicKey(signingKey({ UPDATE_PRIVATE_KEY: seed }));

writeFileSync(privateOut, `${seed}\n`, { mode: 0o600, flag: force ? "w" : "wx" });
mkdirSync(join(root, "release"), { recursive: true });
writeFileSync(join(root, "release/updates.pub"), `${derivedPublic}\n`, "utf8");

console.log("Lumen 更新密钥对已生成：");
console.log(`  公钥（已写入 release/updates.pub，可公开）：${derivedPublic}`);
console.log(`  私钥文件（权限 0600，切勿提交 git）：${privateOut}`);
console.log("下一步：");
console.log(`  1. 复制私钥内容：cat "${privateOut}"`);
console.log("  2. 粘贴到 GitHub 仓库 Settings → Secrets and variables → Actions → Secrets，名称填 UPDATE_PRIVATE_KEY。");
console.log("  3. 将私钥备份到密码管理器后删除该临时文件；后续发版必须一直使用同一把私钥。");
