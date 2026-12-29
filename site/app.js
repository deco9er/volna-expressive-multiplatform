(() => {
  "use strict";

  // Exact tonal palettes from ui/expressive/palette.slint (stable IDs 0..=14)
  const THEMES = [
    { id: 14, name: "MD3 · Тёмная", category: "MD3 и Monet", surface: "#141218", container: "#211f26", raised: "#2b2930", primary: "#d0bcff", onPrimary: "#381e72", fg: "#e6e0e9", muted: "#cac4d0", outline: "#938f99", tertiary: "#efb8c8", mono: false, light: false, featured: true },
    { id: 7,  name: "MD3 · Светлая", category: "MD3 и Monet", surface: "#fef7ff", container: "#f3edf7", raised: "#e8e0ee", primary: "#6750a4", onPrimary: "#ffffff", fg: "#1d1b20", muted: "#49454f", outline: "#79747e", tertiary: "#7d5260", mono: false, light: true, featured: true },
    { id: 11, name: "Monet · Тёмная", category: "MD3 и Monet", surface: "#11131b", container: "#20232e", raised: "#363947", primary: "#bac4ff", onPrimary: "#242e61", fg: "#e4e6f4", muted: "#c7c7d5", outline: "#8d91a4", tertiary: "#a8c7fa", mono: false, light: false, featured: true },
    { id: 12, name: "Monet · Светлая", category: "MD3 и Monet", surface: "#f9f8ff", container: "#eff0fb", raised: "#e1e3ee", primary: "#45558f", onPrimary: "#ffffff", fg: "#181b25", muted: "#444957", outline: "#757b8d", tertiary: "#625b71", mono: false, light: true, featured: true },
    { id: 13, name: "deco9er", category: "Выбор редакции", surface: "#000000", container: "#141416", raised: "#242428", primary: "#f3f3f3", onPrimary: "#111112", fg: "#f3f3f3", muted: "#aaaab2", outline: "#56565c", tertiary: "#c4c4c4", mono: true, light: false, featured: true },

    { id: 0,  name: "Сирень", category: "Обычная", surface: "#110e16", container: "#281f30", raised: "#372a42", primary: "#d7a4ef", onPrimary: "#2a1236", fg: "#f7effb", muted: "#ccb8d6", outline: "#614d6a", tertiary: "#ff79be", mono: false, light: false, featured: false },
    { id: 1,  name: "Черника", category: "Обычная", surface: "#0f121b", container: "#202437", raised: "#2f3854", primary: "#b9c3ff", onPrimary: "#14214d", fg: "#f1f3fc", muted: "#bcc5dc", outline: "#4d5975", tertiary: "#e496ff", mono: false, light: false, featured: false },
    { id: 2,  name: "Розовый кварц", category: "Обычная", surface: "#190f17", container: "#352130", raised: "#4c2f44", primary: "#ffb1d2", onPrimary: "#45122e", fg: "#fff1f7", muted: "#dbc0d0", outline: "#78536a", tertiary: "#ff79be", mono: false, light: false, featured: false },
    { id: 3,  name: "Лес", category: "Обычная", surface: "#0f1612", container: "#1e2f26", raised: "#2d4437", primary: "#a9d1a6", onPrimary: "#122e19", fg: "#eff7ef", muted: "#bdd1be", outline: "#4f6958", tertiary: "#cbdc75", mono: false, light: false, featured: false },
    { id: 4,  name: "Океан", category: "Обычная", surface: "#0c171a", container: "#1d333a", raised: "#2b4952", primary: "#8bd4df", onPrimary: "#0d323b", fg: "#ebf8fa", muted: "#b2cfd3", outline: "#466a73", tertiary: "#aec7ff", mono: false, light: false, featured: false },
    { id: 5,  name: "Янтарь", category: "Обычная", surface: "#19140e", container: "#33281c", raised: "#4a3925", primary: "#f2c185", onPrimary: "#3b2310", fg: "#fbf2e8", muted: "#dec8ad", outline: "#786248", tertiary: "#cbdc75", mono: false, light: false, featured: false },
    { id: 6,  name: "Графит", category: "Обычная", surface: "#141417", container: "#27272c", raised: "#3a3a41", primary: "#dadce2", onPrimary: "#202024", fg: "#f5f5f8", muted: "#c2c2cc", outline: "#5a5a63", tertiary: "#aec7ff", mono: false, light: false, featured: false },
    { id: 8,  name: "Стекло", category: "Обычная", surface: "#10141c", container: "#242e3b", raised: "#384556", primary: "#d6e5ff", onPrimary: "#132333", fg: "#f3f6fc", muted: "#b5c2d1", outline: "#7e8ca1", tertiary: "#aec7ff", mono: false, light: false, featured: false },
    { id: 9,  name: "Чёрная", category: "Обычная", surface: "#000000", container: "#161618", raised: "#242428", primary: "#f5f5f5", onPrimary: "#0f0f11", fg: "#f5f5f5", muted: "#aeafb4", outline: "#3e3e44", tertiary: "#aeafb4", mono: true, light: false, featured: false },
    { id: 10, name: "Paper · Светлая", category: "Обычная", surface: "#f7f6f2", container: "#eceae3", raised: "#e0ddd5", primary: "#1b1b1d", onPrimary: "#ffffff", fg: "#1b1b1d", muted: "#5a5a56", outline: "#b9b6ae", tertiary: "#5a5a56", mono: true, light: true, featured: false }
  ];

  // Fallback release data (always uses permanent latest/download URLs)
  const LATEST_DL = "https://github.com/deco9er/volna-expressive-multiplatform/releases/latest/download";
  const FALLBACK_RELEASE = {
    tag: "v1.2.39",
    version: "1.2.39",
    name: "Волна Expensive 1.2.39",
    assets: {
      apk: {
        name: "Volna-Expensive.apk",
        size: 13125792,
        url: `${LATEST_DL}/Volna-Expensive.apk`,
        sha256: "e149183ba1ba982895a39ca4d8e6ee7b0af22afd49e6253bc8eef55958815312"
      },
      exe: {
        name: "Volna-Expensive.exe",
        size: 18711040,
        url: `${LATEST_DL}/Volna-Expensive.exe`,
        sha256: "920f5c07e4b1009f5c2273a868a04d14dcf590a6ee36cd924bd682a73d3ecbe9"
      },
      linux: {
        name: "Volna-Expensive-linux-x86_64.tar.gz",
        size: 11143731,
        url: `${LATEST_DL}/Volna-Expensive-linux-x86_64.tar.gz`,
        sha256: "5c2d22a93896d3721135f45f5afe6a7dff2a820616ddc5aae978b92f93ffe71c"
      },
      sums: `${LATEST_DL}/SHA256SUMS`,
      sig: `${LATEST_DL}/SHA256SUMS.sig`,
      src: `${LATEST_DL}/Volna-Expensive-sources.zip`
    }
  };

  let currentRelease = FALLBACK_RELEASE;
  let currentThemeId = 14;
  let snackbarTimer = null;

  const html = document.documentElement;
  const snackbar = document.getElementById("snackbar");
  const featuredGrid = document.getElementById("featuredThemes");
  const classicGrid = document.getElementById("classicThemes");
  const tokenGrid = document.getElementById("tokenGrid");
  const tokenCategory = document.getElementById("tokenCategory");
  const tokenThemeName = document.getElementById("tokenThemeName");
  const activeThemeBadge = document.getElementById("activeThemeBadge");
  const motionToggle = document.getElementById("motionToggle");
  const quickThemeBtn = document.getElementById("quickThemeBtn");

  function showToast(message) {
    if (!snackbar) return;
    snackbar.textContent = message;
    snackbar.classList.add("is-visible");
    clearTimeout(snackbarTimer);
    snackbarTimer = setTimeout(() => {
      snackbar.classList.remove("is-visible");
    }, 2400);
  }

  function copyText(text, label) {
    const fallback = () => {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand("copy");
        showToast(label || "Скопировано");
      } catch {
        showToast("Не удалось скопировать");
      }
      document.body.removeChild(ta);
    };

    if (navigator.clipboard && window.isSecureContext) {
      navigator.clipboard.writeText(text).then(() => showToast(label || "Скопировано"), fallback);
    } else {
      fallback();
    }
  }

  function formatMb(bytes) {
    if (!bytes) return "";
    return `${(bytes / (1024 * 1024)).toFixed(1).replace(".", ",")} МБ`;
  }

  function formatTime(sec) {
    const s = Math.max(0, Math.floor(sec));
    const m = Math.floor(s / 60);
    return `${String(m).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  }

  // Apply theme
  function applyTheme(id, notify = false) {
    const theme = THEMES.find((t) => t.id === Number(id)) || THEMES[0];
    currentThemeId = theme.id;

    html.setAttribute("data-theme", String(theme.id));
    html.setAttribute("data-mono", theme.mono ? "true" : "false");
    html.style.setProperty("--surface", theme.surface);
    html.style.setProperty("--container", theme.container);
    html.style.setProperty("--raised", theme.raised);
    html.style.setProperty("--primary", theme.primary);
    html.style.setProperty("--on-primary", theme.onPrimary);
    html.style.setProperty("--fg", theme.fg);
    html.style.setProperty("--muted", theme.muted);
    html.style.setProperty("--outline", theme.outline);
    html.style.setProperty("--tertiary", theme.tertiary);

    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) metaTheme.setAttribute("content", theme.surface);

    if (activeThemeBadge) activeThemeBadge.textContent = theme.name;
    if (tokenCategory) tokenCategory.textContent = theme.category;
    if (tokenThemeName) {
      tokenThemeName.innerHTML = `${theme.name} <span class="id-badge">ID ${theme.id}</span>`;
    }

    document.querySelectorAll("[data-theme-id]").forEach((el) => {
      el.classList.toggle("is-selected", Number(el.dataset.themeId) === theme.id);
      el.setAttribute("aria-pressed", Number(el.dataset.themeId) === theme.id ? "true" : "false");
    });

    renderTokens(theme);
    try { localStorage.setItem("volna_theme_id", String(theme.id)); } catch {}
    if (notify) showToast(`Тема: ${theme.name}`);
  }

  function renderThemePickers() {
    if (featuredGrid) {
      featuredGrid.innerHTML = "";
      THEMES.filter((t) => t.featured).forEach((t) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "theme-card";
        btn.dataset.themeId = String(t.id);
        btn.style.background = t.container;
        btn.style.color = t.fg;
        btn.innerHTML = `
          <span class="theme-swatches" aria-hidden="true">
            <span class="swatch-dot" style="background:${t.surface}"></span>
            <span class="swatch-dot" style="background:${t.raised}"></span>
            <span class="swatch-dot" style="background:${t.primary}"></span>
          </span>
          <span>
            <span class="theme-card-name" style="display:block">${t.name}</span>
            <span class="theme-card-cat">${t.category}</span>
          </span>
        `;
        btn.addEventListener("click", () => applyTheme(t.id, true));
        featuredGrid.appendChild(btn);
      });
    }

    if (classicGrid) {
      classicGrid.innerHTML = "";
      THEMES.filter((t) => !t.featured).forEach((t) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "theme-chip";
        btn.dataset.themeId = String(t.id);
        btn.innerHTML = `
          <span class="chip-color" style="background:${t.primary}" aria-hidden="true"></span>
          <span>${t.name}</span>
        `;
        btn.addEventListener("click", () => applyTheme(t.id, true));
        classicGrid.appendChild(btn);
      });
    }
  }

  function renderTokens(theme) {
    if (!tokenGrid) return;
    const roles = [
      ["surface", theme.surface],
      ["container", theme.container],
      ["raised", theme.raised],
      ["primary", theme.primary],
      ["on-primary", theme.onPrimary],
      ["outline", theme.outline]
    ];
    tokenGrid.innerHTML = "";
    roles.forEach(([role, hex]) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "token-btn";
      btn.innerHTML = `
        <span class="token-swatch" style="background:${hex}" aria-hidden="true"></span>
        <span class="token-role">${role}</span>
        <span class="token-hex">${hex.toUpperCase()}</span>
      `;
      btn.addEventListener("click", () => copyText(hex.toUpperCase(), `Скопировано: ${hex.toUpperCase()}`));
      tokenGrid.appendChild(btn);
    });
  }

  // Quick light/dark toggle in header
  if (quickThemeBtn) {
    quickThemeBtn.addEventListener("click", () => {
      const pairMap = { 14: 7, 7: 14, 11: 12, 12: 11, 13: 10, 9: 10, 10: 14 };
      const nextId = pairMap[currentThemeId] ?? (THEMES.find((t) => t.id === currentThemeId)?.light ? 14 : 7);
      applyTheme(nextId, true);
    });
  }

  // Motion toggle
  const prefersReduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  let motionEnabled = !prefersReduced;
  try {
    const savedMotion = localStorage.getItem("volna_motion");
    if (savedMotion === "off") motionEnabled = false;
    if (savedMotion === "on") motionEnabled = true;
  } catch {}
  html.setAttribute("data-motion", motionEnabled ? "on" : "off");
  if (motionToggle) {
    motionToggle.checked = motionEnabled;
    motionToggle.addEventListener("change", () => {
      motionEnabled = motionToggle.checked;
      html.setAttribute("data-motion", motionEnabled ? "on" : "off");
      try { localStorage.setItem("volna_motion", motionEnabled ? "on" : "off"); } catch {}
      showToast(motionEnabled ? "Анимации включены" : "Анимации приостановлены");
    });
  }

  // Preview mode tabs
  const mockupStage = document.getElementById("mockupStage");
  document.querySelectorAll("[data-preview]").forEach((tab) => {
    tab.addEventListener("click", () => {
      const view = tab.dataset.preview;
      if (mockupStage) mockupStage.setAttribute("data-view", view);
      document.querySelectorAll("[data-preview]").forEach((t) => {
        const active = t === tab;
        t.classList.toggle("is-active", active);
        t.setAttribute("aria-selected", active ? "true" : "false");
      });
      if (view === "sphere" && currentThemeId !== 13) {
        applyTheme(13, true);
      }
    });
  });

  // DecoSphere vector dots + animation loop (matches ui/expressive/deco-sphere.slint)
  const dotGroups = [
    document.getElementById("sphereDots"),
    document.getElementById("sphereDotsLarge")
  ].filter(Boolean);
  const dotEls = [];
  dotGroups.forEach((group) => {
    for (let i = 0; i < 12; i++) {
      const c = document.createElementNS("http://www.w3.org/2000/svg", "circle");
      c.setAttribute("r", "1.45");
      group.appendChild(c);
      dotEls.push({ el: c, i });
    }
  });

  const globeGroups = document.querySelectorAll(".sphere-globe-group");
  const outerOrbits = document.querySelectorAll(".orbit-outer");
  const midOrbits = document.querySelectorAll(".orbit-mid");
  let phase = 0;
  let lastFrame = performance.now();

  // Interactive demo player state
  const DEMO_TRACKS = [
    { title: "Ночная волна", artist: "Моя волна · Спокойный ритм", duration: 186, start: 78 },
    { title: "Электрический рассвет", artist: "Моя волна · Синти-поп", duration: 214, start: 44 },
    { title: "Сфера тишины", artist: "Моя волна · Эмбиент", duration: 248, start: 112 }
  ];
  let trackIdx = 0;
  let playing = false;
  let elapsed = DEMO_TRACKS[0].start;

  const demoTrackTitle = document.getElementById("demoTrackTitle");
  const demoTrackArtist = document.getElementById("demoTrackArtist");
  const playerTitle = document.getElementById("playerTitle");
  const playerArtist = document.getElementById("playerArtist");
  const phoneTrackTitle = document.getElementById("phoneTrackTitle");
  const phoneMiniTitle = document.getElementById("phoneMiniTitle");
  const seekCurrent = document.getElementById("seekCurrent");
  const seekTotal = document.getElementById("seekTotal");
  const md3Seek = document.getElementById("md3Seek");
  const md3SeekFill = document.getElementById("md3SeekFill");
  const md3SeekThumb = document.getElementById("md3SeekThumb");
  const playIcon = document.getElementById("playIcon");
  const pauseIcon = document.getElementById("pauseIcon");
  const demoPlayBtn = document.getElementById("demoPlayBtn");
  const phonePlayBtn = document.getElementById("phonePlayBtn");
  const demoPrevBtn = document.getElementById("demoPrevBtn");
  const demoNextBtn = document.getElementById("demoNextBtn");
  const demoLikeBtn = document.getElementById("demoLikeBtn");

  function renderPlayerState() {
    const tr = DEMO_TRACKS[trackIdx];
    const pct = Math.max(0, Math.min(100, (elapsed / tr.duration) * 100));
    if (demoTrackTitle) demoTrackTitle.textContent = tr.title;
    if (demoTrackArtist) demoTrackArtist.textContent = tr.artist;
    if (playerTitle) playerTitle.textContent = tr.title;
    if (playerArtist) playerArtist.textContent = tr.artist.split("·")[0].trim();
    if (phoneTrackTitle) phoneTrackTitle.textContent = tr.title;
    if (phoneMiniTitle) phoneMiniTitle.textContent = tr.title;
    if (seekCurrent) seekCurrent.textContent = formatTime(elapsed);
    if (seekTotal) seekTotal.textContent = formatTime(tr.duration);
    if (md3SeekFill) md3SeekFill.style.width = `${pct}%`;
    if (md3SeekThumb) md3SeekThumb.style.left = `${pct}%`;
    if (md3Seek) md3Seek.setAttribute("aria-valuenow", String(Math.round(pct)));
    if (playIcon) playIcon.hidden = playing;
    if (pauseIcon) pauseIcon.hidden = !playing;
    if (phonePlayBtn) {
      phonePlayBtn.innerHTML = playing
        ? '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M6 5h4v14H6zm8 0h4v14h-4z"/></svg>'
        : '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>';
    }
    document.querySelectorAll("[data-track]").forEach((p) => {
      p.classList.toggle("is-active", Number(p.dataset.track) === trackIdx);
    });
  }

  function animate(now) {
    const dt = Math.min(0.1, (now - lastFrame) / 1000);
    lastFrame = now;

    if (motionEnabled) {
      phase = (phase + dt * (playing ? 1.15 : 0.45)) % (Math.PI * 2);
      const scaleGlobe = 1 + 0.03 * Math.sin(phase) + (playing ? 0.02 * Math.sin(phase * 3) : 0);
      const rotDeg = 10 * Math.sin(phase);
      globeGroups.forEach((g) => {
        g.setAttribute("transform", `rotate(${rotDeg.toFixed(2)} 50 50) translate(50 50) scale(${scaleGlobe.toFixed(4)}) translate(-50 -50)`);
      });
      outerOrbits.forEach((o) => {
        o.setAttribute("transform", `translate(50 50) scale(${(1 + 0.02 * Math.sin(phase + 0.84)).toFixed(4)}) translate(-50 -50)`);
      });
      midOrbits.forEach((o) => {
        o.setAttribute("transform", `translate(50 50) scale(${(1 + 0.02 * Math.sin(phase + 1.68)).toFixed(4)}) translate(-50 -50)`);
      });
    }

    dotEls.forEach(({ el, i }) => {
      const theta = phase + i * 0.5235988;
      const cx = 50 + Math.cos(theta) * 36.5;
      const cy = 50 + Math.sin(theta) * 19.5;
      el.setAttribute("cx", cx.toFixed(2));
      el.setAttribute("cy", cy.toFixed(2));
      el.setAttribute("opacity", (0.45 + 0.45 * ((Math.sin(theta) + 1) / 2)).toFixed(2));
    });

    if (playing) {
      elapsed += dt;
      if (elapsed >= DEMO_TRACKS[trackIdx].duration) {
        trackIdx = (trackIdx + 1) % DEMO_TRACKS.length;
        elapsed = 0;
      }
      renderPlayerState();
    }

    requestAnimationFrame(animate);
  }

  function pulseSphere() {
    const targets = document.querySelectorAll(".deco-sphere-svg");
    targets.forEach((s) => s.classList.add("sphere-pulse"));
    setTimeout(() => targets.forEach((s) => s.classList.remove("sphere-pulse")), 260);
  }

  const sphereClickArea = document.getElementById("sphereClickArea");
  if (sphereClickArea) {
    sphereClickArea.addEventListener("click", () => {
      pulseSphere();
      showToast("Векторный отклик сферы deco9er");
    });
    sphereClickArea.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        pulseSphere();
      }
    });
  }

  function togglePlay() {
    playing = !playing;
    pulseSphere();
    renderPlayerState();
  }
  if (demoPlayBtn) demoPlayBtn.addEventListener("click", togglePlay);
  if (phonePlayBtn) phonePlayBtn.addEventListener("click", togglePlay);
  if (demoPrevBtn) {
    demoPrevBtn.addEventListener("click", () => {
      trackIdx = (trackIdx - 1 + DEMO_TRACKS.length) % DEMO_TRACKS.length;
      elapsed = DEMO_TRACKS[trackIdx].start;
      renderPlayerState();
    });
  }
  if (demoNextBtn) {
    demoNextBtn.addEventListener("click", () => {
      trackIdx = (trackIdx + 1) % DEMO_TRACKS.length;
      elapsed = DEMO_TRACKS[trackIdx].start;
      renderPlayerState();
    });
  }
  if (demoLikeBtn) {
    demoLikeBtn.addEventListener("click", () => {
      const pressed = demoLikeBtn.getAttribute("aria-pressed") === "true";
      demoLikeBtn.setAttribute("aria-pressed", String(!pressed));
      showToast(!pressed ? "Добавлено в демо-подборку" : "Удалено из демо-подборки");
    });
  }
  document.querySelectorAll("[data-track]").forEach((pill) => {
    pill.addEventListener("click", () => {
      trackIdx = Number(pill.dataset.track);
      elapsed = DEMO_TRACKS[trackIdx].start;
      playing = true;
      renderPlayerState();
    });
  });

  // Seek slider interaction
  if (md3Seek) {
    let dragging = false;
    const seekFromEvent = (e) => {
      const rect = md3Seek.getBoundingClientRect();
      const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
      elapsed = (x / rect.width) * DEMO_TRACKS[trackIdx].duration;
      renderPlayerState();
    };
    md3Seek.addEventListener("pointerdown", (e) => {
      dragging = true;
      md3Seek.setPointerCapture(e.pointerId);
      seekFromEvent(e);
    });
    md3Seek.addEventListener("pointermove", (e) => {
      if (dragging) seekFromEvent(e);
    });
    md3Seek.addEventListener("pointerup", () => { dragging = false; });
    md3Seek.addEventListener("keydown", (e) => {
      if (e.key === "ArrowRight") { elapsed = Math.min(DEMO_TRACKS[trackIdx].duration, elapsed + 10); renderPlayerState(); }
      if (e.key === "ArrowLeft") { elapsed = Math.max(0, elapsed - 10); renderPlayerState(); }
    });
  }

  // Copy buttons for commands and SHA-256 hashes
  document.querySelectorAll("[data-copy-target]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const target = document.getElementById(btn.dataset.copyTarget);
      if (target) copyText(target.textContent.trim(), "Команда скопирована");
    });
  });

  document.querySelectorAll("[data-copy-hash]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const key = btn.dataset.copyHash;
      const asset = currentRelease.assets[key];
      if (asset && asset.sha256) {
        copyText(asset.sha256, `SHA-256 (${asset.name}) скопирован`);
      } else {
        showToast("Хэш доступен в файле SHA256SUMS");
      }
    });
  });

  // Update release DOM
  function applyReleaseData(rel, isLive) {
    currentRelease = rel;
    const heroVersionText = document.getElementById("heroVersionText");
    const heroDownloadLabel = document.getElementById("heroDownloadLabel");
    const downloadVersionHeading = document.getElementById("downloadVersionHeading");
    const status = document.getElementById("releaseSyncStatus");

    if (heroVersionText) heroVersionText.textContent = `${rel.tag} · Android · Windows · Linux`;
    if (heroDownloadLabel) heroDownloadLabel.textContent = `Скачать ${rel.tag}`;
    if (downloadVersionHeading) downloadVersionHeading.textContent = rel.name || `Волна Expensive ${rel.version}`;
    if (status) status.textContent = isLive ? "· актуально с GitHub" : "· показана проверенная версия 1.2.39";

    const bind = (linkId, metaId, asset) => {
      const a = document.getElementById(linkId);
      const m = document.getElementById(metaId);
      if (a && asset?.url) a.href = asset.url;
      if (m && asset?.name) m.textContent = `${asset.name}${asset.size ? " · " + formatMb(asset.size) : ""}`;
    };
    bind("apkLink", "apkMeta", rel.assets.apk);
    bind("exeLink", "exeMeta", rel.assets.exe);
    bind("linuxLink", "linuxMeta", rel.assets.linux);

    const setHref = (id, url) => {
      const el = document.getElementById(id);
      if (el && url) el.href = url;
    };
    setHref("sumsLink", rel.assets.sums);
    setHref("sigLink", rel.assets.sig);
    setHref("srcLink", rel.assets.src);
  }

  async function fetchLatestRelease() {
    if (location.protocol === "file:") {
      applyReleaseData(FALLBACK_RELEASE, false);
      return;
    }
    try {
      const res = await fetch("https://api.github.com/repos/deco9er/volna-expressive-multiplatform/releases?per_page=8", {
        headers: { Accept: "application/vnd.github+json" }
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const list = await res.json();
      const published = (Array.isArray(list) ? list : []).filter((r) => r && !r.draft && !r.prerelease);
      const data = published[0];
      if (!data) throw new Error("No published releases");

      const assetsList = Array.isArray(data.assets) ? data.assets : [];
      const find = (match) => assetsList.find((a) => match(a.name || ""));
      const cleanDigest = (a) => (a?.digest ? String(a.digest).replace(/^sha256:/i, "") : "");

      const apk = find((n) => n.endsWith(".apk"));
      const exe = find((n) => n.endsWith(".exe"));
      const linux = find((n) => n.endsWith(".tar.gz"));
      const sums = find((n) => n === "SHA256SUMS");
      const sig = find((n) => n === "SHA256SUMS.sig");
      const src = find((n) => n.endsWith("sources.zip"));

      if (apk && exe) {
        applyReleaseData({
          tag: data.tag_name || FALLBACK_RELEASE.tag,
          version: (data.tag_name || "").replace(/^v/i, "") || FALLBACK_RELEASE.version,
          name: data.name || `Волна Expensive ${data.tag_name}`,
          assets: {
            apk: { name: apk.name, size: apk.size, url: apk.browser_download_url, sha256: cleanDigest(apk) },
            exe: { name: exe.name, size: exe.size, url: exe.browser_download_url, sha256: cleanDigest(exe) },
            linux: linux ? { name: linux.name, size: linux.size, url: linux.browser_download_url, sha256: cleanDigest(linux) } : FALLBACK_RELEASE.assets.linux,
            sums: sums?.browser_download_url || FALLBACK_RELEASE.assets.sums,
            sig: sig?.browser_download_url || FALLBACK_RELEASE.assets.sig,
            src: src?.browser_download_url || FALLBACK_RELEASE.assets.src
          }
        }, true);
      }

      renderChangelog(published.slice(0, 5));
    } catch {
      applyReleaseData(FALLBACK_RELEASE, false);
    }
  }

  function appendInlineMarkdown(parent, text) {
    const pattern = /(\*\*[^*]+\*\*|`[^`]+`)/g;
    let last = 0;
    let m;
    while ((m = pattern.exec(text)) !== null) {
      if (m.index > last) parent.appendChild(document.createTextNode(text.slice(last, m.index)));
      const token = m[0];
      if (token.startsWith("**")) {
        const strong = document.createElement("strong");
        strong.textContent = token.slice(2, -2);
        parent.appendChild(strong);
      } else {
        const code = document.createElement("code");
        code.textContent = token.slice(1, -1);
        parent.appendChild(code);
      }
      last = pattern.lastIndex;
    }
    if (last < text.length) parent.appendChild(document.createTextNode(text.slice(last)));
  }

  function renderChangelog(releases) {
    const container = document.getElementById("changelogList");
    if (!container || !Array.isArray(releases) || releases.length === 0) return;

    container.innerHTML = "";
    releases.forEach((rel, idx) => {
      const article = document.createElement("article");
      article.className = `release-item${idx === 0 ? " is-latest" : ""}`;

      const meta = document.createElement("div");
      meta.className = "release-meta";
      const tag = document.createElement("span");
      tag.className = "release-tag";
      tag.textContent = rel.tag_name || rel.name || "";
      meta.appendChild(tag);

      if (idx === 0) {
        const badge = document.createElement("span");
        badge.className = "latest-badge";
        badge.textContent = "Latest";
        meta.appendChild(badge);
      } else if (rel.published_at) {
        const dateEl = document.createElement("span");
        dateEl.className = "release-date";
        const d = new Date(rel.published_at);
        if (!Number.isNaN(d.getTime())) {
          dateEl.textContent = d.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit", year: "numeric" });
          meta.appendChild(dateEl);
        }
      }

      const content = document.createElement("div");
      content.className = "release-content";

      const rawBody = String(rel.body || "")
        .replace(/<!--[\s\S]*?-->/g, "")
        .replace(/\r\n/g, "\n")
        .trim();
      const lines = rawBody.split("\n").map((l) => l.trim()).filter(Boolean);

      let heading = rel.name || rel.tag_name || "Обновление";
      const bullets = [];
      for (const line of lines) {
        if (/^#{1,4}\s+/.test(line)) {
          continue;
        }
        if (/^[-*]\s+/.test(line)) {
          bullets.push(line.replace(/^[-*]\s+/, ""));
        } else if (bullets.length === 0 && line.length > 0) {
          bullets.push(line);
        }
      }

      if (bullets.length > 0 && /^\*\*[^*]+:\*\*$/.test(bullets[0])) {
        heading = bullets.shift().replace(/^\*\*|\*\*$/g, "").replace(/:$/, "");
      } else if (bullets.length > 0 && bullets[0].startsWith("**") && bullets[0].includes(":**")) {
        const splitIdx = bullets[0].indexOf(":**");
        const possibleTitle = bullets[0].slice(2, splitIdx).trim();
        const rest = bullets[0].slice(splitIdx + 3).trim();
        heading = possibleTitle;
        if (rest) bullets[0] = rest;
        else bullets.shift();
      }

      const h3 = document.createElement("h3");
      h3.textContent = heading;
      content.appendChild(h3);

      if (bullets.length === 1) {
        const p = document.createElement("p");
        appendInlineMarkdown(p, bullets[0]);
        content.appendChild(p);
      } else if (bullets.length > 1) {
        const ul = document.createElement("ul");
        ul.className = "release-bullets";
        bullets.slice(0, 5).forEach((b) => {
          const li = document.createElement("li");
          appendInlineMarkdown(li, b);
          ul.appendChild(li);
        });
        content.appendChild(ul);
      }

      article.appendChild(meta);
      article.appendChild(content);
      container.appendChild(article);
    });
  }

  // Active nav highlight on scroll
  const navLinks = Array.from(document.querySelectorAll(".top-nav .nav-pill, .mobile-dock .dock-link"));
  const sections = ["features", "themes", "download", "changelog", "build"]
    .map((id) => document.getElementById(id))
    .filter(Boolean);

  if ("IntersectionObserver" in window) {
    const observer = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          const href = `#${entry.target.id}`;
          navLinks.forEach((l) => l.classList.toggle("is-active", l.getAttribute("href") === href));
        }
      });
    }, { rootMargin: "-35% 0px -55% 0px", threshold: 0 });
    sections.forEach((s) => observer.observe(s));
  }

  // Init
  renderThemePickers();
  let savedTheme = 14;
  try {
    const raw = localStorage.getItem("volna_theme_id");
    if (raw !== null && THEMES.some((t) => t.id === Number(raw))) savedTheme = Number(raw);
  } catch {}
  applyTheme(savedTheme, false);
  renderPlayerState();
  applyReleaseData(FALLBACK_RELEASE, false);
  fetchLatestRelease();
  requestAnimationFrame(animate);
})();
