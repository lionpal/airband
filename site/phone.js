/* Shared airband mobile app UI markup helpers used by airband.dev pages. */
(function (root) {
  "use strict";

  const TEAM = {
    orders: "#9085e9",
    catalog: "#d95926",
    payouts: "#d55181",
    logistics: "#3987e5",
    ops: "#3DDC97",
  };

  const brandIcon = (size = 20) =>
    `<svg width="${size}" height="${size}" viewBox="0 0 512 512" aria-hidden="true"><g transform="translate(256 350) scale(0.88)"><g fill="none" stroke="#3DDC97" stroke-width="44" stroke-linecap="round"><path d="M-93.3 -93.3 A132 132 0 0 1 93.3 -93.3"/><path d="M-151.3 -151.3 A214 214 0 0 1 151.3 -151.3"/><path d="M-209.3 -209.3 A296 296 0 0 1 209.3 -209.3"/></g><g transform="scale(0.82)" fill="#F4F4F0"><path d="M0 -92 C10 -92 14 -70 14 -50 L14 70 C14 82 8 90 0 92 C-8 90 -14 82 -14 70 L-14 -50 C-14 -70 -10 -92 0 -92 Z"/><path d="M0 -40 L96 20 L96 36 L0 8 L-96 36 L-96 20 Z"/><path d="M0 54 L40 84 L40 94 L0 82 L-40 94 L-40 84 Z"/></g></g></svg>`;

  const ICONS = {
    brand: brandIcon,
    menu: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>',
    plus: (size = 20) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>`,
    close: (size = 18, cls = "") => `<svg${cls ? ` class="${cls}"` : ""} width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>`,
    speakerOn: '<svg width="25" height="25" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M4 9.5h3.2L12 5.6v12.8l-4.8-3.9H4z"/><path d="M15.2 9.2a4 4 0 0 1 0 5.6M17.7 6.8a7.4 7.4 0 0 1 0 10.4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>',
    speakerOff: '<svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9.5h3.2L12 5.6v12.8l-4.8-3.9H4z" fill="currentColor" stroke="none"/><path d="M16 9l5 6M21 9l-5 6"/></svg>',
    photo: (size = 19, cls = "") => `<svg${cls ? ` class="${cls}"` : ""} width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="3"/><circle cx="9" cy="10" r="1.6" fill="currentColor"/><path d="M4 17l5-4 4 3 3-2 4 3"/></svg>`,
    mic: (size = 26) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3" fill="currentColor"/><path d="M5 11a7 7 0 0 0 14 0"/><path d="M12 18v3"/></svg>`,
    send: (size = 28, cls = "") => `<svg${cls ? ` class="${cls}"` : ""} width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6"/></svg>`,
    keyboard: (size = 18) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M7 10h.01M11 10h.01M15 10h.01M8 14h8"/></svg>`,
    expand: (size = 10) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/></svg>`,
    chevronDown: '<svg class="ab-chev" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 4.25L6 7.75L9.5 4.25"/></svg>',
    chevronBack: '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7.75 2.5L4.25 6L7.75 9.5"/></svg>',
    laptop: '<span class="ab-comp-ic"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M2 20h20"/></svg></span>',
    desktop: '<span class="ab-comp-ic"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg></span>',
  };

  function teamColor(teamOrColor) {
    return TEAM[teamOrColor] || teamOrColor || "";
  }

  function badge(letters, teamOrColor, cls = "") {
    return `<i class="ab-bd${cls ? " " + cls : ""}" style="--c:${teamColor(teamOrColor)}">${letters}</i>`;
  }

  function badgeFromName(name) {
    const [team, next] = name.split(" ");
    const letters = team[0].toUpperCase() + (next === "two" ? "2" : (next || "")[0].toUpperCase());
    return badge(letters, team);
  }

  function pinnedBadge(letters, teamOrColor, small = false) {
    return `<span class="ab-pin${small ? " sm" : ""}" style="--c:${teamColor(teamOrColor)}">${letters}<i></i></span>`;
  }

  const eq = () => '<span class="ab-eq"><i></i><i></i><i></i><i></i></span>';
  const readReceipt = () => '<small class="ab-read"><i>&#10003;</i>read</small>';
  const expandButton = () => `<span class="ab-exp">${ICONS.expand(10)}</span>`;
  const cardTools = () => `<span class="ab-qtools"><span>${ICONS.expand(10)}</span><span>${ICONS.close(10)}</span></span>`;

  function topBar(opts = {}) {
    const pokeId = opts.pokeId ? ` id="${opts.pokeId}"` : "";
    const pile = opts.pokePileId ? `<span class="pile" id="${opts.pokePileId}"></span>` : "";
    return `<div class="ab-top">`
      + `<div class="ab-top-left"><div class="ab-menu-btn">${ICONS.menu}</div><div class="ab-brand">${brandIcon(21)}airband</div></div>`
      + `<div class="ab-tools"><div class="ab-poke"${pokeId}>${pile}Poke</div></div>`
      + `</div>`;
  }

  function bottomBar(opts = {}) {
    const plusId = opts.plusId ? ` id="${opts.plusId}"` : "";
    const micId = opts.micId ? ` id="${opts.micId}"` : "";
    const spkCls = opts.spkOn ? "ab-spk on" : "ab-spk";
    const spkSvg = opts.spkOn ? ICONS.speakerOn : ICONS.speakerOff;
    const spkTitle = opts.spkOn ? ' title="Read aloud is on"' : "";
    const plusTitle = opts.plusTitle ? ` title="${opts.plusTitle}"` : "";
    return `<div class="ab-bar">`
      + `<div class="ab-round ab-plus"${plusId}${plusTitle}>${ICONS.plus(21)}${ICONS.close(18, "rec")}</div>`
      + `<div class="${spkCls}"${spkTitle}>${spkSvg}${ICONS.photo(19, "rec")}</div>`
      + `<div class="ab-mic"${micId}>${ICONS.mic(26)}${ICONS.send(28, "send")}</div>`
      + `<div class="ab-round">${ICONS.keyboard(18)}</div>`
      + `</div>`;
  }

  function questionCard(opts) {
    const ids = opts.ids || {};
    const optHtml = (opts.options || []).map((label, i) => {
      const idAttr = ids.opts && ids.opts[i] ? ` id="${ids.opts[i]}"` : "";
      return `<div class="ab-a${i === opts.rec ? " rec" : ""}"${idAttr}>${label}</div>`;
    }).join("");
    const micId = ids.mic ? ` id="${ids.mic}"` : "";
    const kbId = ids.kb ? ` id="${ids.kb}"` : "";
    const yoloId = ids.yolo ? ` id="${ids.yolo}"` : "";
    const head = `<div class="ab-who">${opts.badgeHtml || ""}${opts.name || ""}${opts.compHtml || ""}${opts.eqHtml || ""}${cardTools()}</div>`;
    const body = `${opts.shotsHtml || ""}<p>${opts.textHtml || ""}</p>`;
    const actions = `<div class="ab-answers">${optHtml}`
      + `<div class="ab-a sq"${micId}>${ICONS.mic(13)}</div>`
      + `<div class="ab-a sq"${kbId}>${ICONS.keyboard(13)}</div>`
      + `<div class="ab-a yolo"${yoloId}>YO<br>LO</div></div>`;
    return `${head}${body}${actions}`;
  }

  function workingFoot(badgesHtml, text) {
    return `<span class="tiles">${badgesHtml}</span><span class="w">${text}</span><span class="dots"><i></i><i></i><i></i></span>`;
  }

  // Hydrate declarative [data-ab-top] and [data-ab-bar] placeholders inside any phone markup.
  function hydrate(scope = document) {
    scope.querySelectorAll("[data-ab-top]").forEach((el) => {
      el.outerHTML = topBar({
        pokeId: el.dataset.pokeId || "",
        pokePileId: el.dataset.pokePileId || "",
      });
    });
    scope.querySelectorAll("[data-ab-bar]").forEach((el) => {
      el.outerHTML = bottomBar({
        plusId: el.dataset.plusId || "",
        plusTitle: el.dataset.plusTitle || "",
        spkOn: el.dataset.spkOn === "true",
        micId: el.dataset.micId || "",
      });
    });
  }

  root.AirbandPhone = {
    TEAM,
    ICONS,
    teamColor,
    badge,
    badgeFromName,
    pinnedBadge,
    eq,
    readReceipt,
    expandButton,
    cardTools,
    topBar,
    bottomBar,
    questionCard,
    workingFoot,
    hydrate,
  };
})(window);
