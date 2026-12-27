from __future__ import annotations

from pathlib import Path
from typing import Iterable
import html
import base64

from PIL import Image, ImageDraw, ImageFont, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "design" / "screens"
OUT.mkdir(parents=True, exist_ok=True)
W, H = 1600, 1000
FONT_REG = "/System/Library/Fonts/STHeiti Light.ttc"
FONT_MED = "/System/Library/Fonts/STHeiti Medium.ttc"
FONT_LATIN = "/System/Library/Fonts/SFNS.ttf"

BG = "#111216"
SURFACE = "#1B1C22"
PANEL = "#22232A"
PANEL_2 = "#262833"
BORDER = "#363842"
TEXT = "#F2F2F5"
SUB = "#A4A5B0"
MUTED = "#2C2D35"
ACCENT = "#A99BFF"
ACCENT_DARK = "#2D2754"
GREEN = "#64D5A2"
ORANGE = "#F7B267"
BLUE = "#6CA6FF"


def font(size: int, medium: bool = False):
    path = FONT_MED if medium else FONT_REG
    try:
        return ImageFont.truetype(path, size)
    except OSError:
        return ImageFont.load_default()


def rounded(draw, box, radius=12, fill=None, outline=None, width=1):
    draw.rounded_rectangle(box, radius=radius, fill=fill, outline=outline, width=width)


def txt(draw, xy, value, size=16, fill=TEXT, medium=False, anchor=None):
    draw.text(xy, value, font=font(size, medium), fill=fill, anchor=anchor)


def line(draw, xy, fill=BORDER, width=1):
    draw.line(xy, fill=fill, width=width)


def pill(draw, box, label, fill=PANEL, fg=SUB, outline=None, size=13):
    rounded(draw, box, 14, fill, outline)
    txt(draw, ((box[0] + box[2]) // 2, (box[1] + box[3]) // 2), label, size, fg, anchor="mm")


def icon(draw, x, y, kind, color=SUB, scale=1.0):
    # Small line icons are intentionally consistent with the CPUI icon set.
    s = scale
    if kind == "sparkle":
        draw.line((x, y - 9*s, x, y + 9*s), fill=color, width=max(1, int(2*s)))
        draw.line((x - 9*s, y, x + 9*s, y), fill=color, width=max(1, int(2*s)))
        draw.line((x - 5*s, y - 5*s, x + 5*s, y + 5*s), fill=color, width=max(1, int(1*s)))
    elif kind == "clock":
        draw.ellipse((x-9*s, y-9*s, x+9*s, y+9*s), outline=color, width=max(1, int(2*s)))
        draw.line((x, y, x, y-5*s), fill=color, width=max(1, int(2*s)))
        draw.line((x, y, x+5*s, y+3*s), fill=color, width=max(1, int(2*s)))
    elif kind == "bookmark":
        draw.rectangle((x-7*s, y-9*s, x+7*s, y+9*s), outline=color, width=max(1, int(2*s)))
        draw.polygon([(x-7*s,y+9*s),(x,y+4*s),(x+7*s,y+9*s)], fill=BG)
    elif kind == "gear":
        draw.ellipse((x-8*s,y-8*s,x+8*s,y+8*s), outline=color, width=max(1,int(2*s)))
        draw.ellipse((x-3*s,y-3*s,x+3*s,y+3*s), outline=color, width=max(1,int(2*s)))
    elif kind == "eye":
        draw.ellipse((x-11*s,y-6*s,x+11*s,y+6*s), outline=color, width=max(1,int(2*s)))
        draw.ellipse((x-3*s,y-3*s,x+3*s,y+3*s), fill=color)
    elif kind == "move":
        draw.line((x-10*s,y,x+10*s,y), fill=color, width=max(1,int(2*s)))
        draw.line((x,y-10*s,x,y+10*s), fill=color, width=max(1,int(2*s)))
        draw.polygon([(x-10*s,y),(x-5*s,y-3*s),(x-5*s,y+3*s)], fill=color)
        draw.polygon([(x+10*s,y),(x+5*s,y-3*s),(x+5*s,y+3*s)], fill=color)
    elif kind == "plus":
        draw.line((x-8*s,y,x+8*s,y), fill=color, width=max(1,int(2*s)))
        draw.line((x,y-8*s,x,y+8*s), fill=color, width=max(1,int(2*s)))
    elif kind == "download":
        draw.line((x,y-9*s,x,y+5*s), fill=color, width=max(1,int(2*s)))
        draw.polygon([(x-6*s,y+2*s),(x+6*s,y+2*s),(x,y+9*s)], fill=color)
        draw.line((x-9*s,y+11*s,x+9*s,y+11*s), fill=color, width=max(1,int(2*s)))


def nav(draw, active):
    draw.rectangle((0,0,W,70), fill=SURFACE)
    txt(draw, (28, 34), "A", 26, ACCENT, True, "lm")
    txt(draw, (62, 34), "LUMEN", 16, TEXT, True, "lm")
    line(draw, (150, 19, 150, 51), BORDER)
    titles = [("生成工作台", "sparkle"), ("无限画布", "move"), ("生成记录", "clock"), ("提示词库", "bookmark")]
    x = 186
    for i, (label, ico) in enumerate(titles):
        width = 126 if i != 2 else 112
        if label == active:
            rounded(draw, (x-12, 15, x+width-2, 55), 9, ACCENT_DARK)
            icon(draw, x+10, 35, ico, ACCENT, .75)
            txt(draw, (x+28, 35), label, 14, TEXT, True, "lm")
        else:
            icon(draw, x+10, 35, ico, SUB, .75)
            txt(draw, (x+28, 35), label, 14, SUB, False, "lm")
        x += width + 10
    rounded(draw, (1322, 16, 1446, 54), 8, PANEL, BORDER)
    icon(draw, 1344, 35, "gear", SUB, .75)
    txt(draw, (1361, 35), "设置", 14, SUB, False, "lm")
    pill(draw, (1470, 18, 1572, 52), "本地模式", fill="#18342B", fg=GREEN, size=12)


def panel_label(draw, x, y, label, value=None):
    txt(draw, (x, y), label, 12, SUB)
    if value:
        txt(draw, (x, y+20), value, 14, TEXT, True)


def image_card(draw, image, box, label, selected=False):
    x, y, w, h = box
    rounded(draw, (x, y, x+w, y+h), 12, SURFACE, ACCENT if selected else BORDER, 2 if selected else 1)
    img = ImageOps.fit(image, (w-16, h-54), method=Image.Resampling.LANCZOS)
    draw._image.paste(img, (x+8, y+8))
    txt(draw, (x+14, y+h-31), label, 13, TEXT, True)
    txt(draw, (x+w-16, y+h-31), "已选" if selected else "变体", 12, ACCENT if selected else SUB, False, "rm")


# PIL exposes no public Draw.image pointer. Bind a tiny helper on the draw object for image_card.
def attach_image(draw, image):
    draw._image = image
    return draw


# Monkey-safe alias for the one operation above.
from PIL import ImageOps


def studio():
    im = Image.new("RGB", (W, H), BG)
    d = attach_image(ImageDraw.Draw(im), im)
    nav(d, "生成工作台")
    # left parameter rail
    d.rectangle((0, 70, 360, H), fill=SURFACE)
    txt(d, (28, 102), "生成参数", 19, TEXT, True)
    txt(d, (292, 103), "已保存", 12, GREEN, False, "ra")
    rounded(d, (28, 130, 332, 170), 9, PANEL)
    rounded(d, (30, 132, 178, 168), 8, ACCENT_DARK)
    txt(d, (104, 150), "文生图", 13, TEXT, True, "mm")
    txt(d, (255, 150), "图生图", 13, SUB, False, "mm")
    txt(d, (28, 197), "参考图", 12, SUB)
    rounded(d, (28, 220, 120, 281), 8, PANEL, BORDER)
    ref = Image.open(ROOT / "assets/coast-reference.png").convert("RGB")
    d._image.paste(ImageOps.fit(ref, (84, 52)), (32, 224))
    txt(d, (132, 240), "海岸灯塔.png", 13, TEXT, True)
    txt(d, (132, 261), "768 × 512", 12, SUB)
    txt(d, (28, 310), "提示词", 12, SUB)
    rounded(d, (28, 334, 332, 438), 9, PANEL, BORDER)
    txt(d, (42, 355), "把晴天改成日落，保持灯塔和构图。", 14, TEXT)
    txt(d, (42, 384), "风格：电影感 · 海风 · 低饱和", 13, SUB)
    txt(d, (42, 416), "⌘ + Enter 生成", 11, ACCENT)
    pill(d, (28, 462, 188, 496), "光影替换  ▾", fill=PANEL, fg=ACCENT, outline=BORDER, size=12)
    panel_label(d, 28, 533, "模型", "GPT Image")
    rounded(d, (28, 558, 332, 600), 8, PANEL, BORDER)
    txt(d, (45, 579), "GPT Image", 13, TEXT, True, "lm")
    txt(d, (314, 579), "⌄", 16, SUB, False, "rm")
    panel_label(d, 28, 628, "通道", "Sub2API 生产站")
    rounded(d, (28, 653, 332, 695), 8, PANEL, BORDER)
    txt(d, (45, 674), "Sub2API 生产站", 13, TEXT, True, "lm")
    txt(d, (314, 674), "⌄", 16, SUB, False, "rm")
    txt(d, (28, 724), "画幅", 12, SUB)
    txt(d, (185, 724), "数量", 12, SUB)
    rounded(d, (28, 749, 174, 792), 8, PANEL, BORDER)
    rounded(d, (185, 749, 332, 792), 8, PANEL, BORDER)
    txt(d, (44, 771), "1536 × 1024", 13, TEXT, True, "lm")
    txt(d, (201, 771), "4 张", 13, TEXT, True, "lm")
    txt(d, (28, 823), "▸ 本地保存到 SQLite 与图片资料库", 12, GREEN)
    rounded(d, (28, 866, 332, 926), 10, ACCENT)
    icon(d, 58, 896, "sparkle", ACCENT_DARK, .8)
    txt(d, (78, 896), "生成 4 张", 15, ACCENT_DARK, True, "lm")
    # main content
    txt(d, (394, 108), "海岸灯塔 · 日落系列", 22, TEXT, True)
    txt(d, (394, 138), "四张变体 · 图生图 · 2026-12-26 09:42", 13, SUB)
    pill(d, (1267, 102, 1384, 139), "查看原图", fill=PANEL, fg=SUB, outline=BORDER, size=12)
    pill(d, (1393, 102, 1545, 139), "四图对比", fill=PANEL, fg=SUB, outline=BORDER, size=12)
    im_a = Image.open(ROOT / "assets/coast-A.png").convert("RGB")
    im_b = Image.open(ROOT / "assets/coast-B.png").convert("RGB")
    im_c = Image.open(ROOT / "assets/coast-C.png").convert("RGB")
    im_d = Image.open(ROOT / "assets/coast-D.png").convert("RGB")
    cards = [(im_a, (394, 178, 551, 364), "A  ·  日落变体", True), (im_b, (963, 178, 551, 364), "B  ·  日落变体", False),
             (im_c, (394, 562, 551, 364), "C  ·  日落变体", False), (im_d, (963, 562, 551, 364), "D  ·  日落变体", False)]
    for img, box, label, sel in cards:
        image_card(d, img, box, label, sel)
    line(d, (394, 948, 1514, 948), BORDER)
    txt(d, (394, 976), "已选 A  ·  GPT Image  ·  1536 × 1024", 13, SUB)
    pill(d, (1362, 961, 1514, 992), "放入画布  →", fill=ACCENT, fg=ACCENT_DARK, size=12)
    return im


def canvas():
    im = Image.new("RGB", (W, H), BG)
    d = attach_image(ImageDraw.Draw(im), im)
    nav(d, "无限画布")
    d.rectangle((0, 70, W, 130), fill=SURFACE)
    txt(d, (28, 100), "无限画布", 20, TEXT, True, "lm")
    txt(d, (1294, 100), "缩放 100%", 12, SUB, False, "rm")
    pill(d, (1316, 82, 1360, 118), "−", fill=PANEL, fg=TEXT, outline=BORDER, size=16)
    pill(d, (1368, 82, 1430, 118), "重置", fill=PANEL, fg=SUB, outline=BORDER, size=12)
    pill(d, (1438, 82, 1482, 118), "+", fill=PANEL, fg=TEXT, outline=BORDER, size=16)
    pill(d, (1492, 82, 1572, 118), "导出", fill=ACCENT, fg=ACCENT_DARK, size=12)
    # tool rail
    d.rectangle((0, 130, 88, H), fill=SURFACE)
    tools = [("选择", "✦"), ("手抓", "✥"), ("画笔", "╱"), ("文字", "T"), ("裁剪", "□"), ("重绘", "✧")]
    for i, (label, glyph) in enumerate(tools):
        y = 160 + i*66
        if i == 0:
            rounded(d, (12, y, 76, y+50), 8, ACCENT_DARK)
            fg = ACCENT
        else:
            fg = SUB
        txt(d, (44, y+19), glyph, 19, fg, True, "mm")
        txt(d, (44, y+41), label, 10, fg, False, "mm")
    # canvas grid
    for x in range(88, W, 28): line(d, (x, 130, x, H), "#272832")
    for y in range(130, H, 28): line(d, (88, y, W, y), "#272832")
    # nodes
    rounded(d, (392, 282, 782, 567), 16, SURFACE, ACCENT, 2)
    txt(d, (418, 313), "海岸灯塔", 17, TEXT, True)
    txt(d, (758, 313), "A", 13, ACCENT, True, "ra")
    im_a = Image.open(ROOT / "assets/coast-A.png").convert("RGB")
    d._image.paste(ImageOps.fit(im_a, (350, 205)), (413, 340))
    pill(d, (413, 558, 536, 590), "图生图结果", fill=ACCENT_DARK, fg=ACCENT, size=11)
    pill(d, (544, 558, 659, 590), "已选结果", fill="#18342B", fg=GREEN, size=11)
    rounded(d, (844, 250, 1134, 610), 16, PANEL, BORDER)
    txt(d, (868, 281), "批次 04 · 自动展开", 14, TEXT, True)
    txt(d, (1105, 281), "⌃", 16, SUB, False, "rm")
    for idx, img_name in enumerate(["coast-B.png", "coast-C.png", "coast-D.png"]):
        thumb = Image.open(ROOT / "assets" / img_name).convert("RGB")
        x, y = 866, 316 + idx*92
        rounded(d, (x, y, 1110, y+76), 9, SURFACE, BORDER)
        d._image.paste(ImageOps.fit(thumb, (92, 60)), (x+8, y+8))
        txt(d, (970, y+27), f"变体 {chr(66+idx)}", 13, TEXT, True)
        txt(d, (970, y+50), "已生成 · 本地", 11, GREEN)
    rounded(d, (1168, 282, 1518, 548), 16, SURFACE, BORDER)
    txt(d, (1194, 314), "AI 操作", 15, TEXT, True)
    txt(d, (1194, 350), "对选中节点继续创作", 12, SUB)
    rounded(d, (1194, 382, 1492, 472), 9, PANEL, BORDER)
    txt(d, (1210, 405), "把海面改成月光，保留灯塔。", 13, TEXT)
    txt(d, (1210, 438), "选择模型  ·  GPT Image", 11, SUB)
    rounded(d, (1194, 488, 1492, 530), 8, ACCENT)
    txt(d, (1343, 509), "生成变体", 13, ACCENT_DARK, True, "mm")
    pill(d, (1168, 570, 1286, 603), "保存视图", fill=PANEL, fg=SUB, outline=BORDER, size=11)
    pill(d, (1294, 570, 1518, 603), "适配画布", fill=PANEL, fg=SUB, outline=BORDER, size=11)
    return im


def history():
    im = Image.new("RGB", (W, H), BG)
    d = attach_image(ImageDraw.Draw(im), im)
    nav(d, "生成记录")
    txt(d, (38, 115), "生成记录", 24, TEXT, True)
    txt(d, (38, 148), "本地保存 · 9 个批次 · 可离线查看", 13, SUB)
    rounded(d, (1130, 101, 1416, 140), 8, PANEL, BORDER)
    txt(d, (1150, 121), "⌕  搜索提示词…", 13, SUB, False, "lm")
    pill(d, (1430, 101, 1512, 140), "筛选", fill=PANEL, fg=SUB, outline=BORDER, size=12)
    for i, label in enumerate(["全部", "已完成", "进行中", "收藏"]):
        pill(d, (38 + i*88, 188, 116 + i*88, 222), label, fill=ACCENT_DARK if i == 0 else PANEL, fg=TEXT if i == 0 else SUB, outline=ACCENT if i == 0 else BORDER, size=12)
    images = [Image.open(ROOT / "assets" / f"coast-{c}.png").convert("RGB") for c in "ABCD"]
    positions = [(38, 256), (420, 256), (802, 256), (1184, 256), (38, 644), (420, 644), (802, 644), (1184, 644)]
    for i, (x,y) in enumerate(positions):
        rounded(d, (x, y, x+344, y+324), 13, SURFACE, BORDER)
        img = images[i % 4]
        d._image.paste(ImageOps.fit(img, (328, 214)), (x+8, y+8))
        txt(d, (x+18, y+245), f"海岸灯塔 · 日落 {chr(65+i%4)}", 14, TEXT, True)
        txt(d, (x+18, y+273), "GPT Image · 1536 × 1024 · 4 张", 11, SUB)
        txt(d, (x+18, y+301), "●  已完成", 11, GREEN)
        pill(d, (x+263, y+280, x+326, y+312), "复用", fill=PANEL, fg=SUB, outline=BORDER, size=11)
    return im


def prompts():
    im = Image.new("RGB", (W, H), BG)
    d = attach_image(ImageDraw.Draw(im), im)
    nav(d, "提示词库")
    txt(d, (38, 115), "提示词库", 24, TEXT, True)
    txt(d, (38, 148), "变量模板 · 参数预设 · 本地管理", 13, SUB)
    pill(d, (1400, 101, 1568, 141), "+  新建模板", fill=ACCENT, fg=ACCENT_DARK, size=12)
    d.rectangle((0, 194, 280, H), fill=SURFACE)
    txt(d, (38, 228), "分类", 13, TEXT, True)
    for i, label in enumerate(["全部模板", "场景改图", "风格模板", "我的收藏"]):
        y = 273 + i*48
        if i == 0:
            rounded(d, (24, y-18, 256, y+18), 8, ACCENT_DARK)
            fg = TEXT
        else:
            fg = SUB
        txt(d, (42, y), label, 13, fg, i == 0, "lm")
    txt(d, (324, 224), "最近使用", 15, TEXT, True)
    pill(d, (1394, 204, 1568, 238), "排序  ▾", fill=PANEL, fg=SUB, outline=BORDER, size=11)
    entries = [
        ("光影替换", "场景改图", "把晴天改成 {目标天气}，保持灯塔和构图。", ["目标天气"], "GPT Image", "1536 × 1024"),
        ("杂志封面氛围", "风格模板", "保持主体结构，改成 {视觉风格}，适合杂志封面。", ["视觉风格"], "Gemini", "1024 × 1024"),
        ("电影感海报", "我的收藏", "将画面改为 {年代} 电影海报，加入 {色调} 的光影。", ["年代", "色调"], "Grok Imagine", "1536 × 1024"),
    ]
    for i, (name, cat, prompt, vars_, model, size) in enumerate(entries):
        y = 266 + i*188
        rounded(d, (324, y, 1568, y+156), 13, SURFACE, BORDER)
        txt(d, (350, y+28), name, 16, TEXT, True)
        pill(d, (350, y+50, 450, y+79), cat, fill=ACCENT_DARK if i == 0 else PANEL, fg=ACCENT if i == 0 else SUB, size=10)
        txt(d, (350, y+105), prompt, 13, TEXT)
        x = 350
        for v in vars_:
            pill(d, (x, y+119, x+92, y+145), "{"+v+"}", fill="#282044", fg=ACCENT, size=10)
            x += 101
        txt(d, (1210, y+30), f"{model}  ·  {size}", 11, SUB)
        pill(d, (1364, y+100, 1440, y+132), "编辑", fill=PANEL, fg=SUB, outline=BORDER, size=11)
        pill(d, (1450, y+100, 1542, y+132), "使用", fill=ACCENT, fg=ACCENT_DARK, size=11)
    return im


def settings():
    im = Image.new("RGB", (W, H), BG)
    d = attach_image(ImageDraw.Draw(im), im)
    nav(d, "生成工作台")
    # Dimmed backdrop and centered settings dialog
    overlay = Image.new("RGBA", (W, H), (0,0,0,100))
    im = Image.alpha_composite(im.convert("RGBA"), overlay).convert("RGB")
    d = attach_image(ImageDraw.Draw(im), im)
    rounded(d, (250, 100, 1350, 900), 20, SURFACE, BORDER, 2)
    txt(d, (282, 137), "设置", 22, TEXT, True)
    txt(d, (1315, 137), "×", 25, SUB, False, "mm")
    line(d, (282, 168, 1318, 168), BORDER, 1)
    d.rectangle((251, 169, 548, 899), fill=PANEL)
    rounded(d, (278, 199, 522, 239), 8, MUTED)
    txt(d, (300, 219), "⌕  搜索设置", 12, SUB, False, "lm")
    settings_items = [("供应商/接口", "server"), ("外观", "palette"), ("数据", "database"), ("关于", "info")]
    for i, (label, _) in enumerate(settings_items):
        y = 258 + i * 49
        if i == 0:
            rounded(d, (278, y-18, 522, y+20), 9, ACCENT)
            fg = "#201C3B"
        else:
            fg = SUB
        txt(d, (300, y), ["▤", "◐", "◫", "ⓘ"][i], 15, fg, False, "lm")
        txt(d, (326, y), label, 13, fg, i == 0, "lm")
    txt(d, (282, 820), "LUMEN", 12, ACCENT, True)
    txt(d, (282, 846), "本地优先的 AI 生图工作台", 11, SUB)
    txt(d, (578, 205), "设置 › 供应商/接口", 12, SUB)
    txt(d, (578, 244), "供应商与接口", 22, TEXT, True)
    txt(d, (578, 274), "统一管理供应商、协议、模型、接口地址和凭据", 11, SUB)
    rounded(d, (578, 304, 1288, 402), 12, PANEL, BORDER)
    txt(d, (602, 335), "默认供应商与生图通道", 14, TEXT, True)
    rounded(d, (602, 352, 1264, 389), 7, SURFACE, BORDER)
    txt(d, (620, 371), "Sub2API 生产站", 12, TEXT, False, "lm")
    txt(d, (1245, 371), "⌄", 14, SUB, False, "rm")
    txt(d, (602, 422), "供应商配置", 14, TEXT, True)
    txt(d, (602, 449), "中转站使用 OpenAI 兼容协议，Gemini 官方通道使用原生接口。", 11, SUB)
    channels = [("Sub2API 生产站", "OpenAI 兼容 · gpt-image-1", "https://your-sub2api.example/v1", True),
                ("OpenAI 官方", "OpenAI Images · gpt-image-1", "https://api.openai.com/v1", False),
                ("Google AI Studio", "Gemini 原生 · gemini-2.5-flash-image", "https://generativelanguage.googleapis.com", False)]
    for i, (name, meta, endpoint, enabled) in enumerate(channels[:2]):
        y = 478 + i*148
        rounded(d, (578, y, 1288, y+128), 12, PANEL, BORDER)
        txt(d, (602, y+28), name, 14, TEXT, True)
        pill(d, (1198, y+15, 1265, y+42), "已启用" if enabled else "未启用", fill="#18342B" if enabled else MUTED, fg=GREEN if enabled else SUB, size=10)
        txt(d, (602, y+52), f"供应商 · {meta.split(' · ')[0]}  ·  协议 · {'OpenAI 兼容' if 'Gemini' not in meta else 'Gemini 原生'}  ·  模型 · {meta.split(' · ')[-1]}", 10, SUB)
        rounded(d, (602, y+70, 1265, y+103), 7, SURFACE, BORDER)
        txt(d, (618, y+87), endpoint, 10, TEXT, False, "lm")
        pill(d, (602, y+110, 698, y+136), "测试连接", fill=SURFACE, fg=SUB, outline=BORDER, size=10)
        pill(d, (708, y+110, 804, y+136), "设置密钥", fill=ACCENT, fg=ACCENT_DARK, size=10)
    return im


def svg_shell(active: str, title: str, subtitle: str, body: str) -> str:
    def esc(v): return html.escape(v)
    nav_items = ["生成工作台", "无限画布", "生成记录", "提示词库"]
    nav_svg = []
    x = 186
    for item in nav_items:
        active_fill = ACCENT_DARK if item == active else "none"
        fg = TEXT if item == active else SUB
        nav_svg.append(f'<rect x="{x-12}" y="15" width="126" height="40" rx="9" fill="{active_fill}"/>')
        nav_svg.append(f'<text x="{x+6}" y="40" fill="{fg}" font-size="14" font-family="STHeiti, sans-serif">{esc(item)}</text>')
        x += 136
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<rect width="{W}" height="{H}" fill="{BG}"/>
<rect width="{W}" height="70" fill="{SURFACE}"/>
<text x="28" y="43" fill="{ACCENT}" font-size="26" font-family="STHeiti, sans-serif" font-weight="700">A</text>
<text x="62" y="40" fill="{TEXT}" font-size="16" font-family="STHeiti, sans-serif" font-weight="700">LUMEN</text>
<line x1="150" y1="19" x2="150" y2="51" stroke="{BORDER}"/>
{''.join(nav_svg)}
<rect x="1322" y="16" width="124" height="38" rx="8" fill="{PANEL}" stroke="{BORDER}"/>
<text x="1361" y="40" fill="{SUB}" font-size="14" font-family="STHeiti, sans-serif">设置</text>
<rect x="1470" y="18" width="102" height="34" rx="14" fill="#18342B"/>
<text x="1521" y="40" text-anchor="middle" fill="{GREEN}" font-size="12" font-family="STHeiti, sans-serif">本地模式</text>
</svg>'''


def main():
    screens = {
        "01-studio-dark": studio(),
        "02-canvas-dark": canvas(),
        "03-history-dark": history(),
        "04-prompts-dark": prompts(),
        "05-settings-dark": settings(),
    }
    for name, im in screens.items():
        im.save(OUT / f"{name}.png")
    # SVG handoff frames embed the exact PNG preview so design review has a lossless,
    # portable artifact even when the system font differs from the designer machine.
    for name, active, title, subtitle in [
        ("01-studio-dark", "生成工作台", "生成工作台", "独立生成工作台"),
        ("02-canvas-dark", "无限画布", "无限画布", "完整 AI 创作画布"),
        ("03-history-dark", "生成记录", "生成记录", "本地生成历史"),
        ("04-prompts-dark", "提示词库", "提示词库", "变量模板与参数预设"),
        ("05-settings-dark", "生成工作台", "设置", "连接、存储与安全"),
    ]:
        png_bytes = (OUT / f"{name}.png").read_bytes()
        encoded = base64.b64encode(png_bytes).decode("ascii")
        svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="{html.escape(title)} · {html.escape(subtitle)}">
  <title>{html.escape(title)} · {html.escape(subtitle)}</title>
  <image width="{W}" height="{H}" href="data:image/png;base64,{encoded}"/>
</svg>\n'''
        (OUT / f"{name}.svg").write_text(svg, encoding="utf-8")
    print(f"wrote {len(screens)} PNG and SVG screens to {OUT}")


if __name__ == "__main__":
    main()
