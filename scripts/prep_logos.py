"""Prepare raw agent logos as cadre inline-SVG marks.

usage: python3 scripts/prep_logos.py <png dir> <claude.svg> <out dir>

Needs Pillow and numpy. Convert raw logos to <png dir>/<name>.png first (on
macOS: sips -s format png in.webp --out out.png), then copy the SVGs it writes
into assets/agents/ and list any new mark in src/icons.rs.

Colour marks embed a 64px PNG; single-colour marks become a white alpha mask
filled with currentColor so they follow the page's light or dark ink.
"""
import base64, io, re, sys
from pathlib import Path
import numpy as np
from PIL import Image

SRC, CLAUDE, OUT = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
SIZE = 64

# mark: (source png, background handling, colour or mono)
#   flood  - clear background-like pixels connected to the edge (keeps enclosed whites)
#   global - clear every background-like pixel
#   white  - colour-to-alpha against white (exact unblend)
#   none   - the file already has real transparency
SPEC = {
    "antigravity": ("antigravity", "global", "colour"),
    "codex": ("codex", "flood", "colour"),
    "copilot": ("copilot", "none", "colour"),
    "cursor": ("cursor", "none", "mono"),
    "deepseek": ("deepseek", "flood", "colour"),
    "gemini": ("gemini", "none", "colour"),
    "goose": ("goose", "none", "mono"),
    "kimi": ("kimi", "none", "colour"),
    "mistral": ("mistral", "none", "colour"),
    "ollama": ("ollama", "none", "mono"),
    "opencode": ("opencode", "global", "mono"),
    "openrouter": ("openrouter", "white", "colour"),
    "qwen": ("qwen", "none", "colour"),
    "xai": ("xai", "none", "mono"),
}


def load(name):
    im = Image.open(SRC / f"{name}.png").convert("RGBA")
    im.thumbnail((800, 800), Image.LANCZOS)
    return np.array(im).astype(np.float64)


def bg_like(a):
    rgb = a[..., :3]
    chroma = rgb.max(-1) - rgb.min(-1)
    light = rgb.mean(-1)
    return (chroma < 22) & (light > 215)


def flood(mask):
    seed = np.zeros_like(mask)
    seed[0, :], seed[-1, :], seed[:, 0], seed[:, -1] = mask[0, :], mask[-1, :], mask[:, 0], mask[:, -1]
    region = seed
    while True:
        g = region.copy()
        g[1:, :] |= region[:-1, :]
        g[:-1, :] |= region[1:, :]
        g[:, 1:] |= region[:, :-1]
        g[:, :-1] |= region[:, 1:]
        g &= mask
        if (g == region).all():
            return region
        region = g


def white_to_alpha(a):
    rgb = a[..., :3]
    alpha = ((255 - rgb) / 255).max(-1)
    safe = np.where(alpha > 0, alpha, 1)[..., None]
    a[..., :3] = np.clip((rgb - 255 * (1 - alpha[..., None])) / safe, 0, 255)
    a[..., 3] = alpha * 255 * (a[..., 3] / 255)
    return a


def to_mono(a):
    """Darkness becomes coverage: black is solid, mid-greys partial, white clear."""
    lum = a[..., :3] @ np.array([0.2126, 0.7152, 0.0722])
    vis = a[..., 3] > 32
    dark = lum[vis].min() if vis.any() else 0
    cover = np.clip((235 - lum) / max(235 - dark, 1), 0, 1)
    out = np.zeros_like(a)
    out[..., :3] = 255
    out[..., 3] = a[..., 3] * cover
    return out


def square(a):
    ys, xs = np.where(a[..., 3] > 12)
    a = a[ys.min(): ys.max() + 1, xs.min(): xs.max() + 1]
    h, w = a.shape[:2]
    side = int(max(h, w) * 1.06)
    out = np.zeros((side, side, 4))
    y, x = (side - h) // 2, (side - w) // 2
    out[y: y + h, x: x + w] = a
    return out


def png64(a):
    im = Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), "RGBA").convert("RGBa")
    im = im.resize((SIZE, SIZE), Image.LANCZOS).convert("RGBA")
    buf = io.BytesIO()
    im.save(buf, "PNG", optimize=True)
    return buf.getvalue(), im


def svg(mark, data, mono):
    uri = "data:image/png;base64," + base64.b64encode(data).decode()
    img = f'<image width="{SIZE}" height="{SIZE}" href="{uri}"/>'
    if mono:
        mid = f"cadre-mark-{mark}"
        return (f'<svg width="18" height="18" viewBox="0 0 {SIZE} {SIZE}"><mask id="{mid}">{img}</mask>'
                f'<rect width="{SIZE}" height="{SIZE}" fill="currentColor" mask="url(#{mid})"/></svg>')
    return f'<svg width="18" height="18" viewBox="0 0 {SIZE} {SIZE}">{img}</svg>'


OUT.mkdir(parents=True, exist_ok=True)
(OUT / "preview").mkdir(exist_ok=True)
for mark, (src, bg, kind) in SPEC.items():
    a = load(src)
    if bg == "flood":
        a[flood(bg_like(a)), 3] = 0
    elif bg == "global":
        a[bg_like(a), 3] = 0
    elif bg == "white":
        a = white_to_alpha(a)
    if kind == "mono":
        a = to_mono(a)
    data, im = png64(square(a))
    im.save(OUT / "preview" / f"{mark}.png")
    (OUT / f"{mark}.svg").write_text(svg(mark, data, kind == "mono") + "\n")
    print(f"{mark:12} {kind:6} {len(data):6} bytes png")

# Claude is already vector: keep its paths, drop the editor's prolog and ids.
t = CLAUDE.read_text()
body = re.search(r"<svg[^>]*>(.*)</svg>", t, re.S).group(1)
body = re.sub(r'\s+id="[^"]*"', "", body)
body = re.sub(r"\s+", " ", body).strip()
vb = re.search(r'viewBox="([^"]+)"', t).group(1)
(OUT / "claude.svg").write_text(f'<svg width="18" height="18" viewBox="{vb}">{body}</svg>\n')
print("claude       vector")
