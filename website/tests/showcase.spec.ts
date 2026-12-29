import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

test("the hero brand emblem stays centered beside the LinDo wordmark in light and dark themes", async ({ page }) => {
  await page.goto("./");
  const title = page.getByRole("heading", { level: 1, name: "LinDo", exact: true });
  const emblem = title.locator(".hero-avatar");

  for (const [themeLabel, expectedSrc] of [
    ["浅色", "/brand/emblem-ceramic.svg"],
    ["深色", "/brand/emblem-amber.svg"],
  ] as const) {
    await page.getByRole("group", { name: "切换预览主题" }).getByRole("button", { name: themeLabel }).click();
    const visibleImg = emblem.locator(`img[src$="${expectedSrc}"]`);
    await expect(visibleImg).toBeVisible();
    await expect.poll(() => visibleImg.evaluate((img) => (img as HTMLImageElement).naturalWidth)).toBeGreaterThan(0);
  }

  for (const width of [360, 768, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const mark = await emblem.boundingBox();
    const word = await title.getByText("LinDo", { exact: true }).boundingBox();
    expect(mark!.x + mark!.width).toBeLessThan(word!.x);
    expect(Math.abs((mark!.x + word!.x + word!.width) / 2 - width / 2)).toBeLessThan(2);
  }
});

test("the README and single-focus gallery share the same four themed screenshots", async ({ page }) => {
  const readme = readFileSync(resolve(__dirname, "../../README.md"), "utf8");
  await page.goto("./");
  const tabs = page.getByRole("tablist", { name: "各端界面" });
  const collected: Record<"light" | "dark", string[]> = { light: [], dark: [] };

  for (const label of ["桌面端", "手机", "折叠屏", "平板"]) {
    await tabs.getByRole("tab", { name: label, exact: true }).click();
    const panel = page.getByRole("tabpanel");
    for (const theme of ["light", "dark"] as const) {
      const src = await panel.locator(`.theme-shot-${theme}`).getAttribute("src");
      collected[theme].push(src!.split("/shots/")[1]);
    }
  }

  for (const theme of ["light", "dark"] as const) {
    const readmeSources = await page.evaluate(
      ({ readme, theme }) =>
        Array.from(
          new DOMParser()
            .parseFromString(readme, "text/html")
            .querySelectorAll(`picture source[media="(prefers-color-scheme: ${theme})"][srcset*="website/public/shots/"]`),
          (source) => source.getAttribute("srcset")!.replace("website/public/shots/", "")
        ),
      { readme, theme }
    );
    expect(collected[theme]).toHaveLength(4);
    expect(readmeSources).toEqual(collected[theme]);
  }
});

for (const width of [360, 768, 1440]) {
  test(`single-focus device stage switches cleanly without horizontal overflow at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("./");
    const tabs = page.getByRole("tablist", { name: "各端界面" });
    await expect(tabs.getByRole("tab")).toHaveCount(4);

    for (const theme of ["浅色", "深色"]) {
      const toggle = page.getByRole("group", { name: "切换预览主题" }).getByRole("button", { name: theme });
      await toggle.click();
      await expect(toggle).toHaveAttribute("aria-pressed", "true");

      for (const label of ["桌面端", "手机", "折叠屏", "平板"]) {
        const tab = tabs.getByRole("tab", { name: label, exact: true });
        await tab.click();
        await expect(tab).toHaveAttribute("aria-selected", "true");

        const panel = page.getByRole("tabpanel");
        const visibleImg = panel.locator("img:visible");
        await expect(visibleImg).toHaveCount(1);
        await visibleImg.scrollIntoViewIfNeeded();
        await expect
          .poll(() =>
            visibleImg.evaluate((img) => img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0)
          )
          .toBe(true);

        const box = await visibleImg.boundingBox();
        expect(box!.width).toBeGreaterThan(220);
        expect(box!.x).toBeGreaterThanOrEqual(0);
        expect(box!.x + box!.width).toBeLessThanOrEqual(width + 1);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      }
    }

    await tabs.getByRole("tab", { name: "折叠屏", exact: true }).click();
    const trigger = page.getByRole("tabpanel").getByRole("button", { name: "放大折叠屏截图" });
    await trigger.click();
    const dialog = page.getByRole("dialog", { name: "界面大图" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "折叠屏", exact: true })).toHaveAttribute("aria-pressed", "true");
    await dialog.getByRole("button", { name: "平板", exact: true }).click();
    await expect(dialog.getByRole("button", { name: "平板", exact: true })).toHaveAttribute("aria-pressed", "true");
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
  });
}

test("the feature guide opens all five full-resolution captures under the Pages base path", async ({ page }) => {
  await page.goto("./docs/features/");
  const links = page.getByRole("link", { name: /^查看原图/ });
  await expect(links).toHaveCount(5);
  for (const link of await links.all()) {
    await link.scrollIntoViewIfNeeded();
    const img = link.locator("img");
    await img.evaluate((node) => (node as HTMLImageElement).decode());
    expect(
      await img.evaluate((node) => {
        const picture = node as HTMLImageElement;
        return (
          picture.src === picture.closest("a")?.href &&
          picture.naturalWidth === Number(picture.getAttribute("width")) &&
          picture.naturalHeight === Number(picture.getAttribute("height"))
        );
      })
    ).toBe(true);
  }
});

test("the release link leads to the current release notes without duplicate entries", async ({ page }) => {
  await page.goto("./");
  const link = page.locator("#download").getByRole("link", { name: /更新日志/ });
  const tag = (await link.innerText()).match(/\d+\.\d+\.\d+/)?.[0];
  await link.click();
  await expect(page.getByRole("heading", { level: 1, name: "更新日志" })).toBeVisible();
  const first = page.locator("main ol > li").first();
  await expect(first).toContainText(tag ? `v${tag}` : /v\d+\.\d+\.\d+/);
  if (tag) await expect(page.getByText(`v${tag}`, { exact: true })).toHaveCount(1);
});
