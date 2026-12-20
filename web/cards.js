"use strict";
/* Card renderer: builds a Hearthstone-style card from game-client data.
 *   - art: extracted from the installed client (data/client/art/<texture>.webp)
 *   - name, text template, tier, tribes, class: client card database
 *   - stats and text numbers: this game's values from the log, when given
 * Exposes window.HSCard = { render(info, live), fillText(...), artUrls(...) }. */
(function () {
  const CLIENT_ART = tex => `../data/client/art/${tex}.webp`;
  const UI = name => `../data/client/ui/${name}.png`;
  // generated asset (web/assets) first, client texture as fallback
  const GEN = (gen, client) => (window.HSAssets && HSAssets.has(gen) ? [HSAssets.url(gen)] : []).concat(client ? [UI(client)] : []);
  const HSJ_ART = id => `https://art.hearthstonejson.com/v1/256x/${id}.jpg`;

  const PAL = {
    deathknight: ["#3d5f7a", "#17283a", "#9fd0f0"], demonhunter: ["#2f5a3a", "#122417", "#8fe0a0"],
    druid: ["#7a5a32", "#33230f", "#e0b77a"], hunter: ["#3f7a3a", "#16300f", "#a6e08f"],
    mage: ["#3a5aa8", "#16224a", "#a8c4ff"], paladin: ["#b08a3a", "#4a360f", "#ffe0a0"],
    priest: ["#c8c8c8", "#6a6a6a", "#ffffff"], rogue: ["#4a4a4a", "#1a1a1a", "#bdbdbd"],
    shaman: ["#2f4a8a", "#101c3a", "#8fb0ff"], warlock: ["#5b3a7a", "#2c1840", "#c7a0f0"],
    warrior: ["#8a2f2f", "#3a1010", "#ff9f8f"], neutral: ["#7a6a58", "#3c3127", "#d8c6a8"],
    golden: ["#f3d27a", "#9a6a17", "#fff0b8"],
    spell: ["#3d5f8f", "#16243a", "#a8c8f0"], trinket: ["#2f7a74", "#0f2e2c", "#9ff0e6"],
    anomaly: ["#4a2f6a", "#1a1030", "#d0a8ff"], reward: ["#8a6a2f", "#33240f", "#ffd98f"],
    power: ["#5a5a5a", "#202020", "#e0d0b0"], hero: ["#6a5030", "#2a1d10", "#f0d6a0"],
  };

  const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  function artUrls(info, id) {
    return [info.art && CLIENT_ART(info.art), info.baseArt && CLIENT_ART(info.baseArt), id && HSJ_ART(id)];
  }
  function img(urls, cls = "", alt = "") {
    const list = [...new Set(urls.filter(Boolean))];
    return `<img class="${cls}" src="${esc(list[0] || "")}" data-alt="${esc(list.slice(1).join("|"))}" alt="${esc(alt)}" draggable="false" onerror="nextSrc(this)">`;
  }

  /* Port of hsbg.cards.fill_text (keep both in sync). Returns HTML; numbers that differ
   * from the card's defaults are highlighted. */
  function fillText(tpl, nums, builder, defaults) {
    if (!tpl) return "";
    nums = nums || [];
    defaults = defaults || nums;
    const dval = i => (defaults[i] ?? 0);
    const val = i => {
      if (i < nums.length && nums[i] != null) return nums[i];
      if (i >= 2 && defaults[i - 2] != null) return defaults[i - 2];
      return 0;
    };
    let t = tpl;
    if (t.includes("@") && builder === 7) {
      t = t.split("@").join(`{${"C"}}`);
    } else if (t.includes("@")) {
      const parts = t.split("@"), base = parts[0], alt = parts[parts.length - 1];
      const ib = new Set([...base.matchAll(/\{(\d)\}/g)].map(m => +m[1]));
      const ia = new Set([...alt.matchAll(/\{(\d)\}/g)].map(m => +m[1]));
      const onlyAlt = [...ia].filter(i => !ib.has(i));
      const useAlt = onlyAlt.some(i => val(i) !== dval(i)) || (ib.has(0) && !ia.has(0) && val(0) === 0);
      t = useAlt ? alt : base;
    }
    t = t.replace(/\[x\]/g, "").replace(/\$(\d+)/g, "$1").replace(/#(\d+)/g, "$1");
    // escape, then restore the simple tags the client uses
    t = esc(t).replace(/&lt;(\/?)(b|i)&gt;/g, "<$1$2>");
    const mark = (v, d) => v > d ? `<span class="num-up">${v}</span>` : v < d ? `<span class="num-down">${v}</span>` : String(v);
    t = t.replace(/\{C\}/g, () => mark(val(0), dval(0)));
    t = t.replace(/\{(\d)\}/g, (_, i) => mark(val(+i), i < defaults.length ? dval(+i) : val(+i)));
    // |4(singular, plural) after a number (possibly wrapped in a span)
    t = t.replace(/(\d+)(<\/span>)?([^\d|]*?)\|4\(([^,)]*),\s*([^)]*)\)/g,
      (_, n, close, mid, one, many) => n + (close || "") + mid + (n === "1" ? one : many));
    t = t.replace(/_/g, "&nbsp;");
    return t.replace(/\n/g, "<br>");
  }

  function textSize(html) {
    const len = html.replace(/<[^>]+>/g, "").length;
    return len < 50 ? 15 : len < 85 ? 14 : len < 120 ? 13 : len < 160 ? 12 : 11;
  }

  function stars(n) {
    let s = "";
    for (let i = 0; i < n; i++) {
      const y = 22 + i * 13;
      s += window.HSAssets && HSAssets.has("tier_star")
        ? `<image href="${HSAssets.url("tier_star")}" x="23" y="${y - 7}" width="14" height="14"/>`
        : `<polygon transform="translate(30 ${y}) scale(.5)" points="0,-10 3,-3 10,-3 4.5,2 6.5,9.5 0,5 -6.5,9.5 -4.5,2 -10,-3 -3,-3" fill="#ffe27a" stroke="#6b4a00" stroke-width="1.5"/>`;
    }
    return s;
  }

  let uid = 0;
  function frames(kind, p, name, tier, tribe, golden) {
    if (kind === "hero") return heroFrames(p, name, golden);
    const u = "c" + (uid++);
    const minion = kind === "minion";
    const round = kind === "power";
    const body = minion
      ? `<path d="M28 20 Q125 -6 222 20 L232 300 Q125 336 18 300 Z" fill="url(#${u})" stroke="#1a120c" stroke-width="3"/>`
      : `<path d="M22 30 Q125 -10 228 30 L232 318 Q125 330 18 318 Z" fill="url(#${u})" stroke="#1a120c" stroke-width="3"/>`;
    const rim = minion
      ? `<ellipse cx="125" cy="117" rx="78" ry="100" fill="none" stroke="${p[2]}" stroke-width="7"/><ellipse cx="125" cy="117" rx="82" ry="104" fill="none" stroke="#1a120c" stroke-width="2"/>`
      : round
        ? `<circle cx="125" cy="110" r="80" fill="none" stroke="${p[2]}" stroke-width="7"/><circle cx="125" cy="110" r="84" fill="none" stroke="#1a120c" stroke-width="2"/>`
        : `<path d="M37 180 L37 118 Q37 26 125 26 Q213 26 213 118 L213 180 Z" fill="none" stroke="${p[2]}" stroke-width="7"/>`;
    const parchment = golden ? "#3a2a12" : "#e9dcc0";
    const textbox = minion
      ? `<path d="M30 232 Q125 222 220 232 L224 318 Q125 330 26 318 Z" fill="${parchment}" stroke="#1a120c" stroke-width="2"/>`
      : `<path d="M28 214 L222 214 L224 316 Q125 326 26 316 Z" fill="${parchment}" stroke="#1a120c" stroke-width="2"/>`;
    const ry = minion ? 214 : 196;
    const fs = name.length > 20 ? 15 : name.length > 15 ? 17 : 20;
    const ribbon = `
      <path d="M14 ${ry + 4} Q125 ${ry - 30} 236 ${ry + 4} L236 ${ry + 30} Q125 ${ry - 4} 14 ${ry + 30} Z"
        fill="${golden ? "#6b4a12" : "#d8c39a"}" stroke="#1a120c" stroke-width="2.5"/>
      <path id="r${u}" d="M24 ${ry + 24} Q125 ${ry - 8} 226 ${ry + 24}" fill="none"/>
      <text class="cname" font-size="${fs}" text-anchor="middle"><textPath href="#r${u}" startOffset="50%">${esc(name)}</textPath></text>`;
    const tierSvg = tier ? `
      <path d="M10 4 L50 4 L50 ${26 + tier * 13} L30 ${38 + tier * 13} L10 ${26 + tier * 13} Z" fill="${golden ? "#8a5a00" : "#8b2f8f"}" stroke="#1a120c" stroke-width="2.5"/>
      <path d="M15 9 L45 9 L45 ${23 + tier * 13} L30 ${33 + tier * 13} L15 ${23 + tier * 13} Z" fill="none" stroke="${golden ? "#ffe9a6" : "#e7a7f0"}" stroke-width="1.5"/>
      ${stars(tier)}` : "";
    const tribeSvg = tribe ? `
      <path d="M70 302 L180 302 L188 314 L180 326 L70 326 L62 314 Z" fill="${golden ? "#6b4a12" : "#cbb88f"}" stroke="#1a120c" stroke-width="2"/>
      <text class="ctribe" x="125" y="319" text-anchor="middle" font-size="${tribe.length > 14 ? 11 : 13}">${esc(tribe)}</text>` : "";
    return [
      `<svg class="cframe" viewBox="0 0 250 350"><defs><linearGradient id="${u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${p[0]}"/><stop offset="1" stop-color="${p[1]}"/></linearGradient></defs>${body}</svg>`,
      `<svg class="cframe" viewBox="0 0 250 350">${textbox}${rim}${ribbon}${tierSvg}${tribeSvg}</svg>`,
    ];
  }

  function heroFrames(p, name, golden) {
    const u = "c" + (uid++);
    const fs = name.length > 20 ? 15 : name.length > 15 ? 17 : 20;
    return [
      `<svg class="cframe" viewBox="0 0 250 350"><defs><linearGradient id="${u}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${p[0]}"/><stop offset="1" stop-color="${p[1]}"/></linearGradient></defs>
        <path d="M22 40 Q125 -14 228 40 L232 330 Q125 346 18 330 Z" fill="url(#${u})" stroke="#1a120c" stroke-width="3"/></svg>`,
      `<svg class="cframe" viewBox="0 0 250 350">
        <path d="M36 300 L36 120 Q36 26 125 22 Q214 26 214 120 L214 300 Z" fill="none" stroke="${p[2]}" stroke-width="7"/>
        <path d="M14 282 Q125 250 236 282 L236 308 Q125 276 14 308 Z" fill="${golden ? "#6b4a12" : "#d8c39a"}" stroke="#1a120c" stroke-width="2.5"/>
        <path id="r${u}" d="M24 302 Q125 272 226 302" fill="none"/>
        <text class="cname" font-size="${fs}" text-anchor="middle"><textPath href="#r${u}" startOffset="50%">${esc(name)}</textPath></text></svg>`,
    ];
  }

  function kindOf(type) {
    switch (type) {
      case "MINION": return "minion";
      case "HERO": return "hero";
      case "HERO_POWER": return "power";
      case "BATTLEGROUND_TRINKET": return "trinket";
      case "BATTLEGROUND_ANOMALY": return "anomaly";
      case "BATTLEGROUND_QUEST_REWARD": return "reward";
      default: return "spell";
    }
  }

  /* info: card data (from replay.json cards); live: {atk, hp, maxHp, n, golden, armor} */
  function render(info, id, live = {}) {
    const kind = kindOf(info.type);
    const golden = !!(live.golden || info.golden);
    const p = golden ? PAL.golden : kind === "minion" || kind === "hero" ? (PAL[info.cls] || PAL.neutral) : PAL[kind] || PAL.spell;
    const races = (info.races || []).filter(r => r !== "All");
    const tribe = (info.races || []).includes("All") ? "All" : races.join(" / ");
    const tier = kind === "minion" || kind === "spell" || kind === "trinket" ? info.tier : 0;
    const [under, over] = frames(kind === "minion" || kind === "hero" || kind === "power" ? kind : "spell",
      p, info.name || id, tier, kind === "minion" ? tribe : "", golden);
    let text = fillText(info.tpl, live.n || info.nums, info.builder || 0, info.nums);
    if (!info.tpl && info.text) text = esc(info.text);
    // Vanilla cards (e.g. the Skeleton token) really have no text, in the client too.
    if (!String(text || "").replace(/<[^>]*>/g, "").trim()) text = `<span class="notext">No card text</span>`;
    const [ba, bh] = (info.stats || "").split("/").map(Number);
    let gems = "";
    if (kind === "minion") {
      const a = live.atk ?? ba, h = live.hp ?? bh;
      const ac = !golden && a > ba ? "up" : a < ba ? "down" : "";
      const hc = live.maxHp != null && h < live.maxHp ? "down" : !golden && h > bh ? "up" : "";
      gems = `<div class="cgem atk ${window.HSAssets && HSAssets.has("gem_attack") ? "gen" : ""}">${img(GEN("gem_attack", "Gem_Attack_D_Fake"))}<span class="${ac}">${a ?? "?"}</span></div>
              <div class="cgem hp ${window.HSAssets && HSAssets.has("gem_health") ? "drop" : ""}">${img(GEN("gem_health", "Gem_Health_D_Fake"))}<span class="${hc}">${h ?? "?"}</span></div>`;
    } else if (kind === "hero" && live.hp != null) {
      const drop = window.HSAssets && HSAssets.has("gem_health") ? "drop" : "";
      const plate = window.HSAssets && HSAssets.has("gem_armor");
      gems = `<div class="cgem hp ${drop}">${img(GEN("gem_health", "Gem_Health_D_Fake"))}<span>${live.hp}</span></div>` +
        (live.armor ? `<div class="cgem armor ${plate ? "plate" : ""}">${plate ? img(GEN("gem_armor")) : ""}<span>${live.armor}</span></div>` : "");
    }
    const cls = ["hscard", "k-" + kind, golden ? "golden" : ""].join(" ");
    return `<div class="${cls}">${under}
      <div class="cportrait">${img(artUrls(info, id), "", info.name)}</div>${over}
      ${kind === "hero" ? "" : `<div class="ctext" style="font-size:${textSize(text)}px"><div>${text}</div></div>`}${gems}</div>`;
  }

  window.HSCard = { render, fillText, artUrls, img };
})();
