import { expect, test } from "@playwright/test";

test("public homepage visual baseline @visual", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page).toHaveScreenshot("homepage-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });
});

test("public homepage mobile visual baseline @visual", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page).toHaveScreenshot("homepage-mobile.png", {
    fullPage: true,
    animations: "disabled",
  });
});

test("invite-only sign-in page visual baseline @visual", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 1050 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/login");
  await expect(page).toHaveScreenshot("sign-in-desktop.png", {
    fullPage: true,
    animations: "disabled",
    maxDiffPixels: 1200,
  });
});

test("owner and visitor screen visual baselines @visual", async ({ page, browser }) => {
  test.skip(process.env.VISUAL_FIXTURE_TESTS !== "1", "Run with npm run test:visual:local.");
  // The dashboard greets by local time of day; pin it so the baseline is stable.
  await page.clock.setFixedTime(new Date("2026-01-15T14:00:00"));
  await page.emulateMedia({ reducedMotion: "reduce" });
  const authenticator = await page.context().newCDPSession(page);
  await authenticator.send("WebAuthn.enable");
  await authenticator.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  await page.goto("/register");
  await page.getByLabel("Your name").fill("Sam Okafor");
  await page.getByLabel("Name this passkey").fill("Laptop");
  await page.getByRole("button", { name: "Create account with a passkey" }).click();
  const recovery = page.locator("#recovery");
  await expect(recovery).toBeVisible();
  await recovery.getByLabel(/I have saved the recovery account name/).check();
  await recovery.getByRole("link", { name: "Continue to my wishlists" }).click();
  await page.goto("/account");
  const profileCard = page.locator(".account-link-grid > .display-name-form");
  const passkeysCard = page.locator(".account-link-grid > a");
  await expect(profileCard).toBeVisible();
  const profileBox = await profileCard.boundingBox();
  const passkeysBox = await passkeysCard.boundingBox();
  expect(profileBox).not.toBeNull();
  expect(passkeysBox).not.toBeNull();
  expect(Math.abs(profileBox!.y - passkeysBox!.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(profileBox!.height - passkeysBox!.height)).toBeLessThanOrEqual(1);
  const inviteBox = await page.locator(".account-page > .account-summary").nth(1).boundingBox();
  const codesBox = await page.locator(".account-page > .account-summary").nth(2).boundingBox();
  expect(codesBox!.y).toBeGreaterThan(inviteBox!.y + inviteBox!.height);
  const inviteAction = await page.locator(".account-page > .account-summary").nth(1).locator("button").boundingBox();
  const recoveryAction = await page.locator("[data-regenerate-recovery]").boundingBox();
  expect(Math.abs(
    inviteAction!.x + inviteAction!.width - recoveryAction!.x - recoveryAction!.width,
  )).toBeLessThanOrEqual(1);
  await expect(page).toHaveScreenshot("account-desktop.png", {
    fullPage: true,
    animations: "disabled",
    mask: [page.locator(".account-summary code")],
  });
  const recoveryButton = page.locator("[data-regenerate-recovery]");
  const originalButtonBox = await recoveryButton.boundingBox();
  const recoveryMain = page.locator(".recovery-regenerate-main");
  await page.evaluate(() => {
    Object.defineProperty(navigator.credentials, "get", {
      configurable: true,
      value: async () => {
        throw new DOMException(
          "The request is not allowed by the user agent or the platform in the current context, possibly because the user denied permission.",
          "NotAllowedError",
        );
      },
    });
  });
  await recoveryButton.click();
  const recoveryError = page.locator("[data-recovery-message]");
  await expect(recoveryError).toContainText("The request is not allowed by the user agent");
  const errorButtonBox = await recoveryButton.boundingBox();
  const errorBox = await recoveryError.boundingBox();
  const errorMainBox = await recoveryMain.boundingBox();
  expect(errorBox!.y).toBeGreaterThanOrEqual(errorMainBox!.y + errorMainBox!.height);
  expect(Math.abs(originalButtonBox!.x - errorButtonBox!.x)).toBeLessThanOrEqual(1);
  await expect(page).toHaveScreenshot("account-recovery-error-desktop.png", {
    fullPage: true,
    animations: "disabled",
    mask: [page.locator(".account-summary code")],
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.evaluate(() => new Promise<void>(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
  ));
  const mobileErrorBox = await recoveryError.boundingBox();
  const mobileMainBox = await recoveryMain.boundingBox();
  expect(mobileErrorBox!.y).toBeGreaterThanOrEqual(mobileMainBox!.y + mobileMainBox!.height);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await expect(page).toHaveScreenshot("account-recovery-error-mobile.png", {
    fullPage: true,
    animations: "disabled",
    mask: [page.locator(".account-summary code")],
  });
  await page.goto("/account/wishlists");

  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator(".mobile-nav > summary").click();
  await expect(page.locator('.mobile-nav nav a[aria-current="page"]')).toHaveText("My wishlists");
  await expect(page).toHaveScreenshot("empty-dashboard-mobile-menu.png", {
    fullPage: true,
    animations: "disabled",
  });
  await page.locator(".mobile-nav > summary").click();
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(page).toHaveScreenshot("empty-dashboard-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });

  await page.locator(".first-list-create > summary").click();
  const createList = page.locator(".first-list-create form");
  await createList.getByLabel("List name").fill("Our first home");
  await createList.getByLabel("Description").fill("Things we would love for the new flat. Ideas only, no pressure at all.");
  await createList.getByRole("button", { name: "Create wishlist" }).click();
  await expect(page).toHaveURL(/\/account\/wishlists\/[^/]+$/);
  await page.locator(".add-item-panel > summary").click();
  const addItem = page.locator(".item-add-form");
  await addItem.getByLabel("Item name").fill("Ceramic pour-over coffee set");
  await addItem.getByLabel("Description").fill("Matte white dripper with two cups. Any similar set is welcome.");
  await addItem.getByLabel("Quantity wanted").fill("1");
  await addItem.getByLabel("Price").fill("48.00");
  await addItem.getByLabel("Product link").fill("https://example.com/coffee");
  await addItem.getByRole("button", { name: "Add item" }).click();
  await expect(page.getByRole("heading", { name: "Ceramic pour-over coffee set" })).toBeVisible();
  await expect(page.locator(".owner-item-meta")).toContainText("£48.00");
  await page.goto("/account/wishlists");
  await expect(page.getByRole("heading", { name: "Our first home" })).toBeVisible();
  await expect(page).toHaveScreenshot("wishlist-dashboard-desktop.png", {
    fullPage: true,
    animations: "disabled",
    mask: [page.locator(".card-meta span:not(.badge)")],
  });
  await page.getByRole("link", { name: "Manage" }).click();
  await expect(page).toHaveURL(/\/account\/wishlists\/[^/]+$/);
  await expect(page).toHaveScreenshot("wishlist-editor-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });

  await page.getByText("Share list", { exact: true }).click();
  const shareURL = await page.locator("#share-url").inputValue();
  const visitorContext = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const visitor = await visitorContext.newPage();
  await visitor.goto(new URL(shareURL, page.url()).href);
  await expect(visitor.getByRole("heading", { name: "Ceramic pour-over coffee set" })).toBeVisible();
  await expect(visitor.locator(".visitor-item-title")).toContainText("£48.00");
  await expect(visitor).toHaveScreenshot("shared-wishlist-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });
  await visitor.setViewportSize({ width: 390, height: 844 });
  await expect(visitor).toHaveScreenshot("shared-wishlist-mobile.png", {
    fullPage: true,
    animations: "disabled",
  });

  await page.setViewportSize({ width: 1280, height: 900 });
  await page.locator("#list-settings summary").click();
  await page.locator('textarea[name="likes"]').fill("Practical gifts, good coffee, plants");
  await page.locator('textarea[name="dislikes"]').fill("Salted caramel, novelty mugs");
  await page.getByRole("button", { name: "Save settings" }).click();
  await expect(page.locator(".owner-preferences")).toContainText("Practical gifts, good coffee, plants");
  await page.getByRole("link", { name: "Edit preferences" }).click();
  await expect(page.locator("#list-settings")).toHaveJSProperty("open", true);
  await expect(page.locator('textarea[name="likes"]')).toBeFocused();
  await expect(page.locator('[data-counter-for="likes"]')).toHaveText("36 / 200");
  await expect(page.locator("[data-preview-section]")).toContainText("novelty mugs");
  await page.locator('textarea[name="dislikes"]').fill("Salted caramel");
  await expect(page.locator("[data-preview-section]")).toContainText("Salted caramel");
  await expect(page.locator("[data-preview-section]")).not.toContainText("novelty mugs");
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator("#list-settings")).toHaveJSProperty("open", false);
  await page.getByRole("link", { name: "Edit preferences" }).click();
  await expect(page.locator('textarea[name="dislikes"]')).toHaveValue("Salted caramel, novelty mugs");
  await expect(page).toHaveScreenshot("owner-gift-preferences-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page).toHaveScreenshot("owner-gift-preferences-mobile.png", {
    fullPage: true,
    animations: "disabled",
  });
  await page.setViewportSize({ width: 1280, height: 900 });
  const tooLong = "Practical gifts, books, plants, kitchen tools, candles, good coffee, board games, tea, anything for the balcony, vouchers for local shops, cosy blankets, things we can actually use".padEnd(214, " and more");
  await page.locator('textarea[name="likes"]').fill(tooLong);
  await expect(page.locator('[data-counter-for="likes"]')).toHaveText(`${[...tooLong].length} / 200`);
  await expect(page.locator('[data-error-for="likes"]')).toContainText("Likes is 14 characters too long. Shorten it to 200 or fewer. Your text is kept.");
  await page.locator('textarea[name="likes"]').evaluate(node => { node.scrollTop = 0; });
  await expect(page.locator(".gift-preference-fields")).toHaveScreenshot("gift-preferences-too-long.png", {
    animations: "disabled",
  });
  await page.getByRole("button", { name: "Save settings" }).click();
  await expect(page.locator('textarea[name="likes"]')).toBeFocused();
  await expect(page.locator('textarea[name="likes"]')).toHaveValue(tooLong);
  await page.locator('textarea[name="likes"]').fill("Practical gifts, good coffee, plants");
  await visitor.setViewportSize({ width: 1280, height: 900 });
  await visitor.reload();
  await expect(visitor.locator(".gift-preferences")).toContainText("good coffee");
  await expect(visitor).toHaveScreenshot("shared-wishlist-gift-preferences-desktop.png", {
    fullPage: true,
    animations: "disabled",
  });
  await visitor.setViewportSize({ width: 390, height: 844 });
  await expect(visitor).toHaveScreenshot("shared-wishlist-gift-preferences-mobile.png", {
    fullPage: true,
    animations: "disabled",
  });
  await visitorContext.close();
});
