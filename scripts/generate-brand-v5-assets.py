#!/usr/bin/env python3
"""
Generate the complete Lindo Brand v5 「书页托光 (Book + Candle + Coffee)」 cross-platform static asset suite
under `design/brand-v5/`:
  - design-tokens.json
  - svg/ (4 daily full-bleed plates, emblem-auto.svg, monochrome, dark/light wordmarks, seasonal/)
  - android/res/ (VectorDrawable bg/fg/mono XMLs, drawable-night auto, mipmap-anydpi-v26, mipmap-anydpi, legacy mdpi..xxxhdpi PNGs)
  - harmonyos/emblem-{amber,ceramic,sunset,champagne}/ (1024 background.png, 1024 foreground.png, layered_image.json, preview-256.png)
  - ios/ (1024 opaque AppIcon PNGs + iOS 18+ tinted 1024 PNG)
  - desktop/ (macOS HIG .icns via generate_macos_app_icon.py + tray templates, Windows multi-size .ico, Linux hicolor PNGs, tauri-icons-dropin/)
  - web/ (favicon.svg, favicon.png, apple-touch-icon.png, icon-192.png, icon-512.png, per-plate folders)
  - preview/sheet-overview.png
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "design" / "brand-v5"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
MACOS_ICON_SCRIPT = Path("/Users/lucas/.codex/skills/generate-macos-app-icon/scripts/generate_macos_app_icon.py")

DAILY_PLATES: dict[str, dict] = {
    "amber": {
        "id": "emblem-amber",
        "key": "emblem_amber",
        "label": "朝阳琥珀",
        "en": "Amber Dawn",
        "role": "dark_default",
        "light": False,
        "bg": ["#1A1F2B", "#0E1118", "#07090D"],
        "main": ["#FFFFFF", "#DDE5F3"],
        "gold0": "#FFFDF2",
        "gold1": "#FFE282",
        "gold2": "#FFB038",
        "gold3": "#EB7216",
        "bloom": "#FFB340",
        "accent": "#FFB340",
        "flat_bg": "#0E1118",
    },
    "ceramic": {
        "id": "emblem-ceramic",
        "key": "emblem_ceramic",
        "label": "曦白琉璃",
        "en": "Ivory Glass",
        "role": "light_default",
        "light": True,
        "bg": ["#FFFFFF", "#F8FAFD", "#EBF0F7"],
        "main": ["#141821", "#293040"],
        "gold0": "#FFF5C4",
        "gold1": "#FFB83B",
        "gold2": "#F28418",
        "gold3": "#D65A0A",
        "bloom": "#FFAA33",
        "accent": "#E07A0E",
        "flat_bg": "#F8FAFD",
    },
    "sunset": {
        "id": "emblem-sunset",
        "key": "emblem_sunset",
        "label": "霞光暮金",
        "en": "Sunset Gold",
        "role": "alternate",
        "light": False,
        "bg": ["#201830", "#120F1E", "#090811"],
        "main": ["#FFFFFF", "#E8E6F5"],
        "gold0": "#FFF6E8",
        "gold1": "#FFD166",
        "gold2": "#FF8456",
        "gold3": "#E04E78",
        "bloom": "#FF8A5C",
        "accent": "#FF9260",
        "flat_bg": "#120F1E",
    },
    "champagne": {
        "id": "emblem-champagne",
        "key": "emblem_champagne",
        "label": "清朗香槟",
        "en": "Champagne Gold",
        "role": "alternate",
        "light": False,
        "bg": ["#191C22", "#0E1014", "#08090C"],
        "main": ["#FFFFFF", "#E5EAF2"],
        "gold0": "#FFFFFF",
        "gold1": "#FFF0B8",
        "gold2": "#F2C453",
        "gold3": "#D69724",
        "bloom": "#F2C453",
        "accent": "#F2C453",
        "flat_bg": "#0E1014",
    },
}

SEASONAL_PLATES: dict[str, dict] = {
    "christmas": {
        "id": "emblem-christmas",
        "label": "圣诞暖烛",
        "light": False,
        "bg": ["#102620", "#091713", "#050E0B"],
        "main": ["#FFFFFF", "#DCF0E8"],
        "gold0": "#FFF6D8",
        "gold1": "#FFD666",
        "gold2": "#FF6B5C",
        "gold3": "#D9383A",
        "bloom": "#FFB340",
        "accent": "#FF6B5C",
    },
    "spring": {
        "id": "emblem-spring",
        "label": "春节绯烛",
        "light": False,
        "bg": ["#2E1116", "#1C090C", "#100507"],
        "main": ["#FFFFFF", "#F7E5E8"],
        "gold0": "#FFFDF0",
        "gold1": "#FFE07D",
        "gold2": "#FFB340",
        "gold3": "#F07A1A",
        "bloom": "#FF6B4A",
        "accent": "#FFB340",
    },
    "midautumn": {
        "id": "emblem-midautumn",
        "label": "中秋夜读",
        "light": False,
        "bg": ["#121E3A", "#0B1328", "#060B18"],
        "main": ["#FFFFFF", "#DFE8F8"],
        "gold0": "#FFFDF2",
        "gold1": "#FFE99E",
        "gold2": "#F5C451",
        "gold3": "#D9921E",
        "bloom": "#F5C451",
        "accent": "#F5C451",
    },
}

# Pure <path> geometry in 100x100 canonical viewBox (no <rect> primitives for AAPT VectorDrawable parity)
PATHS = {
    "candle_body": "M34.1 40.5 H35.9 C37.78 40.5 39.3 42.02 39.3 43.9 V58.1 C39.3 59.98 37.78 61.5 35.9 61.5 H34.1 C32.22 61.5 30.7 59.98 30.7 58.1 V43.9 C30.7 42.02 32.22 40.5 34.1 40.5 Z",
    "candle_rim": "M33.3 40.5 H36.7 C38.14 40.5 39.3 41.66 39.3 43.1 C39.3 44.54 38.14 45.7 36.7 45.7 H33.3 C31.86 45.7 30.7 44.54 30.7 43.1 C30.7 41.66 31.86 40.5 33.3 40.5 Z",
    "flame_outer": "M35.0 16.5 C35.0 16.5 41.8 25.4 41.8 30.8 C41.8 34.6 38.8 37.6 35.0 37.6 C31.2 37.6 28.2 34.6 28.2 30.8 C28.2 25.4 35.0 16.5 35.0 16.5 Z",
    "flame_inner": "M35.0 25.0 C35.0 25.0 37.9 29.1 37.9 31.5 C37.9 33.1 36.6 34.4 35.0 34.4 C33.4 34.4 32.1 33.1 32.1 31.5 C32.1 29.1 35.0 25.0 35.0 25.0 Z",
    "cup_body": "M51.3 42.4 H67.3 C68.6 42.4 69.6 43.4 69.6 44.7 V53.0 C69.6 57.8 65.7 61.5 60.9 61.5 H57.7 C52.9 61.5 49.0 57.8 49.0 53.0 V44.7 C49.0 43.4 50.0 42.4 51.3 42.4 Z",
    "cup_handle": "M69.3 45.8 H72.0 C74.7 45.8 76.8 47.8 76.8 50.4 C76.8 53.0 74.7 55.0 72.0 55.0 H69.0",
    "cup_crema": "M54.55 45.9 H64.05 C64.91 45.9 65.6 46.59 65.6 47.45 C65.6 48.31 64.91 49.0 64.05 49.0 H54.55 C53.69 49.0 53.0 48.31 53.0 47.45 C53.0 46.59 53.69 45.9 54.55 45.9 Z",
    "steam_1": "M56.2 37.4 C56.2 34.5 60.0 34.0 60.0 30.8",
    "steam_2": "M63.2 38.0 C63.2 35.8 65.8 35.4 65.8 33.0",
    "book_left": "M16.2 68.4 C25.4 64.6 38.6 65.0 48.5 70.6 V80.0 C38.6 74.8 25.6 74.4 17.6 77.4 C16.5 77.8 15.3 77.0 15.3 75.8 V69.8 C15.3 69.2 15.6 68.6 16.2 68.4 Z",
    "book_right": "M83.8 68.4 C74.6 64.6 61.4 65.0 51.5 70.6 V80.0 C61.4 74.8 74.4 74.4 82.4 77.4 C83.5 77.8 84.7 77.0 84.7 75.8 V69.8 C84.7 69.2 84.4 68.6 83.8 68.4 Z",
}


def build_emblem_svg(
    p: dict,
    *,
    uid: str = "e",
    size: int = 512,
    radius: float = 22.5,
    include_bg: bool = True,
    include_border: bool = True,
    art_scale: float = 1.0,
) -> str:
    bloom_a0 = 0.30 if p["light"] else 0.48
    bloom_a1 = 0.10 if p["light"] else 0.16
    halo_a0 = 0.38 if p["light"] else 0.55
    sheen_a0 = 0.55 if p["light"] else 0.09
    border_stroke = "rgba(17,20,28,0.09)" if p["light"] else "rgba(255,255,255,0.11)"

    clip_def = f'<clipPath id="{uid}_c"><rect width="100" height="100" rx="{radius}"/></clipPath>' if radius > 0 else ""
    clip_attr = f' clip-path="url(#{uid}_c)"' if radius > 0 else ""

    bg_xml = ""
    if include_bg:
        bg_xml = f"""
    <rect width="100" height="100" fill="url(#{uid}_bg)"/>
    <rect width="100" height="100" fill="url(#{uid}_bloom)"/>"""

    border_xml = ""
    if include_bg and include_border and radius > 0:
        border_xml = f"""
    <rect width="100" height="100" fill="url(#{uid}_sheen)"/>
    <rect x="0.6" y="0.6" width="98.8" height="98.8" rx="{max(0.0, radius - 0.6):.1f}" fill="none" stroke="{border_stroke}" stroke-width="1"/>"""
    elif include_bg:
        border_xml = f'\n    <rect width="100" height="100" fill="url(#{uid}_sheen)"/>'

    fg_open = ""
    fg_close = ""
    if abs(art_scale - 1.0) > 1e-4:
        # Center around optical center (50, 48.25) -> (50, 50), matching Android translateY=19.20 parity
        fg_open = f'<g transform="translate(50 50) scale({art_scale:.4f}) translate(-50 -48.25)">'
        fg_close = "</g>"

    return f"""<svg width="{size}" height="{size}" viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <linearGradient id="{uid}_bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{p['bg'][0]}"/>
      <stop offset="56%" stop-color="{p['bg'][1]}"/>
      <stop offset="100%" stop-color="{p['bg'][2]}"/>
    </linearGradient>
    <radialGradient id="{uid}_bloom" cx="35%" cy="30%" r="64%">
      <stop offset="0%" stop-color="{p['bloom']}" stop-opacity="{bloom_a0}"/>
      <stop offset="38%" stop-color="{p['bloom']}" stop-opacity="{bloom_a1}"/>
      <stop offset="100%" stop-color="{p['bloom']}" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="{uid}_halo" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="{p['gold1']}" stop-opacity="{halo_a0}"/>
      <stop offset="100%" stop-color="{p['gold2']}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="{uid}_main" x1="0" y1="0" x2="0.25" y2="1">
      <stop offset="0%" stop-color="{p['main'][0]}"/>
      <stop offset="100%" stop-color="{p['main'][1]}"/>
    </linearGradient>
    <linearGradient id="{uid}_gold" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{p['gold1']}"/>
      <stop offset="50%" stop-color="{p['gold2']}"/>
      <stop offset="100%" stop-color="{p['gold3']}"/>
    </linearGradient>
    <radialGradient id="{uid}_orb" cx="46%" cy="62%" r="65%">
      <stop offset="0%" stop-color="{p['gold0']}"/>
      <stop offset="46%" stop-color="{p['gold1']}"/>
      <stop offset="100%" stop-color="{p['gold2']}"/>
    </radialGradient>
    <linearGradient id="{uid}_sheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="{sheen_a0}"/>
      <stop offset="34%" stop-color="#FFFFFF" stop-opacity="0"/>
    </linearGradient>
    {clip_def}
  </defs>
  <g{clip_attr}>{bg_xml}
    {fg_open}
    <circle cx="35" cy="29.5" r="17" fill="url(#{uid}_halo)"/>
    <path d="{PATHS['candle_body']}" fill="url(#{uid}_main)"/>
    <path d="{PATHS['candle_rim']}" fill="url(#{uid}_gold)" opacity="0.92"/>
    <path d="{PATHS['flame_outer']}" fill="url(#{uid}_orb)"/>
    <path d="{PATHS['flame_inner']}" fill="{p['gold0']}" opacity="0.95"/>
    <path d="{PATHS['cup_body']}" fill="url(#{uid}_main)"/>
    <path d="{PATHS['cup_handle']}" fill="none" stroke="url(#{uid}_main)" stroke-width="3.9" stroke-linecap="round"/>
    <path d="{PATHS['cup_crema']}" fill="url(#{uid}_gold)"/>
    <path d="{PATHS['steam_1']}" fill="none" stroke="url(#{uid}_gold)" stroke-width="2.6" stroke-linecap="round" opacity="0.90"/>
    <path d="{PATHS['steam_2']}" fill="none" stroke="url(#{uid}_gold)" stroke-width="2.1" stroke-linecap="round" opacity="0.52"/>
    <path d="{PATHS['book_left']}" fill="url(#{uid}_main)"/>
    <path d="{PATHS['book_right']}" fill="url(#{uid}_gold)"/>
    {fg_close}{border_xml}
  </g>
</svg>
"""


def build_background_only_svg(p: dict, *, uid: str = "b", size: int = 1024) -> str:
    bloom_a0 = 0.30 if p["light"] else 0.48
    bloom_a1 = 0.10 if p["light"] else 0.16
    sheen_a0 = 0.55 if p["light"] else 0.09
    return f"""<svg width="{size}" height="{size}" viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <linearGradient id="{uid}_bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{p['bg'][0]}"/>
      <stop offset="56%" stop-color="{p['bg'][1]}"/>
      <stop offset="100%" stop-color="{p['bg'][2]}"/>
    </linearGradient>
    <radialGradient id="{uid}_bloom" cx="35%" cy="30%" r="64%">
      <stop offset="0%" stop-color="{p['bloom']}" stop-opacity="{bloom_a0}"/>
      <stop offset="38%" stop-color="{p['bloom']}" stop-opacity="{bloom_a1}"/>
      <stop offset="100%" stop-color="{p['bloom']}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="{uid}_sheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="{sheen_a0}"/>
      <stop offset="34%" stop-color="#FFFFFF" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="100" height="100" fill="url(#{uid}_bg)"/>
  <rect width="100" height="100" fill="url(#{uid}_bloom)"/>
  <rect width="100" height="100" fill="url(#{uid}_sheen)"/>
</svg>
"""


def build_monochrome_svg(fill: str = "#000000", secondary_alpha: float = 0.55, size: int = 100, art_scale: float = 1.0, bg_hex: str | None = None) -> str:
    bg_el = f'  <rect width="100" height="100" fill="{bg_hex}"/>\n' if bg_hex else ""
    tf_open = f'  <g transform="translate(50 50) scale({art_scale:.4f}) translate(-50 -48.5)">\n' if abs(art_scale - 1.0) > 1e-4 else "  <g>\n"
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">
{bg_el}{tf_open}    <path fill="{fill}" d="{PATHS['candle_body']}"/>
    <path fill="{fill}" d="{PATHS['flame_outer']}"/>
    <path fill="{fill}" d="{PATHS['cup_body']}"/>
    <path fill="none" stroke="{fill}" stroke-width="4.2" stroke-linecap="round" d="{PATHS['cup_handle']}"/>
    <path fill="none" stroke="{fill}" stroke-width="2.8" stroke-linecap="round" opacity="{secondary_alpha:.2f}" d="{PATHS['steam_1']}"/>
    <path fill="{fill}" d="{PATHS['book_left']}"/>
    <path fill="{fill}" opacity="{secondary_alpha + 0.25:.2f}" d="{PATHS['book_right']}"/>
  </g>
</svg>
"""


def build_auto_svg() -> str:
    light_svg = build_emblem_svg(DAILY_PLATES["ceramic"], uid="au_l", size=100, radius=22.5)
    dark_svg = build_emblem_svg(DAILY_PLATES["amber"], uid="au_d", size=100, radius=22.5)
    # Extract <defs> and <g> bodies
    def split_svg(s: str) -> tuple[str, str]:
        defs = s.split("<defs>")[1].split("</defs>")[0]
        body = s.split("</defs>")[1].rsplit("</svg>", 1)[0]
        return defs, body

    ldefs, lbody = split_svg(light_svg)
    ddefs, dbody = split_svg(dark_svg)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
  <style>
    .dark-v {{ display: none; }}
    .light-v {{ display: inline; }}
    @media (prefers-color-scheme: dark) {{
      .dark-v {{ display: inline; }}
      .light-v {{ display: none; }}
    }}
  </style>
  <defs>{ldefs}{ddefs}  </defs>
  <g class="light-v">{lbody}  </g>
  <g class="dark-v">{dbody}  </g>
</svg>
"""


def build_wordmark_svg(dark: bool) -> str:
    p = DAILY_PLATES["amber" if dark else "ceramic"]
    icon = build_emblem_svg(p, uid="wm_d" if dark else "wm_l", size=100, radius=22.5)
    inner = icon.split('<svg width="100" height="100" viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">')[1].rsplit("</svg>", 1)[0]
    lin_col = "#F5F7FA" if dark else "#141821"
    do_col = "#FFB340" if dark else "#D97706"
    sub_col = "#8A92A3" if dark else "#64748B"
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="240" height="72" viewBox="0 0 240 72">
  <g transform="translate(10, 8) scale(0.56)">
{inner}
  </g>
  <text x="80" y="38" fill="{lin_col}" font-family="-apple-system, 'SF Pro Display', 'Inter', sans-serif" font-size="30" font-weight="650" letter-spacing="-0.02em">Lin<tspan fill="{do_col}" font-weight="750">Do</tspan></text>
  <text x="81" y="55" fill="{sub_col}" font-family="-apple-system, 'SF Pro Display', 'Inter', sans-serif" font-size="10.5" font-weight="500" letter-spacing="2.2">LINUX.DO EDITION</text>
</svg>
"""


def build_android_bg_xml(p: dict) -> str:
    b_alpha0 = "4D" if p["light"] else "7A"
    b_alpha1 = "1A" if p["light"] else "29"
    bloom_hex = p["bloom"].lstrip("#")
    return f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="100"
    android:viewportHeight="100">
    <path android:pathData="M0,0 H100 V100 H0 Z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:type="linear"
                android:startX="0"
                android:startY="0"
                android:endX="100"
                android:endY="100">
                <item android:offset="0" android:color="{p['bg'][0]}"/>
                <item android:offset="0.56" android:color="{p['bg'][1]}"/>
                <item android:offset="1" android:color="{p['bg'][2]}"/>
            </gradient>
        </aapt:attr>
    </path>
    <path android:pathData="M0,0 H100 V100 H0 Z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:type="radial"
                android:centerX="35"
                android:centerY="30"
                android:gradientRadius="64">
                <item android:offset="0" android:color="#{b_alpha0}{bloom_hex}"/>
                <item android:offset="0.38" android:color="#{b_alpha1}{bloom_hex}"/>
                <item android:offset="1" android:color="#00{bloom_hex}"/>
            </gradient>
        </aapt:attr>
    </path>
</vector>
"""


def build_android_fg_xml(p: dict) -> str:
    return f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <group
        android:translateX="18.00"
        android:translateY="19.20"
        android:scaleX="0.720000"
        android:scaleY="0.720000">
        <!-- Candle body & melted golden rim -->
        <path android:pathData="{PATHS['candle_body']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="30" android:startY="40" android:endX="40" android:endY="62">
                    <item android:offset="0" android:color="{p['main'][0]}"/>
                    <item android:offset="1" android:color="{p['main'][1]}"/>
                </gradient>
            </aapt:attr>
        </path>
        <path android:fillAlpha="0.92" android:pathData="{PATHS['candle_rim']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="30" android:startY="40" android:endX="40" android:endY="46">
                    <item android:offset="0" android:color="{p['gold1']}"/>
                    <item android:offset="0.5" android:color="{p['gold2']}"/>
                    <item android:offset="1" android:color="{p['gold3']}"/>
                </gradient>
            </aapt:attr>
        </path>
        <!-- Sculpted luminous teardrop flame -->
        <path android:pathData="{PATHS['flame_outer']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="radial" android:centerX="34.5" android:centerY="30.0" android:gradientRadius="14.0">
                    <item android:offset="0" android:color="{p['gold0']}"/>
                    <item android:offset="0.48" android:color="{p['gold1']}"/>
                    <item android:offset="1" android:color="{p['gold2']}"/>
                </gradient>
            </aapt:attr>
        </path>
        <path android:fillColor="{p['gold0']}" android:fillAlpha="0.95" android:pathData="{PATHS['flame_inner']}"/>
        <!-- Coffee cup body, C-handle, crema bar & steam curls -->
        <path android:pathData="{PATHS['cup_body']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="49" android:startY="42" android:endX="70" android:endY="62">
                    <item android:offset="0" android:color="{p['main'][0]}"/>
                    <item android:offset="1" android:color="{p['main'][1]}"/>
                </gradient>
            </aapt:attr>
        </path>
        <path
            android:strokeColor="{p['main'][0]}"
            android:strokeWidth="3.9"
            android:strokeLineCap="round"
            android:pathData="{PATHS['cup_handle']}"/>
        <path android:pathData="{PATHS['cup_crema']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="53" android:startY="46" android:endX="66" android:endY="49">
                    <item android:offset="0" android:color="{p['gold1']}"/>
                    <item android:offset="0.5" android:color="{p['gold2']}"/>
                    <item android:offset="1" android:color="{p['gold3']}"/>
                </gradient>
            </aapt:attr>
        </path>
        <path
            android:strokeColor="{p['gold2']}"
            android:strokeAlpha="0.90"
            android:strokeWidth="2.6"
            android:strokeLineCap="round"
            android:pathData="{PATHS['steam_1']}"/>
        <path
            android:strokeColor="{p['gold2']}"
            android:strokeAlpha="0.52"
            android:strokeWidth="2.1"
            android:strokeLineCap="round"
            android:pathData="{PATHS['steam_2']}"/>
        <!-- Symmetrical Open Book cradle -->
        <path android:pathData="{PATHS['book_left']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="15" android:startY="65" android:endX="49" android:endY="80">
                    <item android:offset="0" android:color="{p['main'][0]}"/>
                    <item android:offset="1" android:color="{p['main'][1]}"/>
                </gradient>
            </aapt:attr>
        </path>
        <path android:pathData="{PATHS['book_right']}">
            <aapt:attr name="android:fillColor">
                <gradient android:type="linear" android:startX="51" android:startY="65" android:endX="85" android:endY="80">
                    <item android:offset="0" android:color="{p['gold1']}"/>
                    <item android:offset="0.5" android:color="{p['gold2']}"/>
                    <item android:offset="1" android:color="{p['gold3']}"/>
                </gradient>
            </aapt:attr>
        </path>
    </group>
</vector>
"""


def build_android_mono_xml() -> str:
    return f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <group
        android:translateX="18.00"
        android:translateY="19.20"
        android:scaleX="0.720000"
        android:scaleY="0.720000">
        <path android:fillColor="#000000" android:pathData="{PATHS['candle_body']}"/>
        <path android:fillColor="#000000" android:pathData="{PATHS['flame_outer']}"/>
        <path android:fillColor="#000000" android:pathData="{PATHS['cup_body']}"/>
        <path android:strokeColor="#000000" android:strokeWidth="4.0" android:strokeLineCap="round" android:pathData="{PATHS['cup_handle']}"/>
        <path android:strokeColor="#000000" android:strokeAlpha="0.65" android:strokeWidth="2.6" android:strokeLineCap="round" android:pathData="{PATHS['steam_1']}"/>
        <path android:fillColor="#000000" android:pathData="{PATHS['book_left']}"/>
        <path android:fillColor="#000000" android:fillAlpha="0.75" android:pathData="{PATHS['book_right']}"/>
    </group>
</vector>
"""


def render_svg_batch_chrome(items: list[tuple[str, str, int]], tmp_dir: Path) -> dict[str, Image.Image]:
    """
    Render a list of (name, svg_xml, pixel_size) in a single Chrome headless pass at exact pixel_size x pixel_size,
    preserving alpha transparency (`--default-background-color=00000000`).
    """
    if not items:
        return {}
    # Arrange items in a horizontal strip if <= 4096 wide, else wrap rows
    tile_w = max(sz for _, _, sz in items)
    cols = min(4, len(items))
    rows = (len(items) + cols - 1) // cols
    canvas_w = cols * tile_w
    canvas_h = rows * tile_w

    cells_html = []
    coords: dict[str, tuple[int, int, int]] = {}
    for idx, (name, svg_xml, sz) in enumerate(items):
        c = idx % cols
        r = idx // cols
        x = c * tile_w
        y = r * tile_w
        coords[name] = (x, y, sz)
        cells_html.append(
            f'<div style="position:absolute;left:{x}px;top:{y}px;width:{sz}px;height:{sz}px;overflow:hidden">{svg_xml}</div>'
        )

    html = f"""<!DOCTYPE html><html><head><meta charset="utf-8"><style>
      html, body {{ margin:0; padding:0; width:{canvas_w}px; height:{canvas_h}px; background:transparent; overflow:hidden; }}
      svg {{ display:block; width:100%; height:100%; }}
    </style></head><body>{"".join(cells_html)}</body></html>"""
    html_path = tmp_dir / f"batch_{len(items)}_{tile_w}.html"
    png_path = tmp_dir / f"batch_{len(items)}_{tile_w}.png"
    html_path.write_text(html, encoding="utf-8")

    subprocess.run(
        [
            CHROME,
            "--headless=new",
            "--disable-gpu",
            "--default-background-color=00000000",
            f"--window-size={canvas_w},{canvas_h}",
            "--force-device-scale-factor=1",
            f"--screenshot={png_path}",
            f"file://{html_path}",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    sheet = Image.open(png_path).convert("RGBA")
    result: dict[str, Image.Image] = {}
    for name, (x, y, sz) in coords.items():
        result[name] = sheet.crop((x, y, x + sz, y + sz))
    return result


def mask_circle(img: Image.Image) -> Image.Image:
    size = img.size[0]
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    mask = Image.new("L", (size * 2, size * 2), 0)
    draw = ImageDraw.Draw(mask)
    draw.ellipse((0, 0, size * 2 - 1, size * 2 - 1), fill=255)
    mask = mask.resize((size, size), Image.Resampling.LANCZOS)
    out.paste(img, (0, 0), mask)
    return out


HARMONY_LAYERED_FOREGROUND_SCALE = 0.94
HARMONY_START_ICON_RADIUS = round(100.0 * 14.0 / 54.0, 2)  # 25.93% native HarmonyOS squircle


def update_harmony_only() -> int:
    """Regenerate only HarmonyOS layered foregrounds/backgrounds, start-window icons, and design-tokens.json."""
    OUT.mkdir(parents=True, exist_ok=True)
    hm_root = OUT / "harmonyos"
    with tempfile.TemporaryDirectory(prefix="lindo-brand-v5-hm-") as td:
        tmp = Path(td)
        batch_items: list[tuple[str, str, int]] = []
        for k, p in DAILY_PLATES.items():
            batch_items.append((f"hm_bg_{k}", build_background_only_svg(p, uid=f"hb_{k}", size=1024), 1024))
            batch_items.append(
                (
                    f"hm_fg_{k}",
                    build_emblem_svg(
                        p,
                        uid=f"hf_{k}",
                        size=1024,
                        radius=0.0,
                        include_bg=False,
                        include_border=False,
                        art_scale=HARMONY_LAYERED_FOREGROUND_SCALE,
                    ),
                    1024,
                )
            )
            batch_items.append(
                (
                    f"hm_start_{k}",
                    build_emblem_svg(
                        p,
                        uid=f"hs_{k}",
                        size=512,
                        radius=HARMONY_START_ICON_RADIUS,
                        include_bg=True,
                        include_border=False,
                        art_scale=0.98,
                    ),
                    512,
                )
            )
        imgs = render_svg_batch_chrome(batch_items, tmp)
        for k in DAILY_PLATES:
            d = hm_root / f"emblem-{k}"
            d.mkdir(parents=True, exist_ok=True)
            imgs[f"hm_bg_{k}"].convert("RGB").save(d / "background.png", optimize=True)
            imgs[f"hm_fg_{k}"].convert("RGBA").save(d / "foreground.png", optimize=True)
            imgs[f"hm_start_{k}"].convert("RGBA").save(d / "start-icon-512.png", optimize=True)
            (d / "layered_image.json").write_text(
                json.dumps(
                    {
                        "layered-image": {
                            "background": f"$media:lindo_emblem_{k}_background",
                            "foreground": f"$media:lindo_emblem_{k}_foreground",
                        }
                    },
                    indent=2,
                )
                + "\n",
                encoding="utf-8",
            )

    tokens_path = OUT / "design-tokens.json"
    if tokens_path.is_file():
        tokens = json.loads(tokens_path.read_text(encoding="utf-8"))
        tokens.setdefault("opticalScale", {})["harmonyLayeredForeground"] = HARMONY_LAYERED_FOREGROUND_SCALE
        tokens_path.write_text(json.dumps(tokens, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    print(
        f"Updated Brand v5 HarmonyOS layered assets (art_scale={HARMONY_LAYERED_FOREGROUND_SCALE}) at {hm_root}"
    )
    return 0


def main() -> int:
    if sys.argv[1:] == ["--harmony-only"]:
        return update_harmony_only()

    preserved_preview: bytes | None = None
    existing_preview = OUT / "preview" / "sheet-overview.png"
    if existing_preview.is_file():
        preserved_preview = existing_preview.read_bytes()

    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True, exist_ok=True)

    # 1. Write SVGs
    svg_dir = OUT / "svg"
    seasonal_dir = svg_dir / "seasonal"
    svg_dir.mkdir(parents=True, exist_ok=True)
    seasonal_dir.mkdir(parents=True, exist_ok=True)

    for k, p in DAILY_PLATES.items():
        (svg_dir / f"emblem-{k}.svg").write_text(build_emblem_svg(p, uid=f"em_{k}", size=512, radius=22.5), encoding="utf-8")
    for k, p in SEASONAL_PLATES.items():
        (seasonal_dir / f"emblem-{k}.svg").write_text(build_emblem_svg(p, uid=f"se_{k}", size=512, radius=22.5), encoding="utf-8")
    (svg_dir / "emblem-auto.svg").write_text(build_auto_svg(), encoding="utf-8")
    (svg_dir / "emblem-monochrome.svg").write_text(build_monochrome_svg("#000000", 0.55, 100), encoding="utf-8")
    (svg_dir / "emblem-wordmark-dark.svg").write_text(build_wordmark_svg(True), encoding="utf-8")
    (svg_dir / "emblem-wordmark-light.svg").write_text(build_wordmark_svg(False), encoding="utf-8")

    # 2. Write Android VectorDrawable XMLs & adaptive-icon manifests
    android_res = OUT / "android" / "res"
    for sub in ("drawable", "drawable-night", "mipmap-anydpi-v26", "mipmap-anydpi"):
        (android_res / sub).mkdir(parents=True, exist_ok=True)

    (android_res / "drawable" / "ic_lindo_emblem_mono.xml").write_text(build_android_mono_xml(), encoding="utf-8")

    # Auto = ceramic (light default) in drawable/, amber (dark default) in drawable-night/
    (android_res / "drawable" / "ic_lindo_emblem_auto_bg.xml").write_text(build_android_bg_xml(DAILY_PLATES["ceramic"]), encoding="utf-8")
    (android_res / "drawable" / "ic_lindo_emblem_auto_fg.xml").write_text(build_android_fg_xml(DAILY_PLATES["ceramic"]), encoding="utf-8")
    (android_res / "drawable-night" / "ic_lindo_emblem_auto_bg.xml").write_text(build_android_bg_xml(DAILY_PLATES["amber"]), encoding="utf-8")
    (android_res / "drawable-night" / "ic_lindo_emblem_auto_fg.xml").write_text(build_android_fg_xml(DAILY_PLATES["amber"]), encoding="utf-8")

    for k, p in DAILY_PLATES.items():
        (android_res / "drawable" / f"ic_lindo_emblem_{k}_bg.xml").write_text(build_android_bg_xml(p), encoding="utf-8")
        (android_res / "drawable" / f"ic_lindo_emblem_{k}_fg.xml").write_text(build_android_fg_xml(p), encoding="utf-8")

    for name in ("auto", "amber", "ceramic", "sunset", "champagne"):
        (android_res / "mipmap-anydpi-v26" / f"ic_lindo_emblem_{name}.xml").write_text(
            f"""<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_lindo_emblem_{name}_bg"/>
    <foreground android:drawable="@drawable/ic_lindo_emblem_{name}_fg"/>
    <monochrome android:drawable="@drawable/ic_lindo_emblem_mono"/>
</adaptive-icon>
""",
            encoding="utf-8",
        )
        (android_res / "mipmap-anydpi" / f"ic_lindo_emblem_{name}.xml").write_text(
            f"""<layer-list xmlns:android="http://schemas.android.com/apk/res/android">
    <item android:drawable="@drawable/ic_lindo_emblem_{name}_bg"/>
    <item android:drawable="@drawable/ic_lindo_emblem_{name}_fg"/>
</layer-list>
""",
            encoding="utf-8",
        )

    # 3. Rasterize 1024px masters via Chrome headless (single fast passes!)
    with tempfile.TemporaryDirectory(prefix="lindo-brand-v5-") as td:
        tmp = Path(td)

        # Batch A: 4 full-bleed square 1024px (iOS / macOS source) + 4 rounded squircle 1024px (Windows/Linux/Web/Android/Preview)
        batch_a_items: list[tuple[str, str, int]] = []
        for k, p in DAILY_PLATES.items():
            # Full-bleed square (0 radius, art scaled 0.90 so iOS/macOS edge breathing room feels generous)
            batch_a_items.append((f"full_{k}", build_emblem_svg(p, uid=f"f_{k}", size=1024, radius=0.0, include_border=False, art_scale=0.92), 1024))
            # Rounded squircle 22.5% (exact in-app/Windows/Linux/Web tile)
            batch_a_items.append((f"sq_{k}", build_emblem_svg(p, uid=f"sq_{k}", size=1024, radius=22.5, include_border=True, art_scale=1.0), 1024))
        imgs_a = render_svg_batch_chrome(batch_a_items, tmp)

        # Batch B: HarmonyOS layered 1024px backgrounds, foregrounds & borderless 512px start-window icons
        batch_b_items: list[tuple[str, str, int]] = []
        for k, p in DAILY_PLATES.items():
            batch_b_items.append((f"hm_bg_{k}", build_background_only_svg(p, uid=f"hb_{k}", size=1024), 1024))
            batch_b_items.append(
                (
                    f"hm_fg_{k}",
                    build_emblem_svg(
                        p,
                        uid=f"hf_{k}",
                        size=1024,
                        radius=0.0,
                        include_bg=False,
                        include_border=False,
                        art_scale=HARMONY_LAYERED_FOREGROUND_SCALE,
                    ),
                    1024,
                )
            )
            batch_b_items.append(
                (
                    f"hm_start_{k}",
                    build_emblem_svg(
                        p,
                        uid=f"hs_{k}",
                        size=512,
                        radius=HARMONY_START_ICON_RADIUS,
                        include_bg=True,
                        include_border=False,
                        art_scale=0.98,
                    ),
                    512,
                )
            )
        imgs_b = render_svg_batch_chrome(batch_b_items, tmp)

        # Batch C: Monochrome / Tray / iOS Tinted
        batch_c_items: list[tuple[str, str, int]] = [
            ("ios_tinted", build_monochrome_svg("#FFFFFF", 0.65, 1024, art_scale=0.80, bg_hex="#000000"), 1024),
            ("tray_black", build_monochrome_svg("#000000", 0.65, 256, art_scale=1.05), 256),
            ("tray_white", build_monochrome_svg("#FFFFFF", 0.72, 256, art_scale=1.05), 256),
        ]
        imgs_c = render_svg_batch_chrome(batch_c_items, tmp)

        # 4. iOS 1024px opaque RGB AppIcons + Tinted
        ios_dir = OUT / "ios"
        ios_dir.mkdir(parents=True, exist_ok=True)
        for k in DAILY_PLATES:
            imgs_a[f"full_{k}"].convert("RGB").save(ios_dir / f"AppIcon-emblem-{k}-1024.png", optimize=True)
        imgs_c["ios_tinted"].convert("RGB").save(ios_dir / "AppIcon-emblem-tinted-1024.png", optimize=True)

        # 5. HarmonyOS NEXT layered assets
        hm_root = OUT / "harmonyos"
        for k in DAILY_PLATES:
            d = hm_root / f"emblem-{k}"
            d.mkdir(parents=True, exist_ok=True)
            imgs_b[f"hm_bg_{k}"].convert("RGB").save(d / "background.png", optimize=True)
            imgs_b[f"hm_fg_{k}"].convert("RGBA").save(d / "foreground.png", optimize=True)
            imgs_b[f"hm_start_{k}"].convert("RGBA").save(d / "start-icon-512.png", optimize=True)
            imgs_a[f"sq_{k}"].resize((256, 256), Image.Resampling.LANCZOS).save(d / "preview-256.png", optimize=True)
            (d / "layered_image.json").write_text(
                json.dumps(
                    {
                        "layered-image": {
                            "background": f"$media:lindo_emblem_{k}_background",
                            "foreground": f"$media:lindo_emblem_{k}_foreground",
                        }
                    },
                    indent=2,
                )
                + "\n",
                encoding="utf-8",
            )

        # 6. Android legacy mipmap PNGs (48/72/96/144/192)
        densities = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
        for dens, px in densities.items():
            ddir = android_res / f"mipmap-{dens}"
            ddir.mkdir(parents=True, exist_ok=True)
            for k in DAILY_PLATES:
                sq = imgs_a[f"sq_{k}"].resize((px, px), Image.Resampling.LANCZOS)
                sq.save(ddir / f"ic_launcher_emblem_{k}.png", optimize=True)
                cir = mask_circle(imgs_a[f"full_{k}"].resize((px, px), Image.Resampling.LANCZOS))
                cir.save(ddir / f"ic_launcher_emblem_{k}_round.png", optimize=True)

        # 7. Desktop macOS (canonical HIG .icns via generate_macos_app_icon.py!), Windows .ico, Linux hicolor, tray
        macos_dir = OUT / "desktop" / "macos"
        win_dir = OUT / "desktop" / "windows"
        linux_dir = OUT / "desktop" / "linux"
        dropin_dir = OUT / "desktop" / "tauri-icons-dropin"
        for d in (macos_dir, win_dir, linux_dir, dropin_dir):
            d.mkdir(parents=True, exist_ok=True)

        # Tray icons
        tray_black_256 = imgs_c["tray_black"]
        tray_white_256 = imgs_c["tray_white"]
        tray_black_256.resize((66, 66), Image.Resampling.LANCZOS).save(macos_dir / "tray.png", optimize=True)
        tray_black_256.resize((22, 22), Image.Resampling.LANCZOS).save(macos_dir / "trayTemplate.png", optimize=True)
        tray_black_256.resize((44, 44), Image.Resampling.LANCZOS).save(macos_dir / "trayTemplate@2x.png", optimize=True)
        tray_white_256.resize((32, 32), Image.Resampling.LANCZOS).save(win_dir / "tray-light.png", optimize=True)
        tray_white_256.resize((32, 32), Image.Resampling.LANCZOS).save(linux_dir / "tray-light.png", optimize=True)

        for k in DAILY_PLATES:
            src_1024 = tmp / f"macos_src_{k}.png"
            imgs_a[f"full_{k}"].convert("RGB").save(src_1024)
            gen_out = tmp / f"macos_gen_{k}"
            subprocess.run(
                [sys.executable, str(MACOS_ICON_SCRIPT), "generate", str(src_1024), "--out", str(gen_out), "--crop", "full"],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            shutil.copyfile(gen_out / "icon.icns", macos_dir / f"emblem-{k}.icns")
            # Also save the exact HIG-framed 1024 PNG (from iconset) or rounded 1024 PNG
            imgs_a[f"sq_{k}"].save(macos_dir / f"emblem-{k}-1024.png", optimize=True)

            # Verify canonical macOS bounds on amber & ceramic
            if k in ("amber", "ceramic"):
                subprocess.run(
                    [sys.executable, str(MACOS_ICON_SCRIPT), "compare-icns", str(macos_dir / f"emblem-{k}.icns")],
                    check=True,
                )

            # Windows multi-frame ICO
            imgs_a[f"sq_{k}"].save(
                win_dir / f"emblem-{k}.ico",
                format="ICO",
                sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
            )

            # Linux hicolor PNGs
            ldir = linux_dir / f"emblem-{k}"
            ldir.mkdir(parents=True, exist_ok=True)
            for sz in (512, 256, 128, 64, 48, 32, 16):
                imgs_a[f"sq_{k}"].resize((sz, sz), Image.Resampling.LANCZOS).save(ldir / f"{sz}x{sz}.png", optimize=True)

            # Tauri icons drop-in defaults to `emblem-amber` (dark system flagship)
            if k == "amber":
                shutil.copyfile(gen_out / "icon.icns", dropin_dir / "icon.icns")
                shutil.copyfile(win_dir / "emblem-amber.ico", dropin_dir / "icon.ico")
                shutil.copyfile(gen_out / "icon.png", dropin_dir / "icon.png")
                shutil.copyfile(gen_out / "128x128@2x.png", dropin_dir / "128x128@2x.png")
                shutil.copyfile(gen_out / "128x128.png", dropin_dir / "128x128.png")
                shutil.copyfile(gen_out / "32x32.png", dropin_dir / "32x32.png")
                shutil.copyfile(macos_dir / "tray.png", dropin_dir / "tray.png")

        # 8. Web / PWA icons
        web_dir = OUT / "web"
        web_dir.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(svg_dir / "emblem-auto.svg", web_dir / "favicon.svg")
        imgs_a["sq_amber"].resize((48, 48), Image.Resampling.LANCZOS).save(web_dir / "favicon.png", optimize=True)
        imgs_a["sq_amber"].resize((180, 180), Image.Resampling.LANCZOS).save(web_dir / "apple-touch-icon.png", optimize=True)
        imgs_a["sq_amber"].resize((192, 192), Image.Resampling.LANCZOS).save(web_dir / "icon-192.png", optimize=True)
        imgs_a["sq_amber"].resize((512, 512), Image.Resampling.LANCZOS).save(web_dir / "icon-512.png", optimize=True)
        for k in DAILY_PLATES:
            wdir = web_dir / f"emblem-{k}"
            wdir.mkdir(parents=True, exist_ok=True)
            imgs_a[f"sq_{k}"].resize((32, 32), Image.Resampling.LANCZOS).save(wdir / "favicon-32.png", optimize=True)
            imgs_a[f"sq_{k}"].resize((48, 48), Image.Resampling.LANCZOS).save(wdir / "favicon-48.png", optimize=True)
            imgs_a[f"sq_{k}"].resize((180, 180), Image.Resampling.LANCZOS).save(wdir / "apple-touch-icon.png", optimize=True)
            imgs_a[f"sq_{k}"].resize((192, 192), Image.Resampling.LANCZOS).save(wdir / "icon-192.png", optimize=True)
            imgs_a[f"sq_{k}"].resize((512, 512), Image.Resampling.LANCZOS).save(wdir / "icon-512.png", optimize=True)
            imgs_a[f"full_{k}"].convert("RGB").resize((512, 512), Image.Resampling.LANCZOS).save(wdir / "maskable-512.png", optimize=True)

    # 9. Copy crisp preview overview PNG
    preview_dir = OUT / "preview"
    preview_dir.mkdir(parents=True, exist_ok=True)
    src_preview = Path("/Users/lucas/.gemini/antigravity/brain/836a5e48-f9d9-40c3-9220-0598c4051d5d/lindo_book_candle_coffee_master_v12_preview.png")
    if src_preview.is_file():
        shutil.copyfile(src_preview, preview_dir / "sheet-overview.png")
    elif preserved_preview is not None:
        (preview_dir / "sheet-overview.png").write_bytes(preserved_preview)

    # 10. Write design-tokens.json SSOT
    tokens = {
        "brandVersion": "v5",
        "concept": "书页托光 · 书烛咖一体化徽章 (Open Book L + Glowing Candle i + Coffee Cup n)",
        "canvas": "100x100",
        "opticalScale": {
            "macosSquircle": 0.92,
            "macosStandardAlphaTemplate": "generate-macos-app-icon canonical 824x822 @ 1024",
            "androidAdaptiveSafeScale": 0.72,
            "androidAdaptiveCanvasDp": 108,
            "iosFullBleed": 0.92,
            "harmonyLayeredForeground": HARMONY_LAYERED_FOREGROUND_SCALE,
        },
        "defaults": {
            "dark": "emblem-amber",
            "light": "emblem-ceramic",
            "autoKey": "emblem_auto",
            "fallback": "emblem-amber",
        },
        "pickerOrder": [
            "emblem_auto",
            "emblem_amber",
            "emblem_ceramic",
            "emblem_sunset",
            "emblem_champagne",
            "lin_auto",
            "lin_amber",
            "lin_ceramic",
            "lin_sunset",
            "lin_champagne",
        ],
        "existingIconsPolicy": "preserve_all_after_brand_v5 (Lin v4 + Lindo-chan 5 + LINUX DO + Office 4)",
        "palettes": {p["id"]: p for p in DAILY_PLATES.values()},
        "seasonalPalettes": {p["id"]: p for p in SEASONAL_PLATES.values()},
        "paths": PATHS,
    }
    (OUT / "design-tokens.json").write_text(json.dumps(tokens, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    print(f"Generated complete Brand v5 asset suite at {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
