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
  form.addEventListener("reset", () => setTimeout(update, 0));
  // Re-enable before native form serialization so existing values are preserved.
  form.addEventListener("submit", () => {
    availabilityFields.disabled = false;
  });
  update();
});

document.querySelectorAll("[data-copy]").forEach(button => {
  button.addEventListener("click", async () => {
    const input = document.querySelector(button.dataset.copy);
    const feedback = button.closest(".share-popover")?.querySelector(".share-feedback");
    if (!input) return;
    try {
      await navigator.clipboard.writeText(input.value);
      button.textContent = "Copied";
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
      button.textContent = "Copied";
      if (status) status.textContent = "Link copied.";
    } catch {
      if (status) status.textContent = "Could not copy automatically. Open Manage to copy the link.";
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

  form.addEventListener("submit", event => {
    if (!input.files?.length) return;
    event.preventDefault();
    const file = input.files[0];
    if (file.size > 5 * 1024 * 1024 || !["image/jpeg", "image/png", "image/webp"].includes(file.type)) {
      error.textContent = file.size > 5 * 1024 * 1024
        ? "Choose an image no larger than 5 MB."
        : "Use a JPG, PNG or WebP image.";
      error.hidden = false;
      input.focus();
      return;
    }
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
        error.textContent = xhr.responseText || "Could not upload this photo. Check the file and try again.";
        error.hidden = false;
      }
    });
    xhr.addEventListener("error", () => {
      progress.remove();
      status.hidden = true;
      error.textContent = "Could not upload this photo. Check your connection and try again.";
      error.hidden = false;
    });
    xhr.send(new FormData(form));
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
        error.textContent = `Only ${max} ${max === 1 ? "is" : "are"} left. Choose ${max} or fewer.`;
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
    if (form.hasAttribute("data-confirm-release")
      && !window.confirm("Release this claim? The gift will be available to others again.")) return;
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
