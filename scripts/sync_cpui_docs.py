#!/usr/bin/env python3
"""将 CPUI 官方文档、示例与锁定版本源码缓存到 docs/cpui/，并生成 API_INDEX.md。

默认版本取自项目 Cargo.lock（保证文档与 cargo check 实际编译的版本一致）。
用法：
    python3 scripts/sync_cpui_docs.py                 # 按 Cargo.lock 同步 cpui 与 cpui-icons
    python3 scripts/sync_cpui_docs.py --version 0.3.0 # 手动指定 cpui 版本（升级评估用）
"""

from __future__ import annotations

import argparse
import io
import json
import pathlib
import re
import shutil
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEST = ROOT / "docs" / "cpui"
REPO_TARBALL = "https://codeload.github.com/DEEIX-AI/cpui/tar.gz/refs/tags/{tag}"
CRATE_DOWNLOAD = "https://crates.io/api/v1/crates/{name}/{version}/download"


def locked_version(name: str) -> str | None:
    lock = ROOT / "Cargo.lock"
    if not lock.exists():
        return None
    text = lock.read_text(encoding="utf-8")
    for block in text.split("[[package]]")[1:]:
        m = re.search(r'^name = "' + re.escape(name) + r'"', block, re.M)
        v = re.search(r'^version = "([^"]+)"', block, re.M)
        if m and v:
            return v.group(1)
    return None


def download_bytes(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "cpui-docs-sync"})
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def fetch_github_tree(version: str, tmp: pathlib.Path) -> pathlib.Path:
    last_err: Exception | None = None
    for tag in (f"v{version}", version):
        try:
            data = download_bytes(REPO_TARBALL.format(tag=tag))
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tf:
                tf.extractall(tmp, filter="data")
            return tmp / f"cpui-{tag.lstrip('v')}"
        except Exception as err:  # noqa: BLE001
            last_err = err
    raise RuntimeError(f"无法从 GitHub 下载 cpui {version} 源码包: {last_err}")


def find_local_crate(name: str, version: str) -> pathlib.Path | None:
    cargo_home = pathlib.Path.home() / ".cargo" / "registry" / "src"
    if not cargo_home.exists():
        return None
    for reg in sorted(cargo_home.iterdir()):
        cand = reg / f"{name}-{version}"
        if cand.is_dir():
            return cand
    return None


def fetch_crate(name: str, version: str, tmp: pathlib.Path) -> pathlib.Path:
    local = find_local_crate(name, version)
    if local is not None and (local / "src" / "lib.rs").exists():
        return local
    dest_dir = tmp / f"crate-{name}-{version}"
    dest_dir.mkdir(parents=True, exist_ok=True)
    data = download_bytes(CRATE_DOWNLOAD.format(name=name, version=version))
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tf:
        tf.extractall(dest_dir, filter="data")
    return dest_dir / f"{name}-{version}"


# ---------------------------------------------------------------------------
# 源码 API 索引解析
# ---------------------------------------------------------------------------

def clean_doc(lines: list[str]) -> str:
    parts = []
    for raw in lines:
        s = raw.strip()
        if not s.startswith("///"):
            continue
        s = s[3:].strip()
        if not s:
            if parts:
                break
            continue
        if s.startswith("#") or s.startswith("```") or s.startswith("use ") or s.startswith("#["):
            if parts:
                break
            continue
        # 将 rustdoc 交叉引用 [label](Target::path) 拍平为纯代码文本，避免在 Markdown 中产生伪文件链接
        def _flat(m: re.Match[str]) -> str:
            label = m.group(1)
            return label if "`" in label else f"`{label}`"

        s = re.sub(r"\[([^\]]+)\]\([^)]+\)", _flat, s)
        parts.append(s)
        if s.endswith("."):
            break
    return " ".join(parts).replace("|", "\\|")


def extract_methods(src: str) -> list[tuple[str, str, str]]:
    """返回 (所属 impl 头, 签名, 文档摘要) 列表（仅含直接位于 impl 块内的 pub fn）。"""
    results: list[tuple[str, str, str]] = []
    lines = src.splitlines()
    i = 0
    n = len(lines)
    brace_depth = 0

    def line_delta(s: str) -> int:
        # 去除字符串字面量与行注释中的大括号，降低误判
        s = re.sub(r'"(?:\\.|[^"\\])*"', '""', s)
        s = s.split("//")[0]
        return s.count("{") - s.count("}")

    while i < n:
        s = lines[i].strip()
        if s.startswith("impl") and (s.endswith("{") or "{" in s):
            header_parts = [s]
            depth_before = brace_depth
            while "{" not in header_parts[-1] and i + 1 < n:
                i += 1
                header_parts.append(lines[i].strip())
            header_full = " ".join(header_parts)
            header = header_full[: header_full.find("{")].strip()
            header = re.sub(r"\s+", " ", header)
            # 推进 impl 头部行括号深度
            for idx in range(i - (len(header_parts) - 1), i + 1):
                brace_depth += line_delta(lines[idx])
            impl_body_depth = depth_before + 1
            i += 1
            doc: list[str] = []
            # 遍历 impl 体直到 brace_depth < impl_body_depth
            while i < n and brace_depth >= impl_body_depth:
                ls = lines[i].strip()
                if ls.startswith("///"):
                    doc.append(lines[i])
                    i += 1
                    continue
                if ls.startswith("#[") or ls == "" or ls.startswith("//"):
                    i += 1
                    continue
                m = re.match(r"pub fn\s+([a-zA-Z0-9_]+)", ls)
                if m and brace_depth == impl_body_depth:
                    start_i = i
                    sig_parts = [ls]
                    # 若首行已含 '{', 但参数未闭合则继续读取（罕见）
                    while i + 1 < n:
                        joined = " ".join(sig_parts)
                        if "{" in joined or joined.rstrip().endswith(";"):
                            break
                        i += 1
                        sig_parts.append(lines[i].strip())
                    joined = " ".join(sig_parts)
                    brace_idx = joined.find("{")
                    semi_idx = joined.find(";")
                    cut = min([x for x in (brace_idx, semi_idx) if x != -1], default=len(joined))
                    sig = re.sub(r"\s+", " ", joined[:cut]).strip()
                    results.append((header, sig, clean_doc(doc)))
                    doc = []
                    # 推进从 start_i 到当前 i 的括号深度
                    for idx in range(start_i, i + 1):
                        brace_depth += line_delta(lines[idx])
                    i += 1
                    continue
                doc = []
                brace_depth += line_delta(lines[i])
                i += 1
            continue
        brace_depth += line_delta(lines[i])
        i += 1
    return results


def split_top_level_commas(s: str) -> list[str]:
    parts, buf, depth = [], [], 0
    for ch in s:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(buf).strip())
            buf = []
        else:
            buf.append(ch)
    if "".join(buf).strip():
        parts.append("".join(buf).strip())
    return parts


def fn_name(sig: str) -> str:
    m = re.match(r"pub fn\s+([a-zA-Z0-9_]+)", sig)
    return m.group(1) if m else sig


def short_sig(sig: str, limit: int = 120) -> str:
    s = re.sub(r"^pub fn\s+", "", sig)
    s = re.sub(r"\(\s+", "(", s)
    s = re.sub(r"\s+\)", ")", s)
    s = re.sub(r",\s*\)", ")", s)
    s = re.sub(r"&'[a-zA-Z_]+ ", "&", s)
    m = re.match(r"([a-zA-Z0-9_]+)<([^>]*)>", s)
    if m:
        raw_params = split_top_level_commas(m.group(2))
        clean_params = [p.strip() for p in raw_params if not p.strip().startswith("'")]
        generics = f"<{', '.join(clean_params)}>" if clean_params else ""
        rest = s[m.end():]
        s = f"{m.group(1)}{generics}{rest}"
    s = s.replace("'u, ", "").replace("'_, ", "")
    if len(s) <= limit:
        return s
    head = s.split("(", 1)[0]
    return f"{head}(… [参数较长，点源码链接查看])"


def _angle_args(text: str, open_idx: int) -> tuple[str, int]:
    """text[open_idx] == '<'，返回内部字符串与结束 '>' 的下一个下标。"""
    depth, i = 0, open_idx
    start = open_idx + 1
    while i < len(text):
        if text[i] == "<":
            depth += 1
        elif text[i] == ">":
            depth -= 1
            if depth == 0:
                return text[start:i], i + 1
        i += 1
    return text[start:], len(text)


def _last_generic_base(type_expr: str) -> str | None:
    m = re.search(r"[A-Za-z_][A-Za-z0-9_]*\s*<", type_expr)
    if not m:
        return None
    inner, _ = _angle_args(type_expr, type_expr.index("<", m.start()))
    parts = split_top_level_commas(inner)
    if not parts:
        return None
    ty = parts[-1].split(":", 1)[0].strip()
    base = re.split(r"[<\s:]", ty, maxsplit=1)[0]
    return base or None


def impl_self_key(header: str) -> str | None:
    """根据 impl 头判定归属的方法分组名。"""
    rest = re.sub(r"^impl\s*", "", header)
    if rest.startswith("<"):
        _, end = _angle_args(rest, 0)
        rest = rest[end:].strip()
    if rest.startswith("Ui"):
        return "Ui"
    if rest == "Style":
        return "Style"
    if rest.startswith("Response"):
        return "Response"
    if rest.startswith("Element"):
        base = _last_generic_base(rest)
        if not base or "$" in base or base in ("W", "T"):
            return "$macro$" if base and "$" in base else "Element"
        return base
    m = re.match(r"([A-Z][A-Za-z0-9]*)", rest)
    if m:
        return m.group(1)
    return None


def ret_builder_key(sig: str, known_keys: set[str]) -> str | None:
    """从 Ui 方法签名判断它返回的组件/容器构建器类型。"""
    m = re.search(r"->\s*(.+)$", sig)
    if not m:
        return None
    rty = m.group(1).strip().rstrip(";").strip()
    if rty.startswith("Element<"):
        base = _last_generic_base(rty)
        if not base or base in ("W", "T"):
            return "Element"
        return base
    m2 = re.match(r"([A-Z][A-Za-z0-9]*)", rty)
    if not m2:
        return None
    name = m2.group(1)
    # 带生命周期参数的构建器（Container<'_, 'a>、Dialog<'_, 'a>、Canvas<'_, 'a> 等）
    if "'" in rty and name in known_keys and name not in ("Ui", "Style", "Response"):
        return name
    return None


def parse_forward_macro(text: str, macro_name: str) -> list[tuple[str, str, str]]:
    """解析 styled! { name(args) => "example"; ... } 调用块。"""
    out = []
    for m in re.finditer(r"\b" + re.escape(macro_name) + r"!\s*\{", text):
        start = m.end() - 1
        depth, i = 0, start
        while i < len(text):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        block = text[start + 1:i]
        for item in re.finditer(r'([a-z_][a-z0-9_]*)\s*\(([^)]*)\)\s*=>\s*"([^"]*)"\s*;', block):
            name, args, example = item.group(1), item.group(2).strip(), item.group(3)
            sig = f"pub fn {name}(mut self, {args}) -> Self" if args else f"pub fn {name}(mut self) -> Self"
            out.append((name, sig, f"转发同名样式方法，示例 `{example}`"))
    return out


def build_api_index(version: str, icons_version: str | None, cpui_dir: pathlib.Path) -> str:
    src_dir = DEST / "src"
    rs_files = sorted(src_dir.rglob("*.rs"))

    # 先收集所有 impl self key，供返回值判定使用
    file_methods: list[tuple[str, list[tuple[str, str, str]]]] = []
    all_impl_keys: set[str] = set()
    for f in rs_files:
        rel = f.relative_to(DEST).as_posix()
        meths = extract_methods(f.read_text(encoding="utf-8"))
        file_methods.append((rel, meths))
        for header, _, _ in meths:
            k = impl_self_key(header)
            if k:
                all_impl_keys.add(k)

    by_key: dict[str, list[tuple[str, str, str, str]]] = {}
    for rel, meths in file_methods:
        for header, sig, doc in meths:
            name = fn_name(sig)
            if name in ("from", "default"):
                continue
            k = impl_self_key(header)
            if not k:
                continue
            by_key.setdefault(k, []).append((name, sig, doc, rel))

    # 宏生成方法合入对应分组
    for rel, _ in file_methods:
        text = (DEST / rel).read_text(encoding="utf-8")
        if "styled!" in text and "macro_rules! styled" in text:
            for name, sig, doc in parse_forward_macro(text, "styled"):
                by_key.setdefault("Container", []).append((name, sig, doc, rel))
        if "placed!" in text and "macro_rules! placed" in text:
            for name, sig, doc in parse_forward_macro(text, "placed"):
                by_key.setdefault("Element", []).append((name, sig, doc, rel))

    # tones!($ty) 宏体里的方法合并到每个 tones!(Type, ...) 目标
    for rel, _ in file_methods:
        text = (DEST / rel).read_text(encoding="utf-8")
        dollar_items = by_key.pop("$macro$", None)
        if dollar_items:
            for tm in re.finditer(r"\btones!\s*\(\s*([A-Z][A-Za-z0-9]*)\s*,", text):
                target = tm.group(1)
                for item in dollar_items:
                    by_key.setdefault(target, []).append(item)

    ui_methods = [(n, s, d, r) for (n, s, d, r) in by_key.get("Ui", [])]
    style_methods = [(n, s, d) for (n, s, d, _) in by_key.get("Style", [])]
    response_methods = [(n, s, d) for (n, s, d, _) in by_key.get("Response", [])]
    generic_elem_methods = [(n, s, d) for (n, s, d, _) in by_key.get("Element", [])]
    comp_methods: dict[str, list[tuple[str, str, str]]] = {}
    comp_file: dict[str, str] = {}

    # 解析所有 ui.* 构造入口 -> 对应构建器 key
    ui_ctors: list[tuple[str, str, str, str, str]] = []  # name, sig, doc, rel, bkey
    ui_general: list[tuple[str, str, str, str]] = []
    for name, sig, doc, rel in ui_methods:
        bkey = ret_builder_key(sig, all_impl_keys)
        if bkey and (bkey in by_key or bkey == "Element"):
            ui_ctors.append((name, sig, doc, rel, bkey))
            comp_file.setdefault(bkey, rel)
            comp_methods.setdefault(bkey, [])
        else:
            ui_general.append((name, sig, doc, rel))

    for bkey in comp_methods:
        items = by_key.get(bkey, [])
        comp_methods[bkey] = [(n, s, d) for (n, s, d, _) in items]

    # IconName 提取
    icon_groups: dict[str, list[tuple[str, str]]] = {}
    icons_file = DEST / "icons" / "lib.rs"
    if icons_file.exists():
        itext = icons_file.read_text(encoding="utf-8")
        for m in re.finditer(
            r"([A-Z][A-Za-z0-9]*)\s*\{\s*\"([^\"]*)\"\s*,\s*\[[^\]]*\]\s*,\s*([A-Za-z0-9]+)\s*\}",
            itext,
        ):
            name, doc, cat = m.group(1), m.group(2), m.group(3)
            icon_groups.setdefault(cat, []).append((name, doc))

    lines: list[str] = []
    w = lines.append
    w(f"# CPUI {version} API 速查索引（由源码自动生成）")
    w("")
    w("> 本文件由 `scripts/sync_cpui_docs.py` 直接从 **项目实际锁定版本** 的 Rust 源码提取，")
    w("> 只包含当前版本真实存在的公开方法。编写代码前请先用本索引定位，再到对应源码文件阅读完整 rustdoc 示例。")
    w("> 不要凭记忆或参考 cpui.io 最新版（可能是更高版本）编造组件或参数。")
    w("")
    w(f"- 锁定版本：`cpui = {version}`" + (f"，`cpui-icons = {icons_version}`" if icons_version else ""))
    w(f"- 已收录 `ui.*` 组件/容器构造入口 {len({n for n, *_ in ui_ctors})} 个，`Ui` 其他通用方法 {len({s for _, s, _, _ in ui_general})} 个。")
    w("- 查阅顺序：本索引定位方法与链式配置 → `zh-CN/<主题>.md` 读概念 → `src/ui/<组件>.rs` 读完整示例。")
    w("")
    w("## 中文官方指南导航（离线可用）")
    w("")
    w("| 主题 | 中文文档 | 英文对照 |")
    w("|---|---|---|")
    guides = [
        ("中文文档总目录", "README.md"),
        ("快速上手与界面编写规则", "guide.md"),
        ("布局、尺寸、间距、滚动、层叠与页面结构", "layout.md"),
        ("主题令牌、深色/浅色模式与自定义主题", "theming.md"),
        ("国际化、多语言与 Fluent 翻译", "i18n.md"),
        ("自定义组件（函数、组合、Widget 构建器与自绘）", "widgets.md"),
        ("系统通知（可选 cpui-notify crate）", "notifications.md"),
        ("安装包分发与签名（macOS / Windows / Linux）", "distribution.md"),
        ("设计理念与帧模型", "design.md"),
        ("性能预算与优化", "performance.md"),
        ("版本策略与破坏性变更说明", "versioning.md"),
        ("路线图与平台支持", "roadmap.md"),
    ]
    for label, fname in guides:
        w(f"| {label} | [`zh-CN/{fname}`](zh-CN/{fname}) | [`{fname}`]({fname}) |")
    w("| 变更日志 | [`CHANGELOG.md`](CHANGELOG.md) | 同左 |")
    w("")

    w("## 0. 核心心智模型（防错必读）")
    w("")
    w("- **即时模式（Immediate Mode）**：界面是状态的函数。点击/变更结果在调用处立即返回：`if ui.button(\"保存\").primary().clicked() { ... }`、`.changed()`、`.submitted()`。")
    w("- **容器与叶子组件分工**：")
    w("  - 容器 `Container`（`ui.row()`、`ui.column()`、`ui.card()`、`ui.scroll()`、`ui.grid()` 等）：负责 **内边距 `.p()` / `.px()`、子组件间距 `.gap()`、对齐 `.justify_*()` / `.items_*()`、背景圆角** 等，以 `.children(|ui| { ... })` 声明子组件。")
    w("  - 叶子组件 `Element<W>`（`ui.button()`、`ui.text()`、`ui.text_input()` 等）：负责自身外观（如 `.primary()`、`.outline()`、`.placeholder()`）与交互结果（`.clicked()`、`.changed()`）；**外边距** 用 `.m()` / `.mt()` 等，**需要内边距或背景时在外面套一层容器**。")
    w("- **关闭链**：无返回结果的展示组件直接 `;` 结束；`.clicked()`、`.changed()` 等会消费构建器并返回 `bool`。")
    w("")

    w("## 目录")
    w("")
    w("1. [组件与容器构造入口（`ui.*`）](#1-组件与容器构造入口ui)")
    w("2. [各构建器专有链式方法明细](#2-各构建器专有链式方法明细)")
    w("3. [Ui 通用方法（主题、窗口、输入、剪贴板、对话框控制、重绘等）](#3-ui-通用方法)")
    w("4. [Element / Container 通用交互结果、定位与外边距](#4-element--container-通用方法)")
    w("5. [Style 样式全集（容器及主题样式底层来源）](#5-style-样式全集)")
    w("6. [IconName 图标清单（按分类）](#6-iconname-图标清单按分类)")
    w("")

    # 1. 组件总表
    w("## 1. 组件与容器构造入口（`ui.*`）")
    w("")
    w("> 按方法名排序。通用交互/外边距方法（第 4 节）适用于所有组件，不在各行重复列出。")
    w("")
    w("| `ui` 构造方法 | 构建器类型 | 实现文件 | 专有链式方法 |")
    w("|---|---|---|---|")
    seen_ctor: set[tuple[str, str]] = set()
    for name, sig, doc, rel, bkey in sorted(ui_ctors, key=lambda x: (x[0], x[3])):
        if (name, bkey) in seen_ctor:
            continue
        seen_ctor.add((name, bkey))
        props = comp_methods.get(bkey, [])
        prop_names = []
        seen_p = set()
        for pn, _, _ in props:
            if pn not in seen_p:
                seen_p.add(pn)
                prop_names.append(f"`{pn}`")
        if bkey == "Container":
            # Container 方法很多，优先展示常用布局样式方法
            preferred = ["children", "w_fill", "p", "px", "py", "gap", "justify_end", "items_center", "bg_muted", "rounded_lg", "border"]
            ordered = [p for p in preferred if any(x[0] == p for x in props)] + [p for p in prop_names if p.strip("`") not in preferred]
            ordered = [f"`{x}`" if not x.startswith("`") else x for x in ordered]
            prop_str = "、".join(ordered[:20]) + f" 等（共 {len(prop_names)} 个，见明细）"
        elif bkey == "Element":
            prop_str = "见第 4 节通用 Element 方法"
        else:
            prop_str = "、".join(prop_names[:16]) + (f" 等 {len(prop_names)} 个" if len(prop_names) > 16 else "")
            if not prop_str:
                prop_str = "（通用样式方法）"
        short = short_sig(sig).replace("`", "")
        w(f"| `ui.{short}` | `{bkey}` | [`{rel}`]({rel}) | {prop_str} |")
    w("")

    # 2. 明细
    w("## 2. 各构建器专有链式方法明细")
    w("")
    for bkey in sorted(comp_methods.keys()):
        props = comp_methods[bkey]
        if not props:
            continue
        rel = comp_file.get(bkey, "src/ui.rs")
        w(f"### `{bkey}` — `{rel}`")
        w("")
        w("| 方法签名 | 说明 |")
        w("|---|---|")
        emitted = set()
        for name, sig, doc in props:
            if name in emitted:
                continue
            emitted.add(name)
            w(f"| `{short_sig(sig, 130)}` | {doc} |")
        w("")

    # 3. Ui 通用方法
    w("## 3. Ui 通用方法")
    w("")
    w("| 方法签名 | 说明 | 位置 |")
    w("|---|---|---|")
    emitted = set()
    for name, sig, doc, rel in sorted(ui_general, key=lambda x: x[0]):
        if sig in emitted:
            continue
        emitted.add(sig)
        w(f"| `{short_sig(sig, 130)}` | {doc} | `{rel}` |")
    w("")

    # 4. Element / Container 通用
    w("## 4. Element / Container 通用方法")
    w("")
    w("### Response（事件结果，定义于 `src/ui/widget.rs`）")
    w("")
    w("| 方法签名 | 说明 |")
    w("|---|---|")
    seen_r = set()
    for _, sig, doc in response_methods:
        if sig in seen_r:
            continue
        seen_r.add(sig)
        w(f"| `{short_sig(sig, 130)}` | {doc} |")
    w("")
    w("### Element 通用方法（适用于所有 `ui.button()`、`ui.text()` 等叶子组件，含 placed! 外边距与定位）")
    w("")
    w("| 方法签名 | 说明 |")
    w("|---|---|")
    emitted = set()
    for name, sig, doc in generic_elem_methods:
        if name in emitted:
            continue
        emitted.add(name)
        w(f"| `{short_sig(sig, 130)}` | {doc} |")
    w("")

    # 5. Style
    w("## 5. Style 样式全集")
    w("")
    w("文件：`src/style.rs`。这些是样式的底层定义；容器 `Container` 通过 `styled!` 宏直接暴露其中的布局/内边距/间距/背景等方法（见 `Container` 明细），其他构建器可用 `.style(...)` 或 `ui.container(style)` 应用 `Style`。")
    w("")
    w("| 方法签名 | 说明 |")
    w("|---|---|")
    emitted_s = set()
    for name, sig, doc in style_methods:
        if name in emitted_s:
            continue
        emitted_s.add(name)
        w(f"| `{short_sig(sig, 130)}` | {doc} |")
    w("")

    # 6. Icons
    w("## 6. IconName 图标清单（按分类）")
    w("")
    w(f"来源：`icons/lib.rs`（`cpui-icons {icons_version or ''}`）。`cpui::IconName` 重导出了 `IconName`。")
    w("用法：`ui.icon(IconName::Search)`、`ui.button(\"搜索\").icon(IconName::Search)`、`ui.button(\"\").icon(IconName::X).icon_only().tooltip(\"关闭\")`。")
    w("")
    total_icons = 0
    for cat, items in icon_groups.items():
        total_icons += len(items)
        w(f"### {cat}（{len(items)}）")
        w("")
        w("、".join(f"`{n}`" for n, _ in items))
        w("")
    w(f"合计 {total_icons} 个图标变体。")
    w("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="同步 CPUI 本地文档缓存供 agent 离线查阅")
    parser.add_argument("--version", help="cpui 版本号（默认读取 Cargo.lock）")
    parser.add_argument("--icons-version", help="cpui-icons 版本号（默认读取 Cargo.lock）")
    args = parser.parse_args()

    version = args.version or locked_version("cpui")
    if not version:
        sys.exit("未在 Cargo.lock 中找到 cpui，请通过 --version 指定版本。")
    icons_version = args.icons_version or locked_version("cpui-icons")

    print(f"同步目标: cpui {version}, cpui-icons {icons_version or '(未知)'}")
    with tempfile.TemporaryDirectory(prefix="cpui-docs-sync-") as tmp_s:
        tmp = pathlib.Path(tmp_s)
        repo = fetch_github_tree(version, tmp)
        crate = fetch_crate("cpui", version, tmp)
        icons_crate = fetch_crate("cpui-icons", icons_version, tmp) if icons_version else None

        if DEST.exists():
            shutil.rmtree(DEST)
        shutil.copytree(repo / "docs", DEST)
        # 清理可能存在的隐藏文件
        for p in DEST.rglob(".DS_Store"):
            p.unlink()

        # 源码与示例：优先使用与 Cargo.lock checksum 严格一致的 crates.io 包
        shutil.copytree(crate / "src", DEST / "src")
        if (crate / "examples").is_dir():
            shutil.copytree(crate / "examples", DEST / "examples")

        # 子 crate 图标源码
        icons_src: pathlib.Path | None = None
        if icons_crate and (icons_crate / "src").is_dir():
            icons_src = icons_crate / "src"
        elif (repo / "crates" / "cpui-icons" / "src").is_dir():
            icons_src = repo / "crates" / "cpui-icons" / "src"
        if icons_src:
            shutil.copytree(icons_src, DEST / "icons")

        for extra in ("LICENSE", "NOTICE", "CHANGELOG.md"):
            p = repo / extra
            if p.exists():
                shutil.copy2(p, DEST / extra)

        # 修正文档中指向仓库根（../ 或 ../../）的相对链接，避免缓存到子目录后产生死链
        for md in list(DEST.glob("*.md")) + list((DEST / "zh-CN").glob("*.md")):
            text = md.read_text(encoding="utf-8")
            is_zh = md.parent.name == "zh-CN"
            prefix = ".." if is_zh else ""
            up_pat = r"\]\((\.\./\.\./[^)\s#]+)\)" if is_zh else r"\]\((\.\./[^)\s#]+)\)"
            strip_n = 6 if is_zh else 3

            def repl(m: re.Match[str]) -> str:
                link = m.group(1)
                rest = link[strip_n:]
                if (DEST / rest).exists():
                    return f"]({prefix}/{rest})" if prefix else f"]({rest})"
                return f"](https://github.com/DEEIX-AI/cpui/blob/v{version}/{rest})"

            new_text = re.sub(up_pat, repl, text)
            if new_text != text:
                md.write_text(new_text, encoding="utf-8")

        index_text = build_api_index(version, icons_version, crate)
        (DEST / "API_INDEX.md").write_text(index_text, encoding="utf-8")

    meta = {
        "cpui_version": version,
        "cpui_icons_version": icons_version,
        "source_docs": f"https://github.com/DEEIX-AI/cpui/tree/v{version}/docs",
        "source_crate": f"https://crates.io/crates/cpui/{version}",
        "generated_by": "scripts/sync_cpui_docs.py",
    }
    (DEST / ".cache-meta.json").write_text(
        json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )

    zh_count = len(list((DEST / "zh-CN").glob("*.md")))
    print(f"完成: {DEST.relative_to(ROOT)}")
    print(f"  中文文档 {zh_count} 篇, 英文文档 {len(list(DEST.glob('*.md')))} 篇(含 API_INDEX.md), 源码与示例已就位")
    print(f"  API 索引: {(DEST / 'API_INDEX.md').relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
