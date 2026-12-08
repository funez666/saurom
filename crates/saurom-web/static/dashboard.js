(() => {
  const { lang, sectors } = window.SAUROM;
  const $ = (id) => document.getElementById(id);
  const sectorSel = $("sector"), indSel = $("indicator"), countrySel = $("countries");
  const locale = { es: "es-ES", en: "en-US", zh: "zh-CN" }[lang];
  const fmt = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  const palette = ["#22d3ee", "#f472b6", "#a3e635", "#fbbf24", "#818cf8", "#fb7185", "#34d399", "#f97316"];
  const defaults = ["COL", "MEX", "BRA", "USA", "CHN"];
  let chart;

  const opt = (value, label) => Object.assign(document.createElement("option"), { value, textContent: label });

  function fillIndicators() {
    const s = sectors.find((x) => x.id === sectorSel.value);
    indSel.replaceChildren(...s.indicators.map((i) => opt(i.code, i.name)));
  }

  async function load() {
    const ind = sectors.flatMap((s) => s.indicators).find((i) => i.code === indSel.value);
    const countries = [...countrySel.selectedOptions].map((o) => o.value).join(",");
    const rows = await (await fetch(`/api/observations?indicator=${encodeURIComponent(ind.code)}&countries=${countries}`)).json();
    const byCountry = new Map();
    for (const r of rows) {
      if (!byCountry.has(r.country_iso3)) byCountry.set(r.country_iso3, { name: r.country_name, points: [] });
      byCountry.get(r.country_iso3).points.push({ x: r.year, y: r.value });
    }
    $("empty").hidden = rows.length > 0;
    const datasets = [...byCountry.values()].map((c, i) => ({
      label: c.name, data: c.points, borderColor: palette[i % palette.length],
      backgroundColor: palette[i % palette.length], tension: 0.25, pointRadius: 2,
    }));
    chart?.destroy();
    chart = new Chart($("chart"), {
      type: "line",
      data: { datasets },
      options: {
        parsing: false,
        scales: {
          x: { type: "linear", ticks: { callback: (v) => v, color: "#94a3b8" }, grid: { color: "#1e293b" } },
          y: { ticks: { callback: (v) => fmt.format(v), color: "#94a3b8" }, grid: { color: "#1e293b" },
               title: { display: true, text: `${ind.name} (${ind.unit})`, color: "#cbd5e1" } },
        },
        plugins: { legend: { labels: { color: "#e2e8f0" } },
                   tooltip: { callbacks: { label: (c) => `${c.dataset.label}: ${fmt.format(c.parsed.y)} ${ind.unit}` } } },
      },
    });
    const tbody = $("latest").querySelector("tbody");
    tbody.replaceChildren(...[...byCountry.values()].map((c) => {
      const last = c.points[c.points.length - 1];
      const tr = document.createElement("tr");
      for (const v of [c.name, last.x, `${fmt.format(last.y)} ${ind.unit}`]) tr.append(Object.assign(document.createElement("td"), { textContent: v }));
      return tr;
    }));
  }

  async function init() {
    sectorSel.replaceChildren(...sectors.map((s) => opt(s.id, s.name)));
    const wanted = new URLSearchParams(location.search).get("sector");
    if (sectors.some((s) => s.id === wanted)) sectorSel.value = wanted;
    fillIndicators();
    const countries = await (await fetch("/api/countries")).json();
    countrySel.replaceChildren(...countries.map((c) => {
      const o = opt(c.iso3, c.name);
      o.selected = defaults.includes(c.iso3);
      return o;
    }));
    sectorSel.addEventListener("change", () => { fillIndicators(); load(); });
    indSel.addEventListener("change", load);
    countrySel.addEventListener("change", load);
    load();
  }
  init();
})();
