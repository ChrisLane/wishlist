const decode = value => Uint8Array.from(atob(value.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0));
const scrollBehavior = () => matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";

function prepareOptions(options) {
  const publicKey = options.publicKey;
  publicKey.challenge = decode(publicKey.challenge);
  if (publicKey.user) publicKey.user.id = decode(publicKey.user.id);
  for (const field of ["allowCredentials", "excludeCredentials"]) {
    if (publicKey[field]) publicKey[field] = publicKey[field].map(item => ({...item, id: decode(item.id)}));
  }
  return publicKey;
}

async function registerPasskey(data) {
  const response = await fetch("/auth/register/start", {method: "POST", credentials: "same-origin",
    headers: {"content-type": "application/json"}, body: JSON.stringify(data)});
  if (!response.ok) throw new Error(await response.text());
  const publicKey = prepareOptions(await response.json());
  const credential = await navigator.credentials.create({publicKey});
  if (!credential) throw new Error("No passkey was created.");
  const completed = await fetch("/auth/register/finish",
    {method: "POST", credentials: "same-origin", headers: {"content-type": "application/json"},
      body: JSON.stringify({...credential.toJSON(), name: data.passkey_name})});
  if (!completed.ok) throw new Error(await completed.text());
  return completed.json();
}

function element(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

// Shared by first registration and recovery-code regeneration so the two
// flows can never drift apart. `onCopyFailed` reports through each page's own
// status element rather than overwriting a heading.
function recoveryKitBox(accountName, codes, onCopyFailed) {
  const list = element("ul", {className: "code-grid"}, ...codes.map(code => element("li", {textContent: code})));
  const bundle = `${accountName}\n${codes.join("\n")}\n`;
  const copy = element("button", {type: "button", textContent: "Copy name and codes"});
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(bundle);
      copy.textContent = "Copied";
    } catch {
      onCopyFailed("Clipboard access was denied. Select the recovery name and codes to copy them.");
    }
  });
  const download = element("a", {className: "button button-secondary", download: "wishlist-recovery.txt",
    href: URL.createObjectURL(new Blob([bundle], {type: "text/plain"})), textContent: "Download .txt"});
  const print = element("button", {type: "button", className: "button-secondary", textContent: "Print"});
  print.addEventListener("click", () => window.print());
  return element("section", {className: "recovery-kit-box"},
    element("div", {className: "recovery-account-name"},
      element("h2", {textContent: "1 · Recovery account name"}),
      element("code", {textContent: accountName})),
    element("div", {className: "recovery-codes"},
      element("h2", {textContent: `2 · One-time recovery codes (${codes.length})`}), list),
    element("div", {className: "recovery-tools"}, copy, download, print));
}

const registration = document.querySelector("#auth-form");
if (registration) registration.addEventListener("submit", async event => {
  event.preventDefault();
  const button = registration.querySelector("button[type=submit]");
  const status = document.querySelector("#message");
  if (button.disabled) return;
  button.disabled = true;
  if (status) status.textContent = "";
  try {
    const result = await registerPasskey(Object.fromEntries(new FormData(registration)));
    const kit = document.querySelector("#recovery");
    kit.hidden = false;
    registration.closest(".register-card")?.setAttribute("hidden", "");
    const copyStatus = element("p", {role: "status"});
    const intro = element("p", {className: "intro", textContent: "If you ever lose all your passkeys, you will need both the account name and one of the codes below to get back in. This is the only time they are shown, and we cannot email or reset them for you."});
    const guidance = element("p", {className: "recovery-guidance", textContent: "Each code works once. Store these details somewhere safe, such as a password manager or printed page. Do not keep them only in this browser."});
    const checkbox = element("input", {type: "checkbox"});
    const acknowledgement = element("label", {className: "save-confirm"}, checkbox,
      element("span", {textContent: `I have saved the recovery account name and all ${result.recovery_codes.length} codes together.`}));
    const continueLink = element("a", {className: "button", href: "/account", textContent: "Continue to my wishlists", tabIndex: -1});
    continueLink.setAttribute("aria-disabled", "true");
    checkbox.addEventListener("change", () => {
      continueLink.setAttribute("aria-disabled", String(!checkbox.checked));
      continueLink.tabIndex = checkbox.checked ? 0 : -1;
    });
    continueLink.addEventListener("click", event => { if (!checkbox.checked) event.preventDefault(); });
    kit.replaceChildren(
      element("p", {className: "eyebrow", textContent: "Account created · Step 2 of 2"}),
      element("h1", {textContent: "Save your recovery details"}), intro,
      recoveryKitBox(result.account_name, result.recovery_codes, text => { copyStatus.textContent = text; }),
      copyStatus, guidance, acknowledgement, continueLink);
    kit.scrollIntoView({behavior: scrollBehavior(), block: "start"});
  } catch (error) {
    if (status) status.textContent = error.message || "Passkey registration failed.";
    button.disabled = false;
  }
});

const login = document.querySelector("#login-form");
if (login) login.addEventListener("submit", async event => {
  event.preventDefault();
  const button = login.querySelector("button[type=submit]");
  button.disabled = true;
  try {
    const response = await fetch("/auth/login/start", {method: "POST", credentials: "same-origin"});
    if (!response.ok) throw new Error(await response.text());
    const publicKey = prepareOptions(await response.json());
    const credential = await navigator.credentials.get({publicKey});
    if (!credential) throw new Error("No passkey was selected.");
    const completed = await fetch("/auth/login/finish", {method: "POST", credentials: "same-origin",
      headers: {"content-type": "application/json"}, body: JSON.stringify(credential.toJSON())});
    if (!completed.ok) throw new Error(await completed.text());
    location.assign("/account");
  }
  catch (error) { document.querySelector("#message").textContent = error.message || "Sign in failed."; }
  finally { button.disabled = false; }
});

const regenerateRecovery = document.querySelector("[data-regenerate-recovery]");
if (regenerateRecovery) regenerateRecovery.addEventListener("click", async () => {
  const section = regenerateRecovery.closest(".recovery-regenerate");
  const message = section.querySelector("[data-recovery-message]");
  regenerateRecovery.disabled = true;
  try {
    const started = await fetch("/auth/recovery-codes/start", {
      method: "POST", credentials: "same-origin",
      headers: {"x-csrf-token": section.dataset.recoveryCsrf}
    });
    if (!started.ok) throw new Error(await started.text());
    const options = prepareOptions(await started.json());
    const credential = await navigator.credentials.get({publicKey: options});
    if (!credential) throw new Error("No passkey was selected.");
    const completed = await fetch("/auth/recovery-codes/finish", {
      method: "POST", credentials: "same-origin",
      headers: {"content-type": "application/json", "x-csrf-token": section.dataset.recoveryCsrf},
      body: JSON.stringify(credential.toJSON())
    });
    if (!completed.ok) throw new Error(await completed.text());
    const {account_name: accountName, recovery_codes: codes} = await completed.json();
    const output = document.querySelector(".recovery-regenerated");
    output.replaceChildren(
      element("h2", {textContent: "Your new recovery codes"}),
      element("p", {className: "intro", textContent: "Save these details somewhere safe. Your previous codes no longer work."}),
      recoveryKitBox(accountName, codes, text => { message.textContent = text; }),
      element("p", {className: "recovery-guidance", textContent: "Each code works once. Keep the account name with these codes; they are shown only once."}));
    output.hidden = false;
    message.textContent = "";
    output.scrollIntoView({behavior: scrollBehavior(), block: "start"});
  } catch (error) {
    message.textContent = error.message || "Could not regenerate recovery codes.";
  } finally {
    regenerateRecovery.disabled = false;
  }
});

const addPasskey = document.querySelector("#add-passkey");
if (addPasskey) addPasskey.addEventListener("click", async () => {
  addPasskey.disabled = true;
  try {
    const response = await fetch("/auth/passkeys/start", {method: "POST", credentials: "same-origin",
      headers: {"x-csrf-token": addPasskey.dataset.csrf}});
    if (!response.ok) throw new Error("Could not start passkey registration.");
    const options = prepareOptions(await response.json());
    const credential = await navigator.credentials.create({publicKey: options});
    if (!credential) throw new Error("No passkey was created.");
    const name = prompt("Name this passkey", "Passkey") || "Passkey";
    const finish = await fetch("/auth/passkeys/finish", {method: "POST", credentials: "same-origin",
      headers: {"content-type": "application/json"}, body: JSON.stringify({...credential.toJSON(), name})});
    if (!finish.ok) throw new Error(await finish.text());
    location.reload();
  } catch (error) {
    document.querySelector("#message").textContent = error.message || "Passkey registration failed.";
    addPasskey.disabled = false;
  }
});

const deleteAccount = document.querySelector("[data-delete-account]");
if (deleteAccount) deleteAccount.addEventListener("submit", async event => {
  event.preventDefault();
  const button = deleteAccount.querySelector("[data-account-delete-submit]");
  const message = deleteAccount.querySelector("[data-delete-message]");
  const csrf = deleteAccount.elements.csrf.value;
  button.disabled = true;
  message.textContent = "";
  try {
    const started = await fetch("/auth/delete-account/start", {method: "POST", credentials: "same-origin",
      headers: {"x-csrf-token": csrf}});
    if (!started.ok) throw new Error(await started.text());
    const credential = await navigator.credentials.get({publicKey: prepareOptions(await started.json())});
    if (!credential) throw new Error("No passkey was selected.");
    const completed = await fetch("/auth/delete-account/finish", {method: "POST", credentials: "same-origin",
      headers: {"content-type": "application/json", "x-csrf-token": csrf, "x-confirm-delete": "yes"},
      body: JSON.stringify(credential.toJSON())});
    if (!completed.ok) throw new Error(await completed.text());
    location.assign("/");
  } catch (error) {
    message.textContent = error.message || "Could not delete your account.";
    button.disabled = false;
  }
});
