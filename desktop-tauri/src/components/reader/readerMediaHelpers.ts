// @contract
// Owned state:    none (pure DOM gallery collector for post/topic image lightbox)
// Inputs/Events:  collectLightboxGalleryForTarget, extractLightboxImageSrc
// Forbidden:      network calls, state mutation, direct DOM writes
// Log tag:        [desktop.reader.media]
// Targeted test:  cd desktop-tauri && npx vitest run src/__tests__/readerInteractions.test.ts

import { isDirectImageAssetHref } from "../../lib/cooked";

const TRANSPARENT_1PX_PREFIX = "data:image/gif;base64,R0lGODlhAQAB";

export interface LightboxGallerySelection {
  src: string;
  images: string[];
  index: number;
}

export function extractLightboxImageSrc(img: HTMLImageElement): string {
  const candidates = [
    img.getAttribute("data-full-src"),
    img.getAttribute("data-canonical-src"),
    img.getAttribute("data-lindo-src"),
    img.currentSrc,
    img.getAttribute("src"),
  ];
  for (const raw of candidates) {
    const clean = (raw || "").trim();
    if (clean && !clean.startsWith(TRANSPARENT_1PX_PREFIX)) {
      return clean;
    }
  }
  return "";
}

function isNonLightboxLinkedImage(img: HTMLImageElement): boolean {
  if (img.closest("[data-post-signature]")) return true;
  if (img.closest('a[data-image-link="1"], aside.onebox')) return true;
  const anchor = img.closest<HTMLAnchorElement>("a[href]");
  if (!anchor) return false;
  if (anchor.classList.contains("lightbox") || anchor.closest(".lightbox-wrapper")) {
    return false;
  }
  const href = (anchor.getAttribute("href") || "").trim();
  return Boolean(href && !isDirectImageAssetHref(href));
}

function collectFromScope(
  scope: HTMLElement | null,
  target: HTMLImageElement,
  altKey: boolean
): string[] {
  if (!scope) return [];
  const list: string[] = [];
  scope
    .querySelectorAll<HTMLImageElement>(
      ".lindo-cooked img:not(.emoji):not(.avatar):not(.site-icon)"
    )
    .forEach((im) => {
      if (im !== target) {
        if (im.closest("[data-post-signature]")) return;
        if (im.closest('a[data-image-link="1"], aside.onebox')) return;
        if (!altKey && isNonLightboxLinkedImage(im)) return;
      }
      const s = extractLightboxImageSrc(im);
      if (s && !list.includes(s)) {
        list.push(s);
      }
    });
  return list;
}

/**
 * Collects all viewable images from the clicked floor; if the floor has only 1 image,
 * automatically expands to all loaded floors in the topic container so users can browse
 * multi-floor photo threads continuously with Left/Right arrows or horizontal swipes.
 */
export function collectLightboxGalleryForTarget(
  target: HTMLImageElement,
  postScope: HTMLElement | null,
  topicScope: HTMLElement | null,
  altKey: boolean
): LightboxGallerySelection | null {
  const fullSrc = extractLightboxImageSrc(target);
  if (!fullSrc) return null;

  let images = collectFromScope(postScope || topicScope, target, altKey);
  if (images.length <= 1 && topicScope && topicScope !== postScope) {
    const topicImages = collectFromScope(topicScope, target, altKey);
    if (topicImages.length > images.length) {
      images = topicImages;
    }
  }
  if (!images.includes(fullSrc)) {
    images = [fullSrc, ...images];
  }
  const index = Math.max(0, images.indexOf(fullSrc));
  return { src: fullSrc, images, index };
}
