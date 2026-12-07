document.querySelectorAll(".edit-item").forEach(details => {
  details.addEventListener("toggle", () => {
    if (!details.open) return;
    document.querySelectorAll(".edit-item[open]").forEach(other => {
      if (other !== details) other.open = false;
    });
    details.querySelector("input[name=name]")?.focus({ preventScroll: true });
  });
  details.querySelector("[data-cancel-edit]")?.addEventListener("click", () => {
    details.querySelector("form.item-edit-form")?.reset();
    details.open = false;
    details.querySelector("summary")?.focus();
  });
});

document.querySelectorAll("[data-reopen-form]").forEach(form => {
  const confirmation = form.querySelector("[data-reopen-confirm]");
  const submit = form.querySelector("[data-reopen-submit]");
  const panel = form.closest(".reopen-confirm");
  if (!confirmation || !submit || !panel) return;
  const update = () => {
    submit.disabled = !confirmation.checked;
  };
  confirmation.addEventListener("change", update);
  form.querySelector("[data-close-reopen]")?.addEventListener("click", () => {
    confirmation.checked = false;
    update();
    panel.open = false;
    panel.querySelector("summary")?.focus();
  });
  update();
});

document.querySelectorAll('select[name="visibility"]').forEach(select => {
  const passwordField = select.form?.querySelector("[data-password-field]");
  if (!passwordField) return;
  const update = () => {
    passwordField.hidden = select.value !== "password";
  };
  select.addEventListener("change", update);
  update();
});

document.querySelectorAll('input[name="unlimited"][data-unlimited-toggle]').forEach(toggle => {
  const form = toggle.form;
  const availabilityFields = form?.querySelector("[data-availability-fields]");
  if (!form || !availabilityFields) return;
  const update = () => {
    availabilityFields.disabled = toggle.checked;
  };
  toggle.addEventListener("change", update);
  form.addEventListener("availability-sync", update);
  form.addEventListener("reset", () => setTimeout(update, 0));
  // Re-enable before native form serialization so existing values are preserved.
  form.addEventListener("submit", () => {
    availabilityFields.disabled = false;
  });
  update();
});

const showCopied = button => {
  const original = button.dataset.label ?? button.textContent;
  button.dataset.label = original;
  button.textContent = "Copied";
  clearTimeout(button.copiedTimer);
  button.copiedTimer = setTimeout(() => {
    button.textContent = original;
  }, 2500);
};

document.querySelectorAll("[data-select-on-click]").forEach(input => {
  input.addEventListener("click", () => input.select());
});

document.querySelectorAll("[data-preferences-form]").forEach(form => {
  const fields = ["likes", "dislikes"].map(name => ({
    name,
    label: name === "likes" ? "Likes" : "Dislikes",
    input: form.elements[name],
    counter: form.querySelector(`[data-counter-for="${name}"]`),
    error: form.querySelector(`[data-error-for="${name}"]`),
    previewLabel: form.querySelector(`[data-preview-label="${name}"]`),
    previewValue: form.querySelector(`[data-preview-value="${name}"]`),
  }));
  const section = form.querySelector("[data-preview-section]");
  const empty = form.querySelector("[data-preview-empty]");
  if (fields.some(field => !field.input || !field.counter)) return;
  // Count characters, not UTF-16 units, to match the server's limit.
  const length = value => [...value].length;
  const update = () => {
    let anyText = false;
    for (const field of fields) {
      const count = length(field.input.value);
      const max = Number(field.counter.dataset.counterMax);
      const over = count > max;
      field.counter.textContent = `${count} / ${max}`;
      field.counter.classList.toggle("is-over", over);
      field.input.toggleAttribute("aria-invalid", over);
      if (field.error) {
        field.error.hidden = !over;
        field.error.querySelector("span").textContent = over
          ? `${field.label} is ${count - max} character${count - max === 1 ? "" : "s"} too long. Shorten it to ${max} or fewer. Your text is kept.`
          : "";
      }
      const text = field.input.value.trim();
      anyText ||= text.length > 0;
      if (field.previewValue) {
        field.previewValue.textContent = text;
        field.previewValue.hidden = text.length === 0;
        field.previewLabel.hidden = text.length === 0;
      }
    }
    if (section) section.hidden = !anyText;
    if (empty) empty.hidden = anyText;
  };
  fields.forEach(field => field.input.addEventListener("input", update));
  form.addEventListener("reset", () => setTimeout(update, 0));
  form.addEventListener("submit", event => {
    update();
    const invalid = fields.find(field => field.input.hasAttribute("aria-invalid"));
    if (invalid) {
      event.preventDefault();
      invalid.input.focus();
    }
  });
  update();
});

document.querySelectorAll("[data-open-settings]").forEach(link => {
  link.addEventListener("click", event => {
    const panel = document.querySelector("#list-settings");
    if (!panel) return;
    event.preventDefault();
    panel.open = true;
    const target = document.querySelector("#gift-preference-fields");
    target?.scrollIntoView({
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
      block: "start"
    });
    panel.querySelector('textarea[name="likes"]')?.focus({ preventScroll: true });
  });
});

document.querySelectorAll("[data-copy]").forEach(button => {
  button.addEventListener("click", async () => {
    const input = document.querySelector(button.dataset.copy);
    const feedback = (button.closest(".share-popover") || button.closest(".private-link"))
      ?.querySelector(".share-feedback");
    if (!input) return;
    try {
      await navigator.clipboard.writeText(new URL(input.value, location.href).href);
      showCopied(button);
      if (feedback) feedback.textContent = "Link copied. Share the password separately.";
    } catch {
      input.focus();
      input.select();
      if (feedback) feedback.textContent = "Select and copy the link.";
    }
  });
});

document.querySelectorAll("[data-copy-value]").forEach(button => {
  button.addEventListener("click", async () => {
    const status = button.closest(".wishlist-card")?.querySelector(".copy-feedback")
      || document.querySelector(".global-copy-feedback");
    try {
      await navigator.clipboard.writeText(new URL(button.dataset.copyValue, location.href).href);
      showCopied(button);
      if (status) status.textContent = "Link copied.";
    } catch {
      if (status) status.textContent = "Could not copy automatically. Open Manage to copy the link.";
      setTimeout(() => {
        if (status) status.textContent = "";
      }, 5000);
    }
  });
});

document.querySelectorAll("[data-photo-form]").forEach(form => {
  const input = form.querySelector('[data-photo-input]');
  const error = form.querySelector(".photo-error");
  const status = form.querySelector(".photo-upload-status");
  const preview = form.querySelector("[data-photo-preview]");
  let previewUrl;
  if (!input || !error || !status) return;

  input.addEventListener("change", () => {
    error.hidden = true;
    const file = input.files?.[0];
    if (!file) {
      if (preview) {
        if (previewUrl) URL.revokeObjectURL(previewUrl);
        previewUrl = undefined;
        preview.hidden = true;
        preview.removeAttribute("src");
      }
      return;
    }
    if (file.size > 5 * 1024 * 1024) {
      input.value = "";
      error.textContent = "Choose an image no larger than 5 MB.";
      error.hidden = false;
    } else if (!["image/jpeg", "image/png", "image/webp"].includes(file.type)) {
      input.value = "";
      error.textContent = "Use a JPG, PNG or WebP image.";
      error.hidden = false;
    } else if (preview) {
      if (previewUrl) URL.revokeObjectURL(previewUrl);
      previewUrl = URL.createObjectURL(file);
      preview.src = previewUrl;
      preview.hidden = false;
    }
  });

  let uploading = false;
  const submitButtons = () => form.querySelectorAll('button:not([type]), button[type="submit"]');
  const finishUpload = () => {
    uploading = false;
    submitButtons().forEach(button => {
      button.disabled = false;
    });
    form.dispatchEvent(new Event("availability-sync"));
  };

  form.addEventListener("submit", event => {
    if (uploading) {
      event.preventDefault();
      return;
    }
    if (!input.files?.length) {
      uploading = true;
      return;
    }
    event.preventDefault();
    const file = input.files[0];
    if (file.size > 5 * 1024 * 1024 || !["image/jpeg", "image/png", "image/webp"].includes(file.type)) {
      error.textContent = file.size > 5 * 1024 * 1024
        ? "Choose an image no larger than 5 MB."
        : "Use a JPG, PNG or WebP image.";
      error.hidden = false;
      input.focus();
      form.dispatchEvent(new Event("availability-sync"));
      return;
    }
    uploading = true;
    submitButtons().forEach(button => {
      button.disabled = true;
    });
    error.hidden = true;
    status.hidden = false;
    status.textContent = `Uploading ${file.name}… 0%`;
    const progress = document.createElement("progress");
    progress.max = 100;
    progress.value = 0;
    progress.setAttribute("aria-label", `Uploading ${file.name}`);
    status.append(progress);
    const xhr = new XMLHttpRequest();
    xhr.open("POST", form.action);
    xhr.upload.addEventListener("progress", upload => {
      if (!upload.lengthComputable) return;
      progress.value = Math.round(upload.loaded / upload.total * 100);
      status.firstChild.textContent = `Uploading ${file.name}… ${progress.value}% `;
    });
    xhr.addEventListener("load", () => {
      if (xhr.status >= 200 && xhr.status < 400) {
        location.assign(xhr.responseURL || location.href);
      } else {
        progress.remove();
        status.hidden = true;
        const plain = (xhr.getResponseHeader("content-type") || "").startsWith("text/plain");
        error.textContent = plain && xhr.responseText
          ? xhr.responseText
          : "Could not upload this photo. Check the file and try again.";
        error.hidden = false;
        finishUpload();
      }
    });
    xhr.addEventListener("error", () => {
      progress.remove();
      status.hidden = true;
      error.textContent = "Could not upload this photo. Check your connection and try again.";
      error.hidden = false;
      finishUpload();
    });
    const body = new FormData(form);
    form.dispatchEvent(new Event("availability-sync"));
    xhr.send(body);
  });
});

document.querySelectorAll("[data-open-create]").forEach(button => {
  button.addEventListener("click", () => {
    const details = document.querySelector(".create-list");
    if (!details) return;
    details.open = true;
    details.scrollIntoView({
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
      block: "center"
    });
    details.querySelector("input[name=title]")?.focus();
  });
});

document.querySelectorAll(".first-list-create").forEach(details => {
  details.addEventListener("toggle", () => {
    if (details.open) details.querySelector("input[name=title]")?.focus();
  });
});

document.querySelectorAll("[data-close-details]").forEach(button => {
  button.addEventListener("click", () => {
    const details = button.closest("details");
    if (details) details.open = false;
  });
});

document.querySelectorAll(".account-delete-confirm").forEach(details => {
  const confirmation = details.querySelector("[data-account-delete-confirm]");
  const submit = details.querySelector("[data-account-delete-submit]");
  if (!confirmation || !submit) return;
  const update = () => {
    submit.disabled = !confirmation.checked;
  };
  confirmation.addEventListener("change", update);
  update();
});

document.querySelectorAll(".visitor-card-action form").forEach(form => {
  const quantity = form.querySelector('input[name="quantity"]');
  const claimButton = form.querySelector('button[type="submit"]');
  const error = form.querySelector(".quantity-error");
  if (!quantity || !claimButton) return;
  const update = () => {
    const amount = Number(quantity.value);
    const max = Number(quantity.max);
    if (amount > max) {
      quantity.setAttribute("aria-invalid", "true");
      if (error) {
        error.hidden = false;
        error.textContent = quantity.hasAttribute("data-unlimited")
          ? `You can claim up to ${max} at a time.`
          : `Only ${max} ${max === 1 ? "is" : "are"} left. Choose ${max} or fewer.`;
      }
    } else {
      quantity.removeAttribute("aria-invalid");
      if (error) error.hidden = true;
    }
    claimButton.textContent = amount > 1 ? `Claim ${amount}` : "Claim this gift";
  };
  quantity.addEventListener("input", update);
  form.addEventListener("submit", event => {
    update();
    if (quantity.matches(":invalid") || Number(quantity.value) > Number(quantity.max)) {
      event.preventDefault();
      quantity.focus();
    }
  });
  update();
});

document.querySelectorAll(".saved-claim form").forEach(form => {
  form.addEventListener("submit", async event => {
    event.preventDefault();
    const button = form.querySelector('button[type="submit"]');
    if (button) button.disabled = true;
    try {
      const response = await fetch(form.action, {method: "POST", credentials: "same-origin"});
      if (!response.ok) throw new Error("Could not release this claim.");
      location.assign(response.url);
    } catch {
      if (button) {
        button.disabled = false;
        button.textContent = "Could not release claim. Try again.";
      }
    }
  });
});

document.querySelectorAll("[data-greeting]").forEach(greeting => {
  const hour = new Date().getHours();
  greeting.textContent = hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
});
