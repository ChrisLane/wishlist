import { expect, test, type BrowserContext, type Page } from "@playwright/test";

async function addVirtualAuthenticator(page: Page) {
  const session = await page.context().newCDPSession(page);
  await session.send("WebAuthn.enable");
  await session.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  return session;
}

async function createAccount(page: Page) {
  await addVirtualAuthenticator(page);
  await page.goto("/register");
  await page.getByLabel("Your name").fill("Taylor Giftgiver");
  await page.getByLabel("Name this passkey").fill("Laptop");
  await page.getByRole("button", { name: "Create account with a passkey" }).click();

  const kit = page.locator("#recovery");
  await expect(kit).toBeVisible();
  await expect(kit.getByRole("heading", { name: "1 · Recovery account name" })).toBeVisible();
  await expect(kit.getByRole("heading", { name: /One-time recovery codes/ })).toBeVisible();
  const continueLink = kit.getByRole("link", { name: "Continue to my wishlists" });
  await expect(continueLink).toHaveAttribute("aria-disabled", "true");
  await kit.getByLabel(/I have saved the recovery account name/).check();
  await continueLink.click();
  await expect(page).toHaveURL(/\/account$/);
  await expect(page.getByRole("heading", { name: "Taylor Giftgiver" })).toBeVisible();
  await page.getByRole("link", { name: "My wishlists" }).first().click();
  await expect(page).toHaveURL(/\/account\/wishlists$/);
}

test("health checks and public entry points render", async ({ page }) => {
  const live = await page.request.get("/health/live");
  expect(live.ok()).toBeTruthy();
  const ready = await page.request.get("/health/ready");
  expect(ready.ok()).toBeTruthy();

  await page.goto("/");
  await expect(page.getByRole("link", { name: "Sign in" }).first()).toBeVisible();
  await page.getByRole("banner").getByRole("link", { name: "Sign in" }).click();
  await expect(page).toHaveURL(/\/login$/);
  await expect(page.getByRole("button", { name: /Sign in with a passkey/i })).toBeVisible();
  await expect(page.getByRole("heading", { name: "New here?" })).toBeVisible();
  await expect(page.getByText(/Wishlist is by invitation/i)).toBeVisible();
  await expect(page.locator("#auth-form")).toHaveCount(0);
});

test("owner creates and manages a list; visitor claims and releases a gift; owner can sign in again", async ({ page, browser }) => {
  await createAccount(page);

  // Signup is closed after the bootstrap account; a signed-in member can
  // create a one-time invite that allows exactly one new account.
  const signupVisitor = await browser.newContext();
  const signupPage = await signupVisitor.newPage();
  await signupPage.goto("/register");
  await expect(signupPage.getByRole("alert")).toContainText("Registration is invite-only");
  await expect(signupPage.locator("#auth-form")).toHaveCount(0);

  await page.goto("/account");
  const regenerationStart = await page.request.post("/auth/recovery-codes/start");
  expect(regenerationStart.status()).toBe(403);
  await page.getByRole("button", { name: "Regenerate recovery codes" }).click();
  await expect(page.getByRole("heading", { name: "Your new recovery codes" })).toBeVisible();
  await expect(page.locator(".recovery-regenerated .code-grid li")).toHaveCount(10);
  await expect(page.locator(".recovery-regenerated")).toContainText(/Recovery account name/);
  await expect(page.locator(".recovery-regenerated .recovery-tools button", { hasText: "Copy name and codes" })).toBeVisible();
  await expect(page.locator(".recovery-regenerated a[download='wishlist-recovery.txt']")).toBeVisible();
  await expect(page.locator(".recovery-regenerated .recovery-tools button", { hasText: "Print" })).toBeVisible();
  await expect(page.getByText(/previous codes no longer work/i)).toBeVisible();
  await page.getByRole("button", { name: "Create invite link" }).click();
  const inviteUrl = await page.getByLabel("New invite link").inputValue();
  expect(inviteUrl).toMatch(/^https?:\/\/[^/]+\/register\?invite=[A-Za-z0-9_-]+$/);
  expect(new URL(inviteUrl).origin).toBe(new URL(page.url()).origin);

  await signupPage.goto(inviteUrl);
  await expect(signupPage.locator("#auth-form")).toBeVisible();
  await addVirtualAuthenticator(signupPage);
  await signupPage.getByLabel("Your name").fill("Invited Family");
  await signupPage.getByLabel("Name this passkey").fill("Family phone");
  await signupPage.getByRole("button", { name: "Create account with a passkey" }).click();
  await expect(signupPage.locator("#recovery")).toBeVisible();

  // The registration page and registration endpoint both reject a consumed
  // invite, so copying/replaying its URL cannot create another account.
  await signupPage.goto(inviteUrl);
  await expect(signupPage.getByRole("alert")).toContainText(/Registration is invite-only/i);
  await expect(signupPage.locator("#auth-form")).toHaveCount(0);
  const replay = await signupPage.request.post("/auth/register/start", {
    data: { display_name: "Replay Attempt", invite_token: new URL(inviteUrl, signupPage.url()).searchParams.get("invite") },
  });
  expect(replay.status()).toBe(403);
  await signupVisitor.close();

  await page.goto("/account/wishlists");
  await expect(page.getByRole("heading", { name: /Welcome, Taylor Giftgiver/ })).toBeVisible();

  await page.setViewportSize({ width: 375, height: 812 });
  await expect(page.locator(".mobile-nav > summary")).toBeVisible();
  await expect(page.locator(".site-header > nav")).toBeHidden();
  await page.locator(".mobile-nav > summary").click();
  await expect(page.locator('.mobile-nav nav a[aria-current="page"]')).toHaveText("My wishlists");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);
  await page.setViewportSize({ width: 1280, height: 900 });

  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.locator(".first-list-create > summary").click();
  await expect(page.getByLabel("List name")).toBeFocused();
  await page.getByLabel("List name").fill("Birthday ideas");
  await page.getByLabel("Description").fill("A few thoughtful ideas for my birthday.");
  await page.locator(".create-list form").getByRole("button", { name: "Create wishlist" }).click();
  await expect(page).toHaveURL(/\/account\/wishlists\/[^/]+$/);
  await expect(page.getByRole("heading", { name: "Birthday ideas" })).toBeVisible();
  await expect(page.locator(".editor-heading .intro")).toHaveText("A few thoughtful ideas for my birthday.");

  await page.locator(".add-item-panel > summary").click();
  const addForm = page.locator(".add-item-panel form");
  await addForm.getByLabel("Item name").fill("Ceramic pour-over coffee set");
  await addForm.getByLabel("Description").fill("A handmade set in forest green.");
  await addForm.getByLabel("Quantity wanted").fill("2");
  await addForm.getByLabel("How often should this become available again?").selectOption("12");
  const unlimitedToggle = addForm.getByLabel(/Unlimited availability/);
  await unlimitedToggle.check();
  await expect(addForm.getByLabel("Quantity wanted")).toBeDisabled();
  await expect(addForm.getByLabel("How often should this become available again?")).toBeDisabled();
  await unlimitedToggle.uncheck();
  await expect(addForm.getByLabel("Quantity wanted")).toHaveValue("2");
  await expect(addForm.getByLabel("How often should this become available again?")).toHaveValue("12");
  await addForm.getByLabel("Price").fill("42.50");
  await addForm.getByLabel("Product link").fill("https://example.com/coffee-set");
  const photoInput = addForm.locator('input[name="photo"]');
  await expect(addForm.locator("[data-photo-preview]")).toBeHidden();
  await photoInput.setInputFiles({
    name: "notes.txt",
    mimeType: "text/plain",
    buffer: Buffer.from("not an image"),
  });
  await expect(addForm.locator(".photo-error")).toContainText(/Use a JPG, PNG or WebP image/);
  await expect(photoInput).toHaveValue("");
  await photoInput.setInputFiles({
    name: "too-large.png",
    mimeType: "image/png",
    buffer: Buffer.alloc(5 * 1024 * 1024 + 1),
  });
  await expect(addForm.locator(".photo-error")).toContainText("no larger than 5 MB");
  await expect(photoInput).toHaveValue("");
  await photoInput.setInputFiles({
    name: "valid.png",
    mimeType: "image/png",
    buffer: Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
      "base64",
    ),
  });
  const photoPreview = addForm.locator("[data-photo-preview]");
  await expect(photoPreview).toBeVisible();
  await expect
    .poll(() => photoPreview.evaluate((img: HTMLImageElement) => img.naturalWidth))
    .toBeGreaterThan(0);
  await photoInput.setInputFiles({
    name: "broken.png",
    mimeType: "image/png",
    buffer: Buffer.from("not actually a PNG"),
  });
  await addForm.getByRole("button", { name: "Add item" }).click();
  await expect(addForm.locator(".photo-error")).toContainText(/Use a JPG, PNG or WebP image/);
  await expect(addForm.getByLabel("Item name")).toHaveValue("Ceramic pour-over coffee set");
  await addForm.locator('input[name="photo"]').setInputFiles({
    name: "coffee-set.png",
    mimeType: "image/png",
    buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC", "base64"),
  });
  await addForm.getByRole("button", { name: "Add item" }).click();
  const item = page.locator(".owner-item").first();
  await expect(item).toContainText("Qty 2");
  await expect(item).toContainText("£42.50");
  await expect(item.locator(".owner-item-photo")).toBeVisible();
  const photoBox = (await item.locator(".owner-item-photo").boundingBox())!;
  const copyBox = (await item.locator(".owner-item-copy").boundingBox())!;
  expect(copyBox.x - (photoBox.x + photoBox.width)).toBeLessThanOrEqual(24);
  const originalPhotoUrl = await item.locator(".owner-item-photo").getAttribute("src");
  const originalPhotoResponse = await page.context().request.get(new URL(originalPhotoUrl!, page.url()).href);
  expect(originalPhotoResponse.status()).toBe(200);
  const originalPhotoBytes = await originalPhotoResponse.body();

  await item.locator(".edit-item > summary").click();
  await expect(item.locator(".item-edit-form")).toBeVisible();
  await item.getByLabel("Item name").fill("Green ceramic pour-over set");
  await item.locator('input[name="photo"]').setInputFiles({
    name: "coffee-set-replacement.png",
    mimeType: "image/png",
    buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYPgPAAEDAQAIicLsAAAAAElFTkSuQmCC", "base64"),
  });
  await item.getByRole("button", { name: "Save item" }).click();
  await expect(item.getByRole("heading", { name: "Green ceramic pour-over set" })).toBeVisible();
  const replacementPhotoUrl = await item.locator(".owner-item-photo").getAttribute("src");
  expect(replacementPhotoUrl).toBe(originalPhotoUrl);
  const replacementPhotoResponse = await page.context().request.get(new URL(replacementPhotoUrl!, page.url()).href);
  expect(replacementPhotoResponse.status()).toBe(200);
  expect(Buffer.compare(originalPhotoBytes, await replacementPhotoResponse.body())).not.toBe(0);
  const ownerUrl = page.url();

  // Native multipart form submission still works with JavaScript disabled.
  const noJsContext = await browser.newContext({
    storageState: await page.context().storageState(),
    javaScriptEnabled: false,
  });
  const noJsPage = await noJsContext.newPage();
  await noJsPage.goto(ownerUrl);
  const noJsItem = noJsPage.locator(".owner-item").first();
  await noJsItem.locator(".edit-item > summary").click();
  await noJsItem.locator('input[name="photo"]').setInputFiles({
    name: "coffee-set-no-js.png",
    mimeType: "image/png",
    buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC", "base64"),
  });
  await noJsItem.getByRole("button", { name: "Save item" }).click();
  await expect(noJsPage.locator(".owner-item-photo")).toBeVisible();
  await noJsContext.close();

  await page.getByText("Share list", { exact: true }).click();
  const shareUrl = await page.locator("#share-url").inputValue();
  expect(shareUrl).toMatch(/^https?:\/\/[^/]+\/w\/[A-Za-z0-9_-]+$/);
  expect(new URL(shareUrl).origin).toBe(new URL(page.url()).origin);
  await page.getByRole("link", { name: "View as visitor" }).click();
  await expect(page.getByText("Previewing as a visitor. Claiming is turned off.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Green ceramic pour-over set" })).toBeVisible();
  const claimContext = await browser.newContext();
  const claimPage = await claimContext.newPage();
  await claimPage.goto(shareUrl);
  await expect(claimPage.locator(".visitor-item-photo")).toBeVisible();
  await expect
    .poll(() => claimPage.locator(".visitor-item-photo").evaluate((img: HTMLImageElement) => img.naturalWidth))
    .toBeGreaterThan(0);
  await expect(claimPage.locator(".visitor-item-photo")).toHaveAttribute("alt", "Photo of Green ceramic pour-over set");
  await expect(claimPage.locator(".gift-preferences")).toHaveCount(0);
  await expect(claimPage.getByText("Claims are private. Taylor Giftgiver will not see who claimed what.")).toBeVisible();
  await expect(claimPage.getByText("Available", { exact: true })).toBeVisible();
  await expect(claimPage.getByText("Renews 12 months after a claim")).toBeVisible();
  const claimForm = claimPage.locator(".visitor-card-action form");
  await expect(claimForm.getByText(/Each claim holds availability for 12 months/)).toBeVisible();
  await claimPage.setViewportSize({ width: 390, height: 844 });
  const quantityInput = claimForm.getByLabel("Quantity");
  await expect(quantityInput).toHaveAttribute("aria-describedby", /claim-help-/);
  const claimButtonBox = await claimForm.getByRole("button", { name: "Claim this gift" }).boundingBox();
  const claimHelpBox = await claimForm.locator("small").boundingBox();
  expect(claimButtonBox).not.toBeNull();
  expect(claimHelpBox).not.toBeNull();
  expect(claimHelpBox!.y).toBeGreaterThanOrEqual(claimButtonBox!.y + claimButtonBox!.height);
  expect(claimHelpBox!.width).toBeGreaterThan(250);
  expect(await claimPage.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await claimPage.getByLabel("Quantity").fill("3");
  await expect(claimPage.getByRole("alert")).toContainText("Only 2 are left");
  await claimPage.getByLabel("Quantity").fill("1");
  await claimPage.getByRole("button", { name: "Claim this gift" }).click();
  await expect(claimPage.getByRole("heading", { name: "Manage your claims" })).toBeVisible();
  await expect(claimPage.getByText("1 of 2 left")).toBeVisible();
  await claimPage.getByText("Release claim…").click();
  await expect(claimPage.getByText("This cannot be undone.")).toBeVisible();
  await claimPage.getByRole("button", { name: "Keep my claim" }).click();
  await expect(claimPage.getByRole("heading", { name: "Manage your claims" })).toBeVisible();
  await claimPage.getByText("Release claim…").click();
  await claimPage.getByRole("button", { name: "Release claim" }).click();
  await expect(claimPage).toHaveURL(/released=1/);
  await expect(claimPage.getByText("Your claim was released.")).toBeVisible();
  await expect(claimPage.getByText("Available", { exact: true })).toBeVisible();

  // Owner override cancels active claims without exposing their count or identity.
  await claimPage.getByRole("button", { name: "Claim this gift" }).click();
  await expect(claimPage.getByRole("heading", { name: "Manage your claims" })).toBeVisible();
  await page.goto(ownerUrl);
  const ownerItem = page.locator(".owner-item").first();
  // The owner editor must not reveal claim state through badges, text or
  // the item's quantity controls.
  const ownerBadges = (await page.locator(".owner-item .badge").allInnerTexts()).join(" | ");
  expect(ownerBadges).not.toMatch(/claimed|available|left/i);
  await ownerItem.locator(".edit-item > summary").click();
  await ownerItem.getByText("Reopen availability…").click();
  const reopenForm = ownerItem.locator("[data-reopen-form]");
  await expect(reopenForm.getByRole("button", { name: "Reopen availability" })).toBeDisabled();
  await reopenForm.getByLabel("I understand this cancels every active claim for this item.").check();
  await expect(reopenForm.getByRole("button", { name: "Reopen availability" })).toBeEnabled();
  await reopenForm.getByRole("button", { name: "Reopen availability" }).click();
  await expect(page.getByRole("status")).toContainText("Availability reopened");
  expect((await page.locator(".owner-item .badge").allInnerTexts()).join(" | ")).not.toMatch(/claimed|available|left/i);
  await claimPage.goto(shareUrl);
  await expect(claimPage.getByRole("heading", { name: "Manage your claims" })).toHaveCount(0);
  await claimContext.close();

  // Password-protected lists require a password before the visitor can see items.
  await page.goto(shareUrl);
  await page.getByRole("link", { name: "Back to editing" }).click();
  await page.getByRole("link", { name: "Manage", exact: true }).click();
  await page.locator("#list-settings summary").click();
  await page.locator('textarea[name="likes"]').fill("Practical gifts");
  await expect(page.locator('[data-counter-for="likes"]')).toHaveText("15 / 200");
  await page.locator('textarea[name="dislikes"]').fill("Salted caramel, decoration");
  await page.locator('select[name="visibility"]').selectOption("password");
  await expect(page.locator('[data-password-field]')).toBeVisible();
  await page.locator('[data-password-field] input').fill("birthday-secret");
  const saveResponse = page.waitForResponse(response =>
    response.request().method() === "POST" && response.url().includes("/wishlists/"),
  );
  await page.getByRole("button", { name: "Save settings" }).click();
  expect((await saveResponse).status()).toBe(303);
  await expect(page.locator(".editor-heading .badge-row")).toContainText("Password protected");
  const settingsForm = page.locator("#list-settings form");
  const giftSettingsCsrf = await settingsForm.locator('input[name="csrf"]').inputValue();
  const wishlistId = new URL(page.url()).pathname.split("/").at(-1);
  const tooLongPreference = await page.request.post(`/wishlists/${wishlistId}`, {
    form: {
      csrf: giftSettingsCsrf,
      title: "Birthday ideas",
      description: "A few thoughtful ideas for my birthday.",
      likes: "x".repeat(201),
      dislikes: "Salted caramel, decoration",
      visibility: "password",
      password: "",
    },
  });
  expect(tooLongPreference.status()).toBe(400);
  // Without JavaScript the server explains the problem and keeps the text.
  const tooLongHtml = await tooLongPreference.text();
  expect(tooLongHtml).toContain("Likes is 1 character too long. Shorten it to 200 or fewer. Your text is kept.");
  expect(tooLongHtml).toContain("x".repeat(201));
  const visitor = await browser.newContext();
  const visitorPage = await visitor.newPage();
  await visitorPage.goto(shareUrl);
  await expect(visitorPage.getByRole("heading", { name: "Birthday ideas is protected" })).toBeVisible();
  await visitorPage.getByLabel("Password").fill("incorrect-password");
  await visitorPage.getByRole("button", { name: "View wishlist" }).click();
  await expect(visitorPage.getByRole("alert")).toBeVisible();
  await visitorPage.getByLabel("Password").fill("birthday-secret");
  await visitorPage.getByRole("button", { name: "View wishlist" }).click();
  await expect(visitorPage.getByRole("heading", { name: "Green ceramic pour-over set" })).toBeVisible();
  await expect(visitorPage.locator(".gift-preferences")).toContainText("Practical gifts");
  const preferencesBounds = await visitorPage.locator(".gift-preferences").boundingBox();
  expect(preferencesBounds).not.toBeNull();
  expect(preferencesBounds!.width).toBeGreaterThan(300);
  expect(preferencesBounds!.x).toBeGreaterThanOrEqual(0);
  await visitorPage.setViewportSize({ width: 390, height: 844 });
  await expect(visitorPage.locator(".gift-preferences")).toBeVisible();
  expect(await visitorPage.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  const photoUrl = await visitorPage.locator(".visitor-item-photo").getAttribute("src");
  expect(photoUrl).toBeTruthy();
  const anonymousPage = await browser.newPage();
  const photoResponse = await anonymousPage.goto(new URL(photoUrl!, shareUrl).href);
  expect(photoResponse?.status()).toBe(404);
  await anonymousPage.close();
  await visitor.close();

  // Removing a photo leaves the wishlist item intact.
  const photoItem = page.locator(".owner-item").first();
  await photoItem.locator(".edit-item > summary").click();
  await photoItem.getByText("Remove photo…").click();
  await photoItem.getByLabel("Remove this photo when I save").check();
  await photoItem.getByRole("button", { name: "Save item" }).click();
  await page.goto(shareUrl);
  await expect(page.getByRole("heading", { name: "Green ceramic pour-over set" })).toBeVisible();
  await expect(page.locator(".visitor-item-photo")).toHaveCount(0);

  // Check owner privacy, account navigation and authenticated logout.
  await page.goto("/account/wishlists");
  await expect(page.getByRole("heading", { name: "Birthday ideas" })).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/^Good (morning|afternoon|evening), Taylor Giftgiver$/);
  await expect(page.getByText(/claims? made/i)).toHaveCount(0);
  await page.getByRole("link", { name: "Account", exact: true }).click();
  await expect(page).toHaveURL(/\/account$/);
  await expect(page.getByRole("heading", { name: "Taylor Giftgiver" })).toBeVisible();
  await expect(page.getByText(/Recovery account name/)).toBeVisible();
  const accountLinks = page.locator(".account-link-grid");
  await expect(accountLinks).toHaveCSS("padding-bottom", "16px");
  const nameForm = page.locator('form[action="/account/display-name"]');
  const csrf = await nameForm.locator('input[name="csrf"]').inputValue();
  const invalidNameResponse = await page.request.post("/account/display-name", {
    form: { csrf, display_name: "   " },
  });
  expect(invalidNameResponse.status()).toBe(400);
  await nameForm.getByLabel("Display name").fill("Taylor G.");
  await nameForm.getByRole("button", { name: "Save name" }).click();
  await expect(page.getByRole("heading", { name: "Taylor G." })).toBeVisible();
  await expect(page.getByRole("link", { name: "Passkeys" })).toBeVisible();
  await expect(page.locator(".account-delete-confirm > summary")).toContainText("Delete account");
  const deleteCsrf = await page.locator('form[data-delete-account] input[name="csrf"]').inputValue();
  // A session and CSRF token alone must never delete an account: the old
  // form endpoint is gone and the finish endpoint needs a passkey assertion.
  expect((await page.request.post("/account/delete", { form: { csrf: deleteCsrf, confirmation: "yes" } })).status()).toBe(404);
  expect((await page.request.post("/auth/delete-account/start")).status()).toBe(403);
  const unconfirmedDelete = await page.request.post("/auth/delete-account/finish", {
    data: {},
    headers: { "x-csrf-token": deleteCsrf },
  });
  expect(unconfirmedDelete.status()).toBe(400);
  const unverifiedDelete = await page.request.post("/auth/delete-account/finish", {
    data: {},
    headers: { "x-csrf-token": deleteCsrf, "x-confirm-delete": "yes" },
  });
  expect(unverifiedDelete.status()).toBe(401);
  await page.getByRole("link", { name: "Passkeys" }).click();
  await expect(page).toHaveURL(/\/account\/passkeys$/);
  await expect(page.getByRole("link", { name: "‹ Account" })).toBeVisible();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page).toHaveURL(/\/$/);
  await page.goto("/login");
  await page.getByRole("button", { name: /Sign in with a passkey/i }).click();
  await expect(page).toHaveURL(/\/account$/);
  await expect(page.getByRole("heading", { name: "Taylor G." })).toBeVisible();
  const deleteDisclosure = page.locator(".account-delete-confirm");
  await deleteDisclosure.locator(":scope > summary").click();
  await expect(deleteDisclosure.locator(".account-delete-panel")).toBeVisible();
  await expect(deleteDisclosure.locator("details")).toHaveCount(0);
  const deleteButton = page.getByRole("button", { name: "Delete account", exact: true });
  await expect(deleteButton).toBeDisabled();
  const confirmation = page.getByLabel("I understand my account and wishlists will be deleted for good.");
  await expect(confirmation).toBeVisible();
  await page.getByRole("button", { name: "Keep my account" }).click();
  await expect(deleteDisclosure).not.toHaveAttribute("open", "");
  await deleteDisclosure.locator(":scope > summary").click();
  await expect(deleteButton).toBeDisabled();
  await confirmation.check();
  await expect(deleteButton).toBeEnabled();
  await deleteButton.click();
  await expect(page).toHaveURL("/");
});
