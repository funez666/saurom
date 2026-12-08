document.getElementById("contact-form")?.addEventListener("submit", async (e) => {
  e.preventDefault();
  const form = e.target;
  const status = document.getElementById("contact-status");
  const data = Object.fromEntries(new FormData(form));
  data.lang = form.dataset.lang;
  try {
    const r = await fetch("/api/contact", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(data),
    });
    if (!r.ok) throw new Error(r.status);
    status.textContent = form.dataset.ok;
    status.className = "ok";
    form.reset();
  } catch {
    status.textContent = form.dataset.error;
    status.className = "err";
  }
});
