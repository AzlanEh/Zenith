import { test, expect } from "@playwright/test";

test.describe("Limit Popup HUD", () => {
  test("renders translucent focus-mode HUD at 440x248 with keyboard focus and zero overflow", async ({
    page,
  }) => {
    const errors: Error[] = [];
    page.on("pageerror", (err) => errors.push(err));

    await page.setViewportSize({ width: 440, height: 248 });
    await page.goto("/limit-popup?app=Discord&reason=focus_mode&alpha=1");

    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await expect(page).toHaveTitle("Zenith - App Blocked");

    const html = page.locator("html");
    await expect(html).toHaveAttribute("data-hud-window", "true");
    await expect(html).toHaveAttribute("data-hud-alpha", "true");

    const bodyBg = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    );
    expect(bodyBg).toBe("rgba(0, 0, 0, 0)");

    await expect(
      page.getByRole("heading", { level: 1, name: "Discord" }),
    ).toBeVisible();
    await expect(page.getByText("Focus Active")).toBeVisible();
    await expect(page.getByRole("button", { name: "Close App" })).toBeVisible();
    await expect(page.getByRole("button", { name: "End Focus" })).toBeVisible();

    const hasHorizontalOverflow = await page.evaluate(
      () =>
        document.documentElement.scrollWidth >
        document.documentElement.clientWidth,
    );
    expect(hasHorizontalOverflow).toBe(false);

    await page.keyboard.press("Tab");
    const dismissButton = page.getByRole("button", { name: "Dismiss popup" });
    await expect(dismissButton).toBeFocused();

    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Close App" })).toBeFocused();

    await page.keyboard.press("Escape");
    expect(errors).toEqual([]);
  });

  test("renders opaque daily-limit HUD at 320x256 and reflows at 200% text scale", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 320, height: 256 });
    await page.goto("/limit-popup?app=Chrome&reason=daily_limit&alpha=0");

    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();

    const html = page.locator("html");
    await expect(html).toHaveAttribute("data-hud-window", "true");
    await expect(html).not.toHaveAttribute("data-hud-alpha");

    const bodyBg = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    );
    expect(bodyBg).not.toBe("rgba(0, 0, 0, 0)");

    await expect(
      page.getByRole("heading", { level: 1, name: "Chrome" }),
    ).toBeVisible();
    await expect(page.getByText("Limit Reached")).toBeVisible();
    await expect(page.getByRole("button", { name: "Quit App" })).toBeVisible();

    await page.keyboard.press("Tab");
    await expect(
      page.getByRole("button", { name: "Dismiss popup" }),
    ).toBeFocused();

    await page.evaluate(() => {
      document.documentElement.style.fontSize = "32px";
    });
    const hasOverflowAt200 = await page.evaluate(
      () =>
        document.documentElement.scrollWidth >
        document.documentElement.clientWidth,
    );
    expect(hasOverflowAt200).toBe(false);
  });

  test("handles Escape key via Tauri window close and syncs theme live over storage events", async ({
    context,
    page,
  }) => {
    await page.addInitScript(() => {
      (window as unknown as { __hudClosed: number }).__hudClosed = 0;
      (window as unknown as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "limit-popup" },
          windows: [{ label: "limit-popup" }],
        },
        transformCallback: () => 1,
        invoke: async (cmd: string) => {
          if (cmd === "plugin:window|close") {
            (window as unknown as { __hudClosed: number }).__hudClosed += 1;
            return null;
          }
          if (cmd === "plugin:event|listen") {
            return 1;
          }
          if (cmd === "get_focus_settings") {
            return { emergency_access_minutes: 15 };
          }
          return null;
        },
      };
    });

    await page.setViewportSize({ width: 440, height: 248 });
    await page.goto("/limit-popup?app=Discord&reason=focus_mode&alpha=1");

    await expect(
      page.getByRole("heading", { level: 1, name: "Discord" }),
    ).toBeVisible();

    const mainPage = await context.newPage();
    await mainPage.goto("/limit-popup?app=Discord&reason=focus_mode&alpha=1");
    await mainPage.evaluate(() => {
      localStorage.setItem("zenith-theme", "dark");
    });
    await expect(page.locator("html")).toHaveClass(/dark/);

    await mainPage.evaluate(() => {
      localStorage.setItem("zenith-theme", "light");
    });
    await expect(page.locator("html")).not.toHaveClass(/dark/);
    await mainPage.close();

    await page.keyboard.press("Escape");
    await expect
      .poll(() =>
        page.evaluate(
          () => (window as unknown as { __hudClosed: number }).__hudClosed,
        ),
      )
      .toBe(1);
  });
});
