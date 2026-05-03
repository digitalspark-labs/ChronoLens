const proofForm = document.querySelector("#proof-form");
const verifyForm = document.querySelector("#verify-form");
const proofResult = document.querySelector("#proof-result");
const verifyResult = document.querySelector("#verify-result");
const proofIdInput = document.querySelector("#verify-proof-id");

async function loadHealth() {
  const response = await fetch("/api/health");
  const payload = await response.json();

  document.querySelector("#status-service").textContent = payload.status;
  document.querySelector("#status-count").textContent = String(payload.stored_proofs);
  document.querySelector("#status-time").textContent = new Date(payload.generated_at).toLocaleString();
}

function renderJson(target, payload) {
  target.classList.remove("empty");
  target.textContent = JSON.stringify(payload, null, 2);
}

async function submitMultipart(url, formData) {
  const response = await fetch(url, {
    method: "POST",
    body: formData,
  });

  const payload = await response.json();
  if (!response.ok) {
    throw new Error(payload.error || "Request failed");
  }

  return payload;
}

proofForm.addEventListener("submit", async (event) => {
  event.preventDefault();

  const formData = new FormData(proofForm);
  proofResult.textContent = "Generating proof...";
  proofResult.classList.remove("empty");

  try {
    const payload = await submitMultipart("/api/proofs", formData);
    renderJson(proofResult, payload);
    proofIdInput.value = payload.id;
    await loadHealth();
  } catch (error) {
    proofResult.textContent = error.message;
  }
});

verifyForm.addEventListener("submit", async (event) => {
  event.preventDefault();

  const formData = new FormData(verifyForm);
  verifyResult.textContent = "Verifying file...";
  verifyResult.classList.remove("empty");

  try {
    const payload = await submitMultipart("/api/verify-upload", formData);
    renderJson(verifyResult, payload);
  } catch (error) {
    verifyResult.textContent = error.message;
  }
});

loadHealth().catch(() => {
  document.querySelector("#status-service").textContent = "offline";
});
