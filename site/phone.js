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

  const PROVIDER_PATHS = {
    claude: "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z",
    openai: "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z",
    opencode: "M22 24H2V0h20zM17 4.8H7v14.4h10z",
    antigravity: "M2 22V12a10 10 0 0 1 20 0v10h-5.5v-9.5a4.5 4.5 0 0 0-9 0V22z",
    gemini: "M12 1C12 7.2 16.8 12 23 12C16.8 12 12 16.8 12 23C12 16.8 7.2 12 1 12C7.2 12 12 7.2 12 1Z",
  };

  function providerMark(name, cls = "pmark", size = null) {
    const d = PROVIDER_PATHS[name];
    if (!d) return "";
    const dims = size ? ` width="${size}" height="${size}"` : "";
    return `<svg class="${cls}"${dims} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="${d}"/></svg>`;
  }

  const ICONS = {
    brand: brandIcon,
    menu: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>',
    search: (size = 12) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/></svg>`,
    ellipsis: (size = 13) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="2.2"/><circle cx="12" cy="12" r="2.2"/><circle cx="19" cy="12" r="2.2"/></svg>`,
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

  function pinnedBadge(letters, teamOrColor, opts = false) {
    const cfg = typeof opts === "boolean" ? { small: opts } : (opts || {});
    const cls = ["ab-pin"];
    if (cfg.small) cls.push("sm");
    if (cfg.state) cls.push(cfg.state);
    if (cfg.cls) cls.push(cfg.cls);
    const idAttr = cfg.id ? ` id="${cfg.id}"` : "";
    const dataAttr = cfg.agent ? ` data-agent="${cfg.agent}"` : "";
    const titleAttr = cfg.title ? ` title="${cfg.title}"` : "";
    return `<span class="${cls.join(" ")}"${idAttr}${dataAttr}${titleAttr} style="--c:${teamColor(teamOrColor)}">${letters}<i></i></span>`;
  }

  function agentHeader(opts = {}) {
    const color = teamColor(opts.team);
    const pin = pinnedBadge(opts.letters || "", opts.team, { state: opts.state || "live" });
    const model = opts.model ? `<em>· ${opts.model}</em>` : "";
    const menuId = opts.menuId ? ` id="${opts.menuId}"` : "";
    return `<span class="ab-back">${ICONS.chevronBack}</span>`
      + `<div class="ab-agent-id">${pin}<div class="ab-agent-meta"><b>${opts.name || ""}</b><span><i class="tdot" style="--c:${color}"></i>${opts.team || ""}${model}</span></div></div>`
      + `<div class="ab-head-tools"><span class="ab-icon-btn">${ICONS.plus(12)}</span><span class="ab-icon-btn"${menuId}>${ICONS.ellipsis(13)}</span></div>`;
  }

  const eq = () => '<span class="ab-eq"><i></i><i></i><i></i><i></i></span>';
  const readReceipt = () => '<small class="ab-read"><i>&#10003;</i>read</small>';
  const expandButton = () => `<span class="ab-exp">${ICONS.expand(10)}</span>`;
  const cardTools = () => `<span class="ab-qtools"><span>${ICONS.expand(10)}</span><span>${ICONS.close(10)}</span></span>`;

  function topBar(opts = {}) {
    const pokeId = opts.pokeId ? ` id="${opts.pokeId}"` : "";
    const pile = opts.pokePileId ? `<span class="pile" id="${opts.pokePileId}"></span>` : "";
    return `<div class="ab-top">`
      + `<div class="ab-top-left"><div class="ab-menu-btn">${ICONS.menu}</div><div class="ab-brand">${brandIcon(20)}airband</div><div class="ab-search-btn">${ICONS.search(12)}</div></div>`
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
    scope.querySelectorAll("[data-ab-mark]").forEach((el) => {
      const sz = el.dataset.size ? Number(el.dataset.size) : null;
      el.outerHTML = providerMark(el.dataset.abMark, el.className || "pmark", sz);
    });
  }

  root.AirbandPhone = {
    TEAM,
    ICONS,
    PROVIDER_PATHS,
    providerMark,
    teamColor,
    badge,
    badgeFromName,
    pinnedBadge,
    agentHeader,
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
