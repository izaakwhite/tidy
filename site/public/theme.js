(() => {
  const apply = () => {
    try {
      const saved = localStorage.getItem("tidy-theme");
      if (saved === "light" || saved === "dark") document.documentElement.dataset.theme = saved;
    } catch {}
  };
  apply();
  addEventListener("storage", apply);
  addEventListener("pageshow", (event) => {
    if (event.persisted) apply();
  });
})();
