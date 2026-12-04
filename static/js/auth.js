const decode = value => Uint8Array.from(atob(value.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0));
function prepareOptions(options) {
  const publicKey = options.publicKey;
  publicKey.challenge = decode(publicKey.challenge);
  if (publicKey.user) publicKey.user.id = decode(publicKey.user.id);
  for (const field of ["allowCredentials", "excludeCredentials"]) {
    if (publicKey[field]) publicKey[field] = publicKey[field].map(item => ({...item, id: decode(item.id)}));
  }
  return publicKey;
}
async function submit(endpoint, data, finish) {
  const response = await fetch(endpoint, {method: "POST", credentials: "same-origin",
    headers: {"content-type": "application/json"}, body: JSON.stringify(data)});
  if (!response.ok) throw new Error(await response.text());
  const options = await response.json();
  const publicKey = prepareOptions(options);
  const credential = finish ? await navigator.credentials.get({publicKey}) : await navigator.credentials.create({publicKey});
  const result = credential.toJSON();
  const completed = await fetch(endpoint.replace("/start", "/finish"),
    {method: "POST", credentials: "same-origin", headers: {"content-type": "application/json"},
      body: JSON.stringify(data.passkey_name ? {...result, name: data.passkey_name} : result)});
  if (!completed.ok) throw new Error(await completed.text());
  return completed.json();
}
const registration = document.querySelector("#auth-form");
if (registration) registration.addEventListener("submit", async event => {
  event.preventDefault(); const data = Object.fromEntries(new FormData(registration));
  try {
    const result = await submit("/auth/register/start", data, false);
    const kit = document.querySelector("#recovery");
    kit.hidden = false;
    registration.closest(".register-card")?.setAttribute("hidden", "");
    document.querySelector("#login-form")?.closest(".auth-card")?.setAttribute("hidden", "");
    document.querySelector(".recovery-card")?.setAttribute("hidden", "");
    kit.replaceChildren();
    const heading = document.createElement("p");
    heading.className = "eyebrow";
    heading.textContent = "Account created · Step 2 of 2";
    const title = document.createElement("h1");
    title.textContent = "Save your recovery details";
    const intro = document.createElement("p");
    intro.className = "intro";
    intro.textContent = "If you ever lose all your passkeys, you will need both the account name and one of the codes below to get back in. This is the only time they are shown, and we cannot email or reset them for you.";
    const box = document.createElement("section");
    box.className = "recovery-kit-box";
    const nameSection = document.createElement("div");
    nameSection.className = "recovery-account-name";
    const nameLabel = document.createElement("h2");
    nameLabel.textContent = "1 · Recovery account name";
    const accountName = document.createElement("code");
    accountName.textContent = result.account_name;
    nameSection.append(nameLabel, accountName);
    const codesSection = document.createElement("div");
    codesSection.className = "recovery-codes";
    const codeHeading = document.createElement("h2");
    codeHeading.textContent = `2 · One-time recovery codes (${result.recovery_codes.length})`;
    const list = document.createElement("ul");
    list.className = "code-grid";
    for (const code of result.recovery_codes) {
      const li = document.createElement("li");
      li.textContent = code;
      list.append(li);
    }
    codesSection.append(codeHeading, list);
    box.append(nameSection, codesSection);
    const bundle = `${result.account_name}\n${result.recovery_codes.join("\n")}\n`;
    const controls = document.createElement("div");
    controls.className = "recovery-tools";
    const copy = document.createElement("button");
    copy.type = "button";
    copy.textContent = "Copy name and codes";
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(bundle); copy.textContent = "Copied"; }
      catch { title.textContent = "Select the recovery name and codes to copy them."; }
    });
    const download = document.createElement("a");
    download.className = "button button-secondary";
    download.href = URL.createObjectURL(new Blob([bundle], {type: "text/plain"}));
    download.download = "wishlist-recovery.txt";
    download.textContent = "Download .txt";
    const print = document.createElement("button");
    print.type = "button";
    print.className = "button-secondary";
    print.textContent = "Print";
    print.addEventListener("click", () => window.print());
    controls.append(copy, download, print);
    box.append(controls);
    const guidance = document.createElement("p");
    guidance.className = "recovery-guidance";
    guidance.textContent = "Each code works once. Store these details somewhere safe, such as a password manager or printed page. Do not keep them only in this browser.";
    const acknowledgement = document.createElement("label");
    acknowledgement.className = "save-confirm";
    const checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    const confirmText = document.createElement("span");
    confirmText.textContent = `I have saved the recovery account name and all ${result.recovery_codes.length} codes together.`;
    acknowledgement.append(checkbox, confirmText);
    const continueLink = document.createElement("a");
    continueLink.className = "button";
    continueLink.href = "/account";
    continueLink.textContent = "Continue to my wishlists";
    continueLink.setAttribute("aria-disabled", "true");
    continueLink.tabIndex = -1;
    checkbox.addEventListener("change", () => {
      continueLink.setAttribute("aria-disabled", String(!checkbox.checked));
      continueLink.tabIndex = checkbox.checked ? 0 : -1;
    });
    continueLink.addEventListener("click", event => { if (!checkbox.checked) event.preventDefault(); });
    kit.append(heading, title, intro, box, guidance, acknowledgement, continueLink);
    kit.scrollIntoView({behavior: "smooth", block: "start"});
  } catch (error) {
    const status = document.querySelector("#registration-message") || document.querySelector("#message");
    if (status) status.textContent = error.message || "Passkey registration failed.";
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
    const heading = document.createElement("h2");
    heading.textContent = "Your new recovery codes";
    const intro = document.createElement("p");
    intro.className = "intro";
    intro.textContent = "Save these details somewhere safe. Your previous codes no longer work.";
    const kit = document.createElement("section");
    kit.className = "recovery-kit-box";
    const accountSection = document.createElement("div");
    accountSection.className = "recovery-account-name";
    const accountHeading = document.createElement("h2");
    accountHeading.textContent = "1 · Recovery account name";
    const accountValue = document.createElement("code");
    accountValue.textContent = accountName;
    accountSection.append(accountHeading, accountValue);
    const codesSection = document.createElement("div");
    codesSection.className = "recovery-codes";
    const codesHeading = document.createElement("h2");
    codesHeading.textContent = `2 · One-time recovery codes (${codes.length})`;
    const list = document.createElement("ul");
    list.className = "code-grid";
    for (const code of codes) {
      const item = document.createElement("li");
      item.textContent = code;
      list.append(item);
    }
    codesSection.append(codesHeading, list);
    const bundle = `${accountName}\n${codes.join("\n")}\n`;
    const controls = document.createElement("div");
    controls.className = "recovery-tools";
    const copy = document.createElement("button");
    copy.type = "button";
    copy.textContent = "Copy name and codes";
    copy.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(bundle);
        copy.textContent = "Copied";
      } catch {
        message.textContent = "Clipboard access was denied. Select the recovery name and codes to copy them.";
      }
    });
    const download = document.createElement("a");
    download.className = "button button-secondary";
    download.href = URL.createObjectURL(new Blob([bundle], {type: "text/plain"}));
    download.download = "wishlist-recovery.txt";
    download.textContent = "Download .txt";
    const print = document.createElement("button");
    print.type = "button";
    print.className = "button-secondary";
    print.textContent = "Print";
    print.addEventListener("click", () => window.print());
    controls.append(copy, download, print);
    kit.append(accountSection, codesSection, controls);
    const warning = document.createElement("p");
    warning.className = "recovery-guidance";
    warning.textContent = "Each code works once. Keep the account name with these codes; they are shown only once.";
    output.replaceChildren(heading, intro, kit, warning);
    output.hidden = false;
    message.textContent = "";
    output.scrollIntoView({behavior: "smooth", block: "start"});
  } catch (error) {
    message.textContent = error.message || "Could not regenerate recovery codes.";
  } finally {
    regenerateRecovery.disabled = false;
  }
});
const addPasskey = document.querySelector("#add-passkey");
if (addPasskey) addPasskey.addEventListener("click", async () => {
  try {
    const response = await fetch("/auth/passkeys/start", {method: "POST", credentials: "same-origin",
      headers: {"x-csrf-token": addPasskey.dataset.csrf}});
    if (!response.ok) throw new Error("Could not start passkey registration.");
    const options = prepareOptions(await response.json());
    const credential = await navigator.credentials.create({publicKey: options});
    const name = prompt("Name this passkey", "Passkey") || "Passkey";
    const finish = await fetch("/auth/passkeys/finish", {method: "POST", credentials: "same-origin",
      headers: {"content-type": "application/json"}, body: JSON.stringify({...credential.toJSON(), name})});
    if (!finish.ok) throw new Error(await finish.text());
    location.reload();
  } catch (error) {
    document.querySelector("#message").textContent = error.message || "Passkey registration failed.";
  }
});
