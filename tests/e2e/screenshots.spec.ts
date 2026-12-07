import { mkdir } from "node:fs/promises";
import { expect, test } from "@playwright/test";

test("capture README demo screenshots @screenshots", async ({ page, browser }) => {
  test.skip(process.env.GENERATE_DEMO_SCREENSHOTS !== "1", "Run with npm run screenshots:local.");
  await mkdir("docs/screenshots", { recursive: true });

  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/");
  await page.screenshot({ path: "docs/screenshots/homepage.png", fullPage: true });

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
  await page.getByLabel("Your name").fill("Jamie Demo");
  await page.getByLabel("Name this passkey").fill("Demo passkey");
  await page.getByRole("button", { name: "Create account with a passkey" }).click();
  const recovery = page.locator("#recovery");
  await expect(recovery).toBeVisible();
  await recovery.getByLabel(/I have saved the recovery account name/).check();
  await recovery.getByRole("link", { name: "Continue to my wishlists" }).click();
  await expect(page).toHaveURL(/\/account$/);
  await page.goto("/account/wishlists");
  await page.screenshot({ path: "docs/screenshots/dashboard-empty.png", fullPage: true });

  await page.locator(".first-list-create > summary").click();
  await page.getByLabel("List name").fill("A few things I’d love");
  await page.getByLabel("Description").fill("A little inspiration for birthdays and just-because days.");
  await page.locator(".create-list form").getByRole("button", { name: "Create wishlist" }).click();
  await expect(page).toHaveURL(/\/account\/wishlists\/[^/]+$/);

  const addForm = page.locator(".add-item-panel form");
  await page.locator(".add-item-panel > summary").click();
  await addForm.getByLabel("Item name").fill("Ceramic pour-over coffee set");
  await addForm.getByLabel("Description").fill("For slower, sweeter mornings.");
  await addForm.getByLabel("Quantity wanted").fill("1");
  await addForm.getByLabel("Price").fill("42.50");
  await addForm.getByLabel("Product link").fill("https://example.com/coffee");
  await addForm.getByRole("button", { name: "Add item" }).click();
  await expect(page.getByRole("heading", { name: "Ceramic pour-over coffee set" })).toBeVisible();
  await page.screenshot({ path: "docs/screenshots/wishlist-editor.png", fullPage: true });

  const shareURL = page.locator("#share-url");
  await page.getByText("Share list", { exact: true }).click();
  const url = await shareURL.inputValue();
  const visitorContext = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const visitor = await visitorContext.newPage();
  await visitor.goto(url);
  await expect(visitor.getByRole("heading", { name: "Ceramic pour-over coffee set" })).toBeVisible();
  await visitor.screenshot({ path: "docs/screenshots/shared-wishlist.png", fullPage: true });
  await visitor.setViewportSize({ width: 390, height: 844 });
  await visitor.screenshot({ path: "docs/screenshots/shared-wishlist-mobile.png", fullPage: true });
  await visitorContext.close();
});
