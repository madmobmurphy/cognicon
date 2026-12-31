// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
"use strict";
const $ = (s) => document.querySelector(s);
/* ---------- language ---------- */
// The English text is the key. `msg` marks text that is translated later, where it is shown.
// crates/server/tests/languages.rs checks that every language has every text.
const LANGUAGES = { en: "English", de: "Deutsch", nl: "Nederlands", fr: "Français", es: "Español", it: "Italiano", sv: "Svenska", da: "Dansk", nb: "Norsk", fi: "Suomi", ru: "Русский", uk: "Українська", zh: "简体中文", ja: "日本語" };
const msg = (text) => text;
let lang = "en", words = {}, plural = new Intl.PluralRules("en");

const fill = (text, values) => text.replace(/\{(\w+)\}/g, (all, key) => (key in values ? values[key] : all));
const tr = (text, values = {}) => fill(words[text] ?? text, values);
/** Text with a number in it. Languages differ in how many forms they need. */
function trn(count, one, many, values = {}) {
  const forms = words[many];
  return fill(forms ? forms[plural.select(count)] ?? forms.other : count === 1 ? one : many, { n: count, ...values });
}
/** Like `tr`, but the values may be elements. */
function trNodes(text, nodes) {
  return tr(text).split(/(\{\w+\})/).map((part) => nodes[part.slice(1, -1)] ?? part);
}
const listed = (names) => new Intl.ListFormat(lang, { type: "conjunction" }).format(names);

function preferredLanguage() {
  const saved = localStorage.getItem("language");
  if (saved in LANGUAGES) return saved;
  for (const wish of navigator.languages) {
    const code = wish.toLowerCase().split("-")[0], known = ["no", "nn"].includes(code) ? "nb" : code;
    if (known in LANGUAGES) return known;
  }
  return "en";
}

async function loadLanguage() {
  const wish = preferredLanguage();
  if (wish !== "en") {
    const res = await fetch(`/lang/${wish}.json`).catch(() => null);
    if (res?.ok) { words = await res.json(); lang = wish; plural = new Intl.PluralRules(lang); }
  }
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll("[data-t]")) el.textContent = tr(el.dataset.t);
  for (const name of ["title", "aria-label", "placeholder"]) for (const el of document.querySelectorAll(`[data-t-${name}]`)) el.setAttribute(name, tr(el.getAttribute(`data-t-${name}`)));
}

function languagePicker() {
  const pick = h("select", { className: "language" }, Object.entries(LANGUAGES).map(([code, name]) => h("option", { value: code, lang: code }, name)));
  pick.value = lang;
  pick.setAttribute("aria-label", tr("Language"));
  pick.onchange = () => { localStorage.setItem("language", pick.value); location.reload(); };
  return pick;
}

/** What the server may answer. Anything else is shown as it came. */
const SERVER_SAYS = [
  msg("Foundry closed the connection early"),
  msg("Foundry did not send a world, check that one is running"),
  msg("Foundry has no user with that name"),
  msg("Foundry refused that password"),
  msg("Foundry refused the data connection"),
  msg("Foundry sent an empty answer"),
  msg("Foundry took too long to answer"),
  msg("Saved in your Downloads folder."),
  msg("The file could not be saved."),
  msg("a category is listed twice"),
  msg("a category is missing"),
  msg("a folder cannot be moved into itself"),
  msg("a folder is listed twice"),
  msg("a folder is missing"),
  msg("a name is required"),
  msg("a relation is not valid"),
  msg("a relation needs two different entries"),
  msg("a relation points nowhere"),
  msg("an entry is listed twice"),
  msg("attitude must be between -3 and 3"),
  msg("automated access is not allowed"),
  msg("campaign files can be up to 4 GB"),
  msg("category names can have up to 40 characters"),
  msg("choose a password different from the current one"),
  msg("choose a player character"),
  msg("choose at least one campaign"),
  msg("choose one of your own characters"),
  msg("choose player characters only"),
  msg("choose your own password first"),
  msg("copying {name}"),
  msg("could not open the Foundry data connection"),
  msg("could not reach the Foundry server"),
  msg("cross-site request refused"),
  msg("enter your two-factor code"),
  msg("invalid address"),
  msg("invalid position"),
  msg("invalid world id"),
  msg("name, password or code is wrong"),
  msg("no Foundry address is set"),
  msg("no Foundry folder is set"),
  msg("no Foundry worlds folder found in {name}"),
  msg("no image"),
  msg("not found"),
  msg("not found in this campaign"),
  msg("only the GM can do that"),
  msg("only the admin can do that"),
  msg("opening the {name} database"),
  msg("player not found"),
  msg("please log in"),
  msg("reading {name}"),
  msg("setup is already done"),
  msg("something went wrong, see the server log"),
  msg("switch on two-factor login first"),
  msg("that campaign does not exist"),
  msg("that code is not valid"),
  msg("that colour is not valid"),
  msg("that is not a valid address"),
  msg("that list of campaigns is not valid"),
  msg("that name is already taken"),
  msg("that name is too long"),
  msg("that place no longer exists"),
  msg("that setup code is not valid"),
  msg("that text is too long"),
  msg("GM and admin accounts need two-factor login"),
  msg("the address must start with http:// or https://"),
  msg("the current password is wrong"),
  msg("the folder tree is broken"),
  msg("the name must be 1 to 40 characters, without a colon"),
  msg("the note is empty"),
  msg("the password must be at least 12 characters"),
  msg("the upload was interrupted"),
  msg("there is already a category with that name"),
  msg("this campaign file is damaged"),
  msg("this campaign file is too large"),
  msg("this does not look like a Foundry server with a running world"),
  msg("this file was made by a newer version of Cognicon"),
  msg("this is not a Cognicon campaign"),
  msg("this is not a Cognicon campaign file"),
  msg("too many attempts, try again in 15 minutes"),
  msg("two-factor login is already on"),
  msg("use a PNG, JPG, WebP, GIF, AVIF or SVG image up to 10 MB"),
  msg("world {name} has no data folder"),
];
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
function serverText(text) {
  if (text in words) return tr(text);
  for (const known of SERVER_SAYS.filter((x) => x.includes("{"))) {
    const [before, after] = known.split(/\{\w+\}/), found = text.match(new RegExp(`^${escaped(before)}(.*)${escaped(after)}$`));
    if (found) return tr(known, { [known.match(/\{(\w+)\}/)[1]]: found[1] });
  }
  return text;
}

const KINDS = { player: msg("Player"), npc: msg("NPC"), enemy: msg("Enemy"), item: msg("Item") };
const GROUPS = { player: msg("Players"), npc: msg("NPCs"), enemy: msg("Enemies"), item: msg("Items") };
const FEELINGS = { "-3": msg("Hatred"), "-2": msg("Hostile"), "-1": msg("Distrust"), 0: msg("Neutral"), 1: msg("Friendly"), 2: msg("Trust"), 3: msg("Devotion") };
const COLORS = { "-3": "#d3322a", "-2": "#d8603a", "-1": "#d99545", 0: "#94897a", 1: "#8fae55", 2: "#4fa564", 3: "#2ba698" };
let me, local, limited, campaign, graph = { categories: [], folders: [], entities: [], relations: [] }, cy, selected = null;
/** Categories switched off with the buttons above the list. */
const unshown = new Set(), openFolders = new Set();
/** Set in a player view, which only ever receives what players may see. */
const query = new URLSearchParams(location.search);
const shared = query.get("view") === "player" ? { campaign: +query.get("campaign"), character: +query.get("character") || null } : null;

/** Builds DOM nodes. Text is never parsed as HTML, so names cannot inject code. */
function h(tag, props = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k in el && k !== "list") el[k] = v; else el.setAttribute(k, v);
  }
  el.append(...kids.flat(Infinity).filter((x) => x !== null && x !== undefined && x !== false));
  return el;
}

async function api(method, path, body) {
  const raw = body instanceof Blob;
  const res = await fetch("/api" + path, {
    method,
    headers: { "x-relations": "1", ...(body && !raw ? { "content-type": "application/json" } : {}) },
    body: raw ? body : body && JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({ error: msg("The server sent an unreadable answer.") }));
  if (!res.ok) {
    if (res.status === 401 && me) location.reload();
    throw Object.assign(new Error(serverText(data.error || msg("That did not work."))), data);
  }
  return data;
}

let toastTimer;
function toast(text) {
  $("#toast").textContent = text;
  $("#toast").hidePopover?.();
  $("#toast").showPopover?.();
  $("#toast").classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $("#toast").classList.remove("on"), 3500);
}
const act = (fn) => async (...a) => { try { await fn(...a); } catch (e) { toast(e.message); } };

function field(label, el) { return h("label", {}, label, el); }
function check(label, checked) {
  const box = h("input", { type: "checkbox", checked });
  return [box, h("label", { className: "check" }, box, label)];
}

/** Checks a form here, because browsers word their hints in their own language. */
function incomplete(form, error) {
  const missing = form.querySelector(":invalid");
  if (!missing) return false;
  error.textContent = missing.validity.valueMissing ? tr("Fill in the marked field.") : missing.validity.customError ? tr("The two passwords are not the same.") : serverText("the password must be at least 12 characters");
  missing.focus();
  return true;
}

/** Asks for a new password twice, so a typo cannot lock anyone out. */
function newPassword(label) {
  const make = () => h("input", { type: "password", required: true, minLength: 12, autocomplete: "new-password" });
  const first = make(), again = make();
  first.oninput = again.oninput = () => again.setCustomValidity(first.value === again.value ? "" : "different");
  return { input: first, fields: [field(label, first), field(tr("Repeat password"), again)] };
}

/** `submit` may return KEEP_OPEN after moving on to another dialog. */
const KEEP_OPEN = Symbol();
function dialog(title, content, action, submit, wide = false) {
  const error = h("p", { className: "error", role: "alert" });
  const go = action && h("button", { type: "submit" }, action);
  const form = h("form", { noValidate: true }, h("h2", {}, title), content, error,
    h("div", { className: "row" }, go, h("button", { type: "button", className: "quiet", onclick: () => $("#dialog").close() }, action ? tr("Cancel") : tr("Close"))));
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (!go || incomplete(form, error)) return;
    go.disabled = true;
    error.textContent = "";
    try { if ((await submit()) !== KEEP_OPEN) $("#dialog").close(); } catch (err) { error.textContent = err.message; }
    go.disabled = false;
  };
  $("#dialog").replaceChildren(form);
  $("#dialog").classList.toggle("wide", wide);
  if (!$("#dialog").open) $("#dialog").showModal();
}

async function aboutSection() {
  const { source, version } = await api("GET", "/state");
  return h("section", { className: "about" }, h("h3", {}, tr("About")),
    h("div", { className: "brand" }, h("img", { src: "/icon.png", alt: "" }), h("div", {}, h("h1", {}, "Cognicon"), h("p", {}, tr("TTRPG Relationship Tracker")))),
    h("p", {}, tr("Cognicon maps the people, enemies and treasures of your campaign and shows how each one truly sees the others. It is made for GMs who want every friendship, grudge and secret at hand.")),
    h("p", {}, trNodes("This project is {open}, created by Ultima Nobis. You may use, change and share it under the GNU AGPL, version 3 or later. It comes without any warranty.", { open: h("b", {}, tr("Open Source")) }), " ",
      local ? tr("Your campaigns stay on this computer.") : tr("Your campaigns stay on this server.")),
    h("div", { className: "badges" }, h("span", { className: "badge gold" }, "V" + version),
      h("button", { type: "button", className: "badge", onclick: act(licenceDialog) }, tr("AGPL-3.0 licence")),
      h("a", { className: "badge", href: source, rel: "noreferrer", ...(local ? {} : { target: "_blank" }) }, "GitHub")),
    h("p", {}, "© 2027 Ultima Nobis"));
}

async function licenceDialog() {
  const text = await (await fetch("/licenses.txt")).text();
  dialog(tr("Licences"), h("pre", { tabIndex: 0 }, text), null, null, true);
}

async function aboutDialog() {
  dialog("Cognicon", await aboutSection(), null, null, true);
}

/* ---------- login ---------- */
function gate(title, content, action, submit) {
  $("#table").hidden = true;
  const error = h("p", { className: "error", role: "alert" });
  const go = h("button", {}, action);
  const form = h("form", { noValidate: true }, h("img", { className: "logo", src: "/icon.png", alt: "" }), h("h1", {}, title), content, error, go);
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (incomplete(form, error)) return;
    go.disabled = true;
    try { await submit(); } catch (err) { error.textContent = err.message; }
    go.disabled = false;
  };
  $("#gate").replaceChildren(form, languagePicker(), h("button", { className: "notice", onclick: act(aboutDialog) }, tr("© 2027 Ultima Nobis, open source (AGPL-3.0)")));
  $("#gate").hidden = false;
  form.querySelector("input")?.focus();
}

function loginGate() {
  const name = h("input", { autocomplete: "username", required: true });
  const password = h("input", { type: "password", autocomplete: "current-password", required: true });
  const code = h("input", { inputMode: "numeric", autocomplete: "one-time-code" });
  const codeField = field(tr("Two-factor code"), code);
  codeField.hidden = true;
  gate("Cognicon", [field(tr("Name"), name), field(tr("Password"), password), codeField], tr("Log in"), async () => {
    try {
      await api("POST", "/login", { name: name.value, password: password.value, code: code.value || null });
      start();
    } catch (e) {
      if (e.need_code) { codeField.hidden = false; code.focus(); }
      throw e;
    }
  });
}

function setupGate() {
  const code = h("input", { required: true, autocomplete: "off" });
  const name = h("input", { required: true, autocomplete: "username" });
  const { input: password, fields } = newPassword(tr("Password, at least 12 characters"));
  gate(tr("Create the GM account"), [h("p", { className: "soft" }, tr("The setup code is in the server log.")),
    field(tr("Setup code"), code), field(tr("Your name"), name), fields], tr("Create account"),
    async () => { await api("POST", "/setup", { code: code.value, name: name.value, password: password.value }); start(); });
}

function ownPasswordGate() {
  const { input, fields } = newPassword(tr("New password, at least 12 characters"));
  gate(tr("Choose your own password"), [h("p", { className: "soft" }, tr("Your GM gave you a temporary password. Choose one that only you know.")), fields], tr("Save"),
    async () => { await api("POST", "/password", { password: input.value }); start(); });
}

/** What to show for switching on two-factor login, and how to finish it. */
async function twoFactorSteps() {
  const { secret, qr } = await api("POST", "/2fa/enroll", {});
  const code = h("input", { inputMode: "numeric", required: true, autocomplete: "one-time-code" });
  return { confirm: () => api("POST", "/2fa/confirm", { code: code.value }), content: [h("p", {}, tr("Scan this with an authenticator app, then enter the code it shows.")),
    h("img", { className: "qr", src: "data:image/png;base64," + qr, alt: tr("QR code for your authenticator app") }),
    h("p", { className: "soft" }, trNodes("Or type this key: {key}", { key: h("code", {}, secret) })), field(tr("Code"), code)] };
}

async function twoFactorGate() {
  const { content, confirm } = await twoFactorSteps();
  gate(tr("Protect your account"), content, tr("Switch on two-factor login"), async () => { await confirm(); start(); });
}

/* ---------- accounts ---------- */
/** Back to a list or to Settings after a smaller window, with a message. */
async function backTo(open, text) { await open(); toast(text); return KEEP_OPEN; }

function accountSection() {
  const button = (text, open) => h("button", { type: "button", className: "quiet", onclick: act(open) }, text);
  return h("section", {}, h("h3", {}, tr("My account")), h("p", {}, h("b", {}, me.name)),
    h("p", { className: "soft" }, me.two_factor ? tr("Two-factor login is on.") : tr("Two-factor login asks for a code from your phone as well as your password.")),
    h("div", { className: "row" }, button(tr("Change password"), changePasswordDialog),
      !me.two_factor ? button(tr("Switch on two-factor login"), twoFactorDialog) : !me.gm && !me.admin && button(tr("Switch off two-factor login"), twoFactorOffDialog)));
}

function changePasswordDialog() {
  const current = h("input", { type: "password", required: true, autocomplete: "current-password" });
  const { input, fields } = newPassword(tr("New password, at least 12 characters"));
  dialog(tr("Change password"), [field(tr("Current password"), current), fields], tr("Save"), async () => {
    await api("POST", "/password", { current: current.value, password: input.value });
    return backTo(settingsDialog, tr("Your password was changed. Other devices are logged out."));
  });
}

async function twoFactorDialog() {
  const { content, confirm } = await twoFactorSteps();
  dialog(tr("Switch on two-factor login"), content, tr("Switch on"), async () => {
    await confirm();
    me.two_factor = true;
    return backTo(settingsDialog, tr("Two-factor login is on."));
  });
}

function twoFactorOffDialog() {
  const password = h("input", { type: "password", required: true, autocomplete: "current-password" });
  dialog(tr("Switch off two-factor login"), field(tr("Current password"), password), tr("Switch off"), async () => {
    await api("POST", "/2fa/disable", { password: password.value });
    me.two_factor = false;
    return backTo(settingsDialog, tr("Two-factor login is off."));
  });
}

/** Accounts for the admin. A GM without that right only links characters to players. */
async function playersDialog() {
  const users = (await api("GET", "/users")).filter((u) => me.admin || (!u.gm && !u.admin)).sort((a, b) => b.admin - a.admin);
  const button = (text, className, onclick) => h("button", { type: "button", className, onclick }, text);
  const sees = (u) => u.gm ? (u.two_factor ? tr("Sees everything") : tr("Becomes GM after switching on two-factor login"))
    : !u.characters ? tr("Sees everything you have revealed") : u.characters.length ? tr("Sees: {names}", { names: u.characters.map((c) => c.name).join(", ") }) : tr("Sees nothing: the linked characters are gone");
  const row = (u) => h("div", { className: "account" },
    h("div", { className: "row" }, h("b", {}, u.name), u.admin && h("span", { className: "badge gold" }, tr("Admin")), u.gm && h("span", { className: "badge gold" }, tr("GM")),
      u.two_factor && h("span", { className: "badge" }, tr("Two-factor on")), u.must_change && h("span", { className: "badge" }, tr("Temporary password"))),
    h("p", { className: "soft" }, sees(u)),
    h("div", { className: "row" }, !u.gm && button(tr("Link characters"), "quiet", act(() => linkDialog(u))),
      me.admin && button(roleText(u), "quiet", () => roleDialog(u)),
      me.admin && !u.admin && [button(tr("Reset password"), "quiet", () => resetPasswordDialog(u)),
        u.two_factor && button(tr("Switch off two-factor login"), "quiet", () => resetTwoFactorDialog(u)),
        button(tr("Delete…"), "danger", () => removePlayerDialog(u))]));
  dialog(tr("Player accounts"), [h("p", { className: "soft" }, tr("Players log in with their own name and password and see only what you reveal.")),
    users.length ? users.map(row) : h("p", {}, tr("No players yet.")),
    me.admin && h("div", { className: "row" }, button(tr("Add player"), "green", addPlayerDialog))], null, null, true);
}

const roleText = (u) => u.admin ? (u.gm ? tr("Give up GM role") : tr("Take GM role")) : u.gm ? tr("Remove GM role") : tr("Make GM");

/** The admin gives the GM role to someone or takes it, also for their own account. */
function roleDialog(u) {
  const text = u.admin
    ? (u.gm ? tr("You then see only what players see. You keep the accounts and the Foundry import, and can take the GM role back at any time.") : tr("You then see everything again, including hidden entries, GM notes and private player notes."))
    : u.gm ? tr("{name} then sees only what players see.", { name: u.name }) : tr("{name} then sees and edits everything, including hidden entries, GM notes and private player notes, and can import from Foundry. Only you manage the accounts.", { name: u.name });
  dialog(roleText(u), [h("p", {}, h("b", {}, u.name)), h("p", {}, text)], roleText(u), async () => {
    await api("PUT", `/users/${u.id}/role`, { gm: !u.gm });
    if (u.admin) await start();
    return backTo(playersDialog, tr("The GM role is changed."));
  });
}

/** Limits a player to their own characters. One player can have several, such as a second form. */
async function linkDialog(u) {
  const all = await api("GET", "/characters"), linked = new Set(u.characters?.map((c) => c.id));
  const boxes = all.map((c) => ({ c, box: h("input", { type: "checkbox", checked: linked.has(c.id) }) }));
  const groups = [...new Set(all.map((c) => c.campaign))].map((id) => {
    const own = boxes.filter((b) => b.c.campaign === id);
    return h("details", { open: true }, h("summary", {}, own[0].c.campaign_name), own.map(({ c, box }) => h("label", { className: "leaf" }, box, h("span", { className: "grow" }, c.name))));
  });
  dialog(tr("Link characters to {name}", { name: u.name }), !all.length ? h("p", {}, tr("There are no player characters yet. Add an asset of the type Player first.")) :
    [h("p", { className: "soft" }, tr("Tick every character this player plays, second forms too. They then see only these and their revealed relations. With none ticked, they see everything you have revealed.")),
      h("div", { className: "pick short" }, groups)], all.length ? tr("Save") : null, async () => {
    await api("PUT", `/users/${u.id}/characters`, { ids: boxes.filter((b) => b.box.checked).map((b) => b.c.id) });
    return backTo(playersDialog, tr("The linked characters are saved."));
  });
}

const temporaryPassword = () => newPassword(tr("Temporary password, at least 12 characters"));

function addPlayerDialog() {
  const name = h("input", { required: true, maxLength: 40, autocomplete: "off" });
  const { input, fields } = temporaryPassword();
  dialog(tr("Add player"), [field(tr("Name"), name), fields, h("p", { className: "soft" }, tr("Players choose their own password when they first log in with this one."))], tr("Add player"), async () => {
    await api("POST", "/users", { name: name.value, password: input.value });
    return backTo(playersDialog, tr("{name} can now log in.", { name: name.value }));
  });
}

function resetPasswordDialog(u) {
  const { input, fields } = temporaryPassword();
  dialog(tr("New password for {name}", { name: u.name }), [fields, h("p", { className: "soft" }, tr("This logs the player out everywhere. They choose their own password at the next login."))], tr("Reset password"), async () => {
    await api("PUT", `/users/${u.id}/password`, { password: input.value });
    return backTo(playersDialog, tr("The new password is set."));
  });
}

function resetTwoFactorDialog(u) {
  dialog(tr("Switch off two-factor login for {name}?", { name: u.name }), h("p", {}, tr("Do this when a player has lost their phone. They can switch it on again in Settings.")), tr("Switch off"), async () => {
    await api("DELETE", `/users/${u.id}/2fa`);
    return backTo(playersDialog, tr("Two-factor login is off."));
  });
}

function removePlayerDialog(u) {
  dialog(tr("Delete {name}?", { name: u.name }), h("p", {}, tr("The account is deleted and logged out everywhere. Your campaigns stay as they are.")), tr("Delete"), async () => {
    await api("DELETE", "/users/" + u.id);
    return backTo(playersDialog, tr("{name} was deleted.", { name: u.name }));
  });
}

/* ---------- categories ---------- */
// Built-in kinds are keyed by name, the GM's own categories by "c" and their id.
const typeKey = (e) => (e.category ? "c" + e.category : e.kind);
const category = (e) => graph.categories.find((c) => c.id === e.category);
const typeName = (e) => category(e)?.name ?? tr(KINDS[e.kind]);
const isPlayer = (e) => e.kind === "player" && !e.category;
const allTypes = () => [...Object.keys(KINDS).map((key) => ({ key, name: tr(KINDS[key]), group: tr(GROUPS[key]) })),
  ...graph.categories.map((c) => ({ key: "c" + c.id, name: c.name, group: c.name, own: c }))];
const typeOptions = () => allTypes().map((t) => h("option", { value: t.key }, t.name));
/** The fields to save for a chosen type. The built-in kind stays underneath a category. */
const typeFields = (key, kind) => (key in KINDS ? { kind: key, category: null } : { kind, category: +key.slice(1) });
function tint(el, own) { if (own) el.style.setProperty("--c", own.color); return el; }

function drawKinds() {
  $("#kinds").replaceChildren(...allTypes().map((t) => {
    const b = tint(h("button", { type: "button", className: t.own ? "" : t.key, title: t.own && me.gm ? tr("{name}: right-click to change", { name: t.name }) : t.group }, h("span", { className: "dot" }), t.group), t.own);
    b.setAttribute("aria-pressed", !unshown.has(t.key));
    b.onclick = () => { unshown.has(t.key) ? unshown.delete(t.key) : unshown.add(t.key); b.setAttribute("aria-pressed", !unshown.has(t.key)); applyFilter(); };
    b.oncontextmenu = (ev) => {
      ev.preventDefault();
      if (t.own && me.gm) showMenu(pointOf(ev), [[tr("Edit category…"), () => categoryDialog(t.own)], [tr("Delete category…"), () => removeCategoryDialog(t.own), true]]);
    };
    return b;
  }));
}

const SWATCHES = { [msg("Teal")]: "#2fa39a", [msg("Green")]: "#5c9e45", [msg("Lime")]: "#9aa32e", [msg("Orange")]: "#d97a2b", [msg("Brown")]: "#a3714d", [msg("Pink")]: "#d0639b", [msg("Magenta")]: "#b25ac0", [msg("Indigo")]: "#6b78d6", [msg("Cyan")]: "#2f9fc4", [msg("Grey")]: "#8a8f98" };

function categoryDialog(c) {
  const name = h("input", { value: c?.name || "", required: true, maxLength: 40, placeholder: tr("Gods, factions, places") });
  const used = new Set(graph.categories.map((x) => x.color));
  const start = c?.color ?? Object.values(SWATCHES).find((x) => !used.has(x)) ?? "#2fa39a";
  const colors = h("div", { className: "swatches", role: "radiogroup" }, Object.entries(SWATCHES).map(([word, value]) => {
    const dot = h("input", { type: "radio", name: "color", value, checked: value === start, title: tr(word) });
    dot.setAttribute("aria-label", tr(word));
    dot.style.setProperty("--c", value);
    return dot;
  }));
  colors.setAttribute("aria-label", tr("Colour"));
  dialog(c ? tr("Edit {name}", { name: c.name }) : tr("Add a category"), [field(tr("Category name"), name), h("p", { className: "soft" }, tr("Colour")), colors], c ? tr("Save") : tr("Add"), async () => {
    const body = { name: name.value, color: colors.querySelector(":checked")?.value ?? start };
    if (c) await api("PUT", `/campaigns/${campaign}/categories/${c.id}`, body);
    else await api("POST", `/campaigns/${campaign}/categories`, body);
    await load();
    toast(c ? tr("Category saved.") : tr("{name} is ready. Choose it under Category in any asset.", { name: name.value.trim() }));
  });
}

function removeCategoryDialog(c) {
  const inside = graph.entities.filter((e) => e.category === c.id).length;
  dialog(tr("Delete the category {name}?", { name: c.name }), h("p", {}, inside ? trn(inside, "Nothing in it is deleted. {n} entry goes back to being a player, NPC, enemy or item, as before.", "Nothing in it is deleted. {n} entries go back to being a player, NPC, enemy or item, as before.") : tr("It is empty.")), tr("Delete"), async () => {
    await api("DELETE", `/campaigns/${campaign}/categories/${c.id}`);
    unshown.delete("c" + c.id);
    await load();
    toast(tr("{name} was deleted.", { name: c.name }));
  });
}

/* ---------- each person's own view ---------- */
// What someone hides, and where a player moves things, stays in their own browser.
let mine = { off: [], places: {} };
const mineKey = () => `view:${campaign}:${shared ? shared.character || "party" : me.gm ? "gm" : "player:" + me.name}`;

function readMine() {
  let saved = null;
  try { saved = JSON.parse(localStorage.getItem(mineKey())); } catch { /* start fresh */ }
  // Ids can be used again after a deletion, so forget those that are gone.
  const known = new Set(graph.entities.map((e) => e.id));
  mine = { off: (saved?.off || []).filter((id) => known.has(id)), places: Object.fromEntries(Object.entries(saved?.places || {}).filter(([id]) => known.has(+id))) };
  if (saved) saveMine();
}

function saveMine() {
  if (mine.off.length || Object.keys(mine.places).length) localStorage.setItem(mineKey(), JSON.stringify(mine));
  else localStorage.removeItem(mineKey());
}

function setOff(ids, off) {
  mine.off = mine.off.filter((id) => !ids.includes(id)).concat(off ? ids : []);
  saveMine();
  if (off && ids.includes(selected)) select(null);
  applyFilter();
}

function hiddenMenu(at, options) {
  const list = mine.off.map(entity).filter(Boolean).sort((a, b) => a.name.localeCompare(b.name));
  if (list.length) showMenu(at, [[tr("Show all"), () => setOff([...mine.off], false)], ...list.map((e) => [tr("Show {name}", { name: e.name }), () => setOff([e.id], false)])], options);
}

/** Remembers the whole arrangement, so that later reveals do not shuffle it. */
function rememberPlaces() {
  cy.nodes().forEach((node) => { const { x, y } = node.position(); mine.places[node.id().slice(1)] = [Math.round(x), Math.round(y)]; });
  saveMine();
  $("#reset").hidden = false;
}

/** The player's own places first; anything new is put where it covers nothing. */
function ownPlaces(places) {
  const kept = new Map(Object.entries(mine.places).map(([id, [x, y]]) => [+id, { x, y }]));
  if (!kept.size) return places;
  const taken = [...kept.values()];
  for (const e of graph.entities) {
    if (kept.has(e.id)) continue;
    const at = { ...(places.get(e.id) || { x: e.x, y: e.y }) };
    while (taken.some((p) => Math.abs(p.x - at.x) < 120 && Math.abs(p.y - at.y) < 110)) at.x += 130;
    kept.set(e.id, at);
    taken.push(at);
  }
  return kept;
}

/* ---------- map ---------- */
const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const imageUrl = (e) => `/api/campaigns/${campaign}/entities/${e.id}/image?v=${e.image.slice(0, 12)}`;

function initials(name, color) {
  const text = name.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => [...w][0].toUpperCase()).join("").replace(/[<>&"]/g, "");
  return "data:image/svg+xml;utf8," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><text x="32" y="40" text-anchor="middle" font-family="Nunito,sans-serif" font-weight="700" font-size="22" fill="${color}">${text}</text></svg>`);
}

function mapStyle() {
  return [
    { selector: "node", style: {
      width: 64, height: 64, label: "data(name)", color: css("--ink"), "font-family": "Nunito, sans-serif", "font-size": 15, "font-weight": 700,
      "text-valign": "bottom", "text-margin-y": 7, "text-wrap": "ellipsis", "text-max-width": 130, "min-zoomed-font-size": 7,
      "text-outline-width": 3, "text-outline-color": css("--bg"), "background-color": css("--panel"), "border-width": 4 } },
    { selector: "node[image]", style: { "background-image": "data(image)", "background-fit": "cover", "background-image-crossorigin": "null" } },
    ...Object.keys(KINDS).map((k) => ({ selector: `node[kind="${k}"]`, style: { "border-color": css("--" + k) } })),
    { selector: "node[tint]", style: { "border-color": "data(tint)" } },
    { selector: "node[!image]", style: { "background-image": (n) => initials(n.data("name"), n.data("tint") || css("--" + n.data("kind"))), "background-fit": "contain" } },
    { selector: 'node[kind="item"]', style: { shape: "round-rectangle", "corner-radius": 20 } },
    { selector: 'node[kind="enemy"]', style: { "border-style": "double", "border-width": 8 } },
    { selector: "node[!revealed]", style: { "border-opacity": 0.45 } },
    { selector: "edge", style: {
      width: 3, "curve-style": "bezier", "control-point-step-size": 70, "line-cap": "round", "line-color": "data(color)", "target-arrow-color": "data(color)",
      "target-arrow-shape": "triangle", label: "data(label)", color: css("--ink"), "font-family": "Nunito, sans-serif", "font-size": 13,
      "text-rotation": "autorotate", "text-outline-width": 3, "text-outline-color": css("--bg"), "min-zoomed-font-size": 7 } },
    { selector: "edge[!revealed]", style: { "line-style": "dashed" } },
    { selector: ".faded", style: { opacity: 0.13 } },
    { selector: "node:selected", style: { "border-width": 9 } },
  ];
}

/** One character in the middle, everyone they are tied to around them. */
function ringPlaces(entities, centres) {
  const others = entities.filter((e) => !centres.includes(e.id));
  const radius = Math.max(290, others.length * 26), half = ((centres.length - 1) * 260) / 2;
  return new Map([...centres.map((id, i) => [id, { x: i * 260 - half, y: 0 }]), ...others.map((e, i) => {
    const angle = (i / others.length) * 2 * Math.PI - Math.PI / 6;
    return [e.id, { x: (radius * 1.25 + half) * Math.cos(angle), y: radius * Math.sin(angle) }];
  })]);
}
/** Entries without a saved place are set out in one block per folder. */
function startingPlaces(entities) {
  const groups = new Map();
  for (const e of entities) {
    if (e.x !== null && e.y !== null) continue;
    const key = e.folder ?? "kind:" + typeKey(e);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(e);
  }
  const places = new Map();
  const placed = entities.filter((e) => e.y !== null);
  let x = 0, y = placed.length ? Math.max(...placed.map((e) => e.y)) + 220 : 0, rowHeight = 0;
  const total = [...groups.values()].reduce((n, g) => n + g.length, 0);
  const maxWidth = Math.max(1100, Math.sqrt(total) * 190);
  for (const group of groups.values()) {
    const columns = Math.ceil(Math.sqrt(group.length * 1.5));
    const width = columns * 140, height = Math.ceil(group.length / columns) * 130;
    if (x && x + width > maxWidth) { x = 0; y += rowHeight + 120; rowHeight = 0; }
    group.forEach((e, i) => places.set(e.id, { x: x + (i % columns) * 140, y: y + Math.floor(i / columns) * 130 }));
    x += width + 120;
    rowHeight = Math.max(rowHeight, height);
  }
  return places;
}

/** The characters this view belongs to, if it is not the whole party's. */
const ownCharacters = () => (shared ? [shared.character].filter(Boolean) : graph.own || []).filter((id) => entity(id));

function drawMap(refit) {
  const centres = ownCharacters();
  let places = centres.length ? ringPlaces(graph.entities, centres) : startingPlaces(graph.entities);
  if (!me.gm) places = ownPlaces(places);
  const elements = [
    ...graph.entities.map((e) => ({ group: "nodes", data: { id: "e" + e.id, name: e.name, revealed: e.revealed, ...(category(e) ? { kind: "own", tint: category(e).color } : { kind: e.kind }), ...(e.image ? { image: imageUrl(e) } : {}) },
      position: places.get(e.id) || { x: e.x, y: e.y } })),
    ...graph.relations.map((r) => ({ group: "edges", data: { id: "r" + r.id, source: "e" + r.from, target: "e" + r.to, revealed: r.revealed,
      label: r.label || tr(FEELINGS[r.attitude]), color: COLORS[r.attitude] } })),
  ];
  const view = cy?.nodes().length && !refit ? { zoom: cy.zoom(), pan: { ...cy.pan() } } : null;
  cy?.destroy();
  cy = cytoscape({ container: $("#map"), elements, style: mapStyle(), layout: { name: "preset" }, minZoom: 0.05, maxZoom: 3 });
  if (view) cy.viewport(view);
  cy.on("tap", "node", (ev) => select(+ev.target.id().slice(1)));
  cy.on("tap", "edge", (ev) => select(+ev.target.source().id().slice(1)));
  cy.on("tap", (ev) => { if (ev.target === cy) select(null); });
  // On press, like a normal right-click, so a slightly moving hand does not cancel it.
  cy.on("cxttapstart", (ev) => { if (!ev.originalEvent.touches) mapMenu(ev); });
  cy.on("taphold", (ev) => { if (ev.originalEvent.touches) mapMenu(ev); });
  holding = false;
  cy.on("grab", () => { holding = true; });
  cy.on("free", () => { holding = false; });
  cy.on("dragfree", "node", act((ev) => savePlace(ev.target)));
  applyFilter();
  if (!view) fit();
}

/** True while something on the map is being dragged. */
let holding = false;

function mapMenu(ev) {
  const box = $("#map").getBoundingClientRect(), at = { x: box.left + ev.renderedPosition.x, y: box.top + ev.renderedPosition.y };
  if (ev.target === cy) hiddenMenu(at);
  else if (ev.target.isNode()) entryMenu(entity(+ev.target.id().slice(1)), at);
}

async function savePlace(node) {
  if (!me.gm) return rememberPlaces();
  const { x, y } = node.position(), id = +node.id().slice(1);
  Object.assign(graph.entities.find((e) => e.id === id), { x, y });
  await api("PUT", `/campaigns/${campaign}/entities/${id}/position`, { x, y });
}

function fit() {
  const nodes = cy.nodes(":visible");
  if (!nodes.length) return;
  cy.fit(nodes, 70);
  if (cy.zoom() > 1.3) { cy.zoom(1.3); cy.center(nodes); }
}

function visibleEntities() {
  const text = $("#search").value.trim().toLowerCase();
  const linked = new Set(graph.relations.flatMap((r) => [r.from, r.to]));
  return graph.entities.filter((e) => !unshown.has(typeKey(e)) && e.name.toLowerCase().includes(text) && (!$("#connected").checked || linked.has(e.id)));
}

/** A folder is on the map only if it and every folder above it are switched on. */
function folderOn(id) {
  for (let f = graph.folders.find((x) => x.id === id); f; f = graph.folders.find((x) => x.id === f.parent)) if (!f.active) return false;
  return true;
}

async function switchFolder(f, active) {
  f.active = active;
  applyFilter();
  try { await api("PUT", `/campaigns/${campaign}/folders/${f.id}/active`, { active }); } catch (e) { f.active = !active; applyFilter(); throw e; }
}

function applyFilter() {
  const list = visibleEntities();
  const on = new Map(graph.folders.map((f) => [f.id, folderOn(f.id)]));
  const off = new Set(mine.off), active = list.filter((e) => on.get(e.folder) ?? true);
  const mapped = active.filter((e) => !off.has(e.id)), ids = new Set(mapped.map((e) => "e" + e.id));
  cy?.batch(() => cy.nodes().forEach((n) => { n.style("display", ids.has(n.id()) ? "element" : "none"); }));
  drawTree(list);
  $("#hidden").hidden = !off.size;
  $("#hidden").textContent = tr("Hidden ({n})", { n: off.size });
  $("#reset").hidden = me.gm || !Object.keys(mine.places).length;
  const empty = $("#empty");
  empty.hidden = mapped.length > 0;
  empty.textContent = !campaign ? (me.gm ? tr("Create a campaign to begin.") : limited ? tr("You have no character here. Ask your GM to link one to you.") : tr("Your GM has not started a campaign yet."))
    : active.length ? tr("You have hidden everything here.")
    : list.length ? tr("All of these are in folders you switched off.")
    : graph.entities.length ? tr("Nothing matches your search and filters.")
    : me.gm ? tr("This map is blank. Add an asset or import a Foundry world.") : graph.own ? tr("You have no character here. Ask your GM to link one to you.") : tr("Your GM has not revealed anything yet.");
}

/** Entries picked in the sidebar with Ctrl or Shift, to drag or delete together. */
const marked = new Set();
let lastMarked = null;

function paintMarks() {
  for (const el of document.querySelectorAll("#tree .entry")) el.classList.toggle("marked", marked.has(+el.dataset.entry));
}

function pickEntry(e, ev) {
  if (me.gm && (ev.ctrlKey || ev.metaKey)) {
    marked.has(e.id) ? marked.delete(e.id) : marked.add(e.id);
  } else if (me.gm && ev.shiftKey && lastMarked) {
    const ids = [...document.querySelectorAll("#tree .entry")].filter((el) => !el.closest("details:not([open])")).map((el) => +el.dataset.entry);
    const [from, to] = [ids.indexOf(lastMarked), ids.indexOf(e.id)].sort((p, q) => p - q);
    if (from >= 0) for (const id of ids.slice(from, to + 1)) marked.add(id);
  } else {
    select(e.id);
    cy.animate({ center: { eles: cy.$id("e" + e.id) }, duration: 250 });
  }
  lastMarked = e.id;
  paintMarks();
}

function drawTree(list) {
  const off = new Set(mine.off);
  const row = (e) => {
    const el = h("button", { type: "button", className: `entry ${e.kind}${e.revealed || !me.gm ? "" : " secret"}${off.has(e.id) ? " away" : ""}`, title: off.has(e.id) ? tr("{name} (hidden on your map)", { name: e.name }) : e.name, onclick: (ev) => pickEntry(e, ev) },
      h("span", { className: "dot" }), e.name);
    el.dataset.entry = e.id;
    return tint(el, category(e));
  };
  const by = new Map();
  for (const e of list) { if (!by.has(e.folder)) by.set(e.folder, []); by.get(e.folder).push(e); }
  const searching = $("#search").value.trim() !== "";
  const count = (f) => (by.get(f.id)?.length || 0) + graph.folders.filter((x) => x.parent === f.id).reduce((n, x) => n + count(x), 0);
  const filtered = searching || allTypes().some((t) => unshown.has(t.key)) || $("#connected").checked;
  const branch = (parent) => graph.folders.filter((f) => f.parent === parent && (count(f) || !filtered)).map((f) => {
    const toggle = h("input", { type: "checkbox", checked: f.active, disabled: !folderOn(f.parent), title: tr("Show on the map") });
    toggle.setAttribute("aria-label", tr("Show {name} on the map", { name: f.name }));
    toggle.onchange = act(() => switchFolder(f, toggle.checked));
    const summary = h("summary", {}, h("span", { title: f.name }, `${f.name} (${count(f)})`), toggle);
    summary.dataset.folder = f.id;
    const el = h("details", { open: searching || openFolders.has(f.id), className: folderOn(f.id) ? "" : "off" }, summary, branch(f.id), (by.get(f.id) || []).map(row));
    el.ontoggle = () => { if (!searching) el.open ? openFolders.add(f.id) : openFolders.delete(f.id); };
    return el;
  });
  const scroll = $("#tree").scrollTop;
  $("#tree").replaceChildren(...branch(null), ...(by.get(null) || []).map(row));
  $("#tree").scrollTop = scroll;
  paintMarks();
}

/** Refreshes the list without redrawing the map, so nothing jumps around there. */
async function reloadTree() {
  graph = await api("GET", graphPath());
  last = JSON.stringify(graph);
  readMine();
  drawKinds();
  applyFilter();
  if (selected) select(entity(selected) ? selected : null);
}

/* ---------- menus ---------- */
// The browser's own "auto" popovers close when the right button is let go, so this one
// decides for itself: it stays until something is chosen, a click elsewhere or Escape.
let menuOpener = null, menuBack = null;
const menuOpen = () => $("#menu").matches(":popover-open");

function closeMenu() {
  if (menuOpen()) $("#menu").hidePopover();
  menuOpener = null;
}

/** Where a menu belongs. Opened with the keyboard there is no pointer, so use the element. */
function pointOf(ev) {
  if (ev.clientX || ev.clientY) return { x: ev.clientX, y: ev.clientY };
  const { left, bottom } = ev.target.getBoundingClientRect();
  return { x: left + 20, y: bottom };
}

function showMenu(at, items, { opener = null, above = false } = {}) {
  closeMenu();
  menuBack = document.activeElement;
  menuOpener = opener;
  const menu = $("#menu");
  menu.replaceChildren(...items.filter(Boolean).map(([text, run, danger]) => {
    const b = h("button", { type: "button", className: danger ? "danger" : "", onclick: () => { closeMenu(); run(); } }, text);
    b.setAttribute("role", "menuitem");
    return b;
  }));
  menu.showPopover();
  menu.style.left = Math.max(8, Math.min(at.x, innerWidth - menu.offsetWidth - 8)) + "px";
  menu.style.top = Math.max(8, Math.min(above ? at.y - menu.offsetHeight : at.y, innerHeight - menu.offsetHeight - 8)) + "px";
  menu.querySelector("button").focus({ focusVisible: false });
}

/** A button that opens a menu, and closes it when pressed again. */
function menuButton(button, open) {
  button.onclick = () => (menuOpen() && menuOpener === button ? closeMenu() : open(button.getBoundingClientRect(), button));
}

addEventListener("pointerdown", (ev) => {
  if (menuOpen() && !$("#menu").contains(ev.target) && !menuOpener?.contains(ev.target)) closeMenu();
}, true);
addEventListener("keydown", (ev) => {
  if (ev.key !== "Escape" || !menuOpen()) return;
  ev.preventDefault();
  ev.stopPropagation();
  closeMenu();
  menuBack?.focus?.({ focusVisible: false });
}, true);

function newFolderDialog(inside) {
  if (!campaign) return toast(tr("Create a campaign first."));
  const fresh = newFolderFields();
  fresh.parent.value = inside ?? "";
  fresh.name.required = true;
  dialog(tr("New folder"), fresh.el, tr("Create"), async () => {
    await fresh.create();
    if (fresh.parent.value) openFolders.add(+fresh.parent.value);
    await reloadTree();
  });
}

function renameFolderDialog(f) {
  const name = h("input", { value: f.name, required: true, maxLength: 200 });
  dialog(tr("Rename folder"), [field(tr("Folder name"), name), h("p", { className: "soft" }, tr("Foundry imports keep this name."))], tr("Rename"), async () => {
    await api("PUT", `/campaigns/${campaign}/folders/${f.id}`, { name: name.value });
    await reloadTree();
  });
  name.select();
}

function entryMenu(e, at) {
  const toggle = (ids, off, text) => [text, () => setOff(ids, off)];
  const off = mine.off.includes(e.id);
  if (me.gm && marked.size > 1 && marked.has(e.id)) {
    const list = graph.entities.filter((x) => marked.has(x.id)), ids = list.map((x) => x.id);
    return showMenu(at, [[tr("Show to players…"), () => visibilityDialog(list)], toggle(ids, !off, off ? trn(list.length, "Show {n} entry on my map", "Show {n} entries on my map") : trn(list.length, "Hide {n} entry on my map", "Hide {n} entries on my map")), [trn(list.length, "Delete {n} entry…", "Delete {n} entries…"), () => removeManyDialog(list), true]]);
  }
  const own = toggle([e.id], !off, off ? tr("Show on my map") : tr("Hide on my map"));
  if (!me.gm) return showMenu(at, [ownCharacters().includes(e.id) && graph.entities.length > 1 && [tr("Add relation…"), () => stanceDialog(e.id)], ...ownCharacters().filter((c) => c !== e.id).map((c) => [tr("How {name} sees {other}", { name: entity(c).name, other: e.name }) + "…", () => stanceDialog(c, e.id)]), own]);
  select(e.id);
  showMenu(at, [[tr("Edit…"), () => entityDialog(e)], [tr("Add relation…"), () => relationDialog({ from: e.id })], [tr("Show to players…"), () => visibilityDialog([e])],
    isPlayer(e) && [tr("Player view…"), () => playerViewDialog(e.id)], own, [tr("Delete…"), () => removeDialog(e), true]]);
}

const sortFolder = act(async (folder) => { await api("POST", `/campaigns/${campaign}/sort`, { folder }); await reloadTree(); });

$("#tree").addEventListener("contextmenu", (ev) => {
  ev.preventDefault();
  const row = ev.target.closest("[data-entry],[data-folder]");
  if (row?.dataset.entry) return entryMenu(entity(+row.dataset.entry), pointOf(ev));
  if (!me.gm) return;
  const f = row && graph.folders.find((x) => x.id === +row.dataset.folder);
  showMenu(pointOf(ev), [[f ? tr("New folder inside…") : tr("New folder…"), () => newFolderDialog(f?.id)], [tr("Sort A to Z"), () => sortFolder(f?.id ?? null)],
    f && [tr("Rename folder…"), () => renameFolderDialog(f)], f && [tr("Delete folder…"), () => removeFolderDialog(f), true]]);
});
for (const id of ["#map", "#menu"]) $(id).addEventListener("contextmenu", (ev) => ev.preventDefault());
$("#menu").addEventListener("keydown", (ev) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[ev.key];
  if (!step) return;
  ev.preventDefault();
  const all = [...$("#menu").children];
  all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus();
});

/* ---------- drag and drop in the sidebar ---------- */
// Pointer events rather than HTML drag and drop, which desktop webviews handle differently.
let drag = null;

function folderInside(id, ancestor) {
  for (let f = graph.folders.find((x) => x.id === id); f; f = graph.folders.find((x) => x.id === f.parent)) if (f.id === ancestor) return true;
  return false;
}

/** Where a drop at this point would go, or null if it is not possible. */
function dropTarget(px, py) {
  const at = document.elementFromPoint(px, py), outside = { parent: null, el: $("#outside"), mark: "drop-into" };
  if (at?.closest("#outside")) return outside;
  if (!at?.closest("#tree")) return null;
  const row = at.closest("[data-entry],[data-folder]");
  if (!row) return outside;
  const box = row.getBoundingClientRect(), part = (py - box.top) / box.height, after = part > 0.5;
  const beside = (parent, id) => ({ parent, anchor: { id, after }, el: row, mark: after ? "drop-after" : "drop-before" });
  if (row.dataset.folder) {
    const f = graph.folders.find((x) => x.id === +row.dataset.folder);
    if (drag.folder && folderInside(f.id, drag.folder)) return null;
    if (drag.folder && (part < 0.28 || part > 0.72)) return beside(f.parent, f.id);
    return { parent: f.id, el: row, mark: "drop-into" };
  }
  const e = entity(+row.dataset.entry);
  if (!drag.folder) return drag.ids.includes(e.id) ? null : beside(e.folder, e.id);
  if (!e.folder) return outside;
  return folderInside(e.folder, drag.folder) ? null : { parent: e.folder, el: $(`#tree [data-folder="${e.folder}"]`), mark: "drop-into" };
}

function clearMark() {
  drag.target?.el.classList.remove("drop-into", "drop-before", "drop-after");
}

function markTarget() {
  clearMark();
  drag.target = dropTarget(drag.x, drag.y);
  drag.target?.el.classList.add(drag.target.mark);
}

/** Runs every frame, because scrolling moves the list under a resting pointer. */
function trackDrag() {
  if (!drag?.on) return;
  const box = $("#tree").getBoundingClientRect();
  if (drag.x > box.left && drag.x < box.right) {
    if (drag.y < box.top + 34) $("#tree").scrollTop -= 9;
    else if (drag.y > box.bottom - 34 && drag.y < box.bottom) $("#tree").scrollTop += 9;
  }
  markTarget();
  // Resting on a closed folder opens it.
  const over = drag.target?.mark === "drop-into" && drag.target.el.dataset.folder ? drag.target.el : null;
  if (over !== drag.over) { drag.over = over; drag.since = performance.now(); }
  if (over && !over.parentElement.open && performance.now() - drag.since > 650) over.parentElement.open = true;
  drag.frame = requestAnimationFrame(trackDrag);
}

function startDrag() {
  const { entry, folder } = drag.row.dataset;
  if (folder) {
    drag.folder = +folder;
    drag.ids = [+folder];
  } else {
    drag.ids = marked.size > 1 && marked.has(+entry) ? graph.entities.filter((e) => marked.has(e.id)).map((e) => e.id) : [+entry];
  }
  const text = folder ? folderName(+folder) : drag.ids.length > 1 ? entries(drag.ids.length) : entity(+entry).name;
  drag.ghost = h("div", { id: "ghost" }, text);
  document.body.append(drag.ghost);
  document.body.classList.add("dragging");
  $("#outside").textContent = tr("Drop here for no folder");
  drag.on = true;
  drag.since = performance.now();
  trackDrag();
}

function endDrag() {
  if (!drag) return null;
  const done = drag;
  if (drag.on) {
    clearMark();
    cancelAnimationFrame(drag.frame);
    drag.ghost.remove();
    document.body.classList.remove("dragging");
    $("#outside").textContent = tr("Drag to arrange, right-click for more");
    // The click that follows a drop must not open or select anything.
    const swallow = (ev) => { ev.preventDefault(); ev.stopPropagation(); };
    addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => removeEventListener("click", swallow, { capture: true }), 50);
  }
  drag = null;
  return done.on ? done : null;
}

$("#tree").addEventListener("pointerdown", (ev) => {
  // Fingers scroll the list; the Folder box in the details works there instead.
  if (!me?.gm || ev.button || ev.pointerType === "touch" || ev.target.closest("input")) return;
  const row = ev.target.closest("[data-entry],[data-folder]");
  if (row) drag = { row, startX: ev.clientX, startY: ev.clientY, on: false };
});
addEventListener("pointermove", (ev) => {
  if (!drag) return;
  if (!ev.buttons) return endDrag();
  drag.x = ev.clientX;
  drag.y = ev.clientY;
  if (!drag.on && Math.hypot(drag.x - drag.startX, drag.y - drag.startY) > 6) startDrag();
  if (!drag.on) return;
  drag.ghost.style.transform = `translate(${drag.x + 14}px,${drag.y + 10}px)`;
  markTarget();
});
addEventListener("pointerup", act(async (ev) => {
  if (drag?.on) { clearMark(); drag.target = dropTarget(ev.clientX, ev.clientY); }
  const done = endDrag();
  if (!done?.target) return;
  const { parent, anchor } = done.target;
  await api("POST", `/campaigns/${campaign}/place`, { what: done.folder ? "folder" : "entry", ids: done.ids, parent, anchor: anchor ?? null });
  if (parent) openFolders.add(parent);
  await reloadTree();
}));
addEventListener("pointercancel", endDrag);
addEventListener("blur", endDrag);
addEventListener("keydown", (ev) => { if (ev.key === "Escape" && drag?.on) { ev.preventDefault(); endDrag(); } });

/* ---------- details ---------- */
const entity = (id) => graph.entities.find((e) => e.id === id);

/** Entries that keep a revealed relation out of the players' view. */
const blockers = (r) => [entity(r.from), entity(r.to)].filter((e) => e && !e.revealed);
const hiddenNames = (list) => listed(list.map((e) => e.name));

/** One line for the GM on who sees an entry. */
function visibleTo(e) {
  if (!e.revealed) return tr("Hidden from players.");
  const names = e.audience?.map((id) => entity(id)?.name).filter(Boolean);
  return [!names ? tr("Players can see this entry.") : names.length ? tr("Visible to: {names}.", { names: listed(names) }) : tr("Visible to nobody, because the chosen characters are gone."),
    e.introduced && tr("Also shown without a relation.")].filter(Boolean).join(" ");
}

/** The button in an entry's details with which players add or change a relation of their own characters. */
function playerRelation(id, speaks) {
  if (!speaks.length) return !shared && h("p", { className: "soft" }, tr("To add relations you need a character of your own. Ask your GM to link one to you."));
  if (graph.entities.length < 2) return null;
  const mine = speaks.includes(id), others = speaks.filter((own) => own !== id);
  const open = others.find((own) => !graph.relations.some((r) => r.from === own && r.to === id));
  return h("div", { className: "row" }, h("button", { onclick: () => (mine ? stanceDialog(id) : stanceDialog(open ?? others[0], id)) }, mine || open ? tr("Add relation") : tr("Edit relation")));
}

function select(id) {
  selected = id;
  marked.clear();
  if (id) marked.add(id);
  paintMarks();
  const e = id && entity(id), panel = $("#detail"), speaks = me.gm ? [] : ownCharacters();
  cy?.batch(() => {
    cy.elements().removeClass("faded").unselect();
    const node = cy.$id("e" + id);
    if (e && node.visible()) { node.select(); cy.elements().not(node.closedNeighborhood()).addClass("faded"); }
  });
  panel.hidden = !e;
  if (e) {
    panel.className = e.kind;
    panel.style.removeProperty("--c");
    tint(panel, category(e));
    const bond = (r, other, mine) => {
      const row = h("div", { className: "bond" }, h("div", {}, h("span", { className: "grow" }, entity(other)?.name || ""),
        me.gm ? h("button", { className: "quiet", onclick: () => relationDialog(r) }, tr("Edit")) : speaks.includes(r.from) && h("button", { className: "quiet", onclick: () => stanceDialog(r.from, r.to) }, tr("Edit"))),
        h("b", {}, tr(FEELINGS[r.attitude])), r.label ? `: ${r.label}` : "",
        me.gm && r.by_player && h("span", { className: "soft" }, " " + tr("(chosen by the player)")),
        !r.revealed && h("span", { className: "soft" }, " " + (r.by_player ? tr("(hidden from other players)") : tr("(hidden from players)"))),
        me.gm && r.revealed && blockers(r).length > 0 && h("p", { className: "soft" }, tr("Players cannot see this yet, because these are hidden: {names}.", { names: hiddenNames(blockers(r)) })),
        me.gm && r.gm_notes && h("p", { className: "soft" }, r.gm_notes));
      row.style.setProperty("--c", COLORS[r.attitude]);
      return row;
    };
    const out = graph.relations.filter((r) => r.from === id), into = graph.relations.filter((r) => r.to === id);
    panel.replaceChildren(...[
      e.image && h("img", { className: "portrait", src: imageUrl(e), alt: "" }),
      h("h2", {}, e.name),
      me.gm && kindPicker(e),
      me.gm && folderPicker(e),
      h("p", { className: "soft" }, [!me.gm && typeName(e), e.alignment].filter(Boolean).join(", ")),
      me.gm && h("p", { className: "soft" }, visibleTo(e)),
      me.gm && h("div", { className: "row tight" }, h("button", { className: "quiet", onclick: () => visibilityDialog([e]) }, tr("Show to players…"))),
      e.description && h("p", {}, e.description),
      ...speaks.filter((own) => own !== id && !graph.relations.some((r) => r.from === own && r.to === id)).map((own) =>
        h("div", { className: "bond undecided" }, h("div", {}, h("span", { className: "grow" }, tr("How {name} sees {other}", { name: entity(own).name, other: e.name })), h("button", { onclick: () => stanceDialog(own, id) }, tr("Decide"))),
          h("span", { className: "soft" }, tr("Not decided yet")))),
      me.gm && e.gm_notes && h("h3", {}, tr("GM notes")), me.gm && e.gm_notes && h("p", {}, e.gm_notes),
      h("h3", {}, tr("How {name} sees others", { name: e.name })), ...(out.length ? out.map((r) => bond(r, r.to)) : [h("p", { className: "soft" }, tr("No opinions recorded."))]),
      h("h3", {}, tr("How others see {name}", { name: e.name })), ...(into.length ? into.map((r) => bond(r, r.from)) : [h("p", { className: "soft" }, tr("No opinions recorded."))]),
      ...notesSection(e),
      !me.gm && playerRelation(id, speaks),
      me.gm && h("div", { className: "row" }, h("button", { onclick: () => relationDialog({ from: id }) }, tr("Add relation")),
        h("button", { className: "quiet", onclick: () => entityDialog(e) }, tr("Edit")),
        isPlayer(e) && h("button", { className: "quiet", onclick: () => playerViewDialog(e.id) }, tr("Player view"))),
    ].filter(Boolean));
  }
  requestAnimationFrame(() => cy?.resize());
}

/** Every folder with its full path, such as "Townsfolk / Thieves Guild". */
function folderOptions(none) {
  const path = (f) => { const up = graph.folders.find((x) => x.id === f.parent); return up ? `${path(up)} / ${f.name}` : f.name; };
  return [h("option", { value: "" }, none), ...graph.folders.map((f) => [f.id, path(f)]).sort((a, b) => a[1].localeCompare(b[1])).map(([id, text]) => h("option", { value: id }, text))];
}

function newFolderFields() {
  const name = h("input", { maxLength: 200 }), parent = h("select", {}, folderOptions(tr("Nothing, at the top")));
  return { el: h("div", {}, field(tr("Folder name"), name), field(tr("Inside"), parent)), name, parent,
    create: async () => (await api("POST", `/campaigns/${campaign}/folders`, { name: name.value, parent: parent.value ? +parent.value : null })).id };
}

const moveTo = (ids, folder) => api("POST", `/campaigns/${campaign}/move`, { ids, folder });
const folderName = (id) => graph.folders.find((f) => f.id === id)?.name;

function kindPicker(e) {
  const pick = h("select", {}, typeOptions());
  pick.value = typeKey(e);
  pick.onchange = act(async () => {
    await api("PUT", `/campaigns/${campaign}/entities/${e.id}`, { ...e, ...typeFields(pick.value, e.kind) });
    await load();
    toast(tr("{name} is now: {category}. Foundry imports keep this.", { name: e.name, category: pick.selectedOptions[0].textContent }));
  });
  return field(tr("Category"), pick);
}

function folderPicker(e) {
  const pick = h("select", {}, folderOptions(tr("No folder")), h("option", { value: "new" }, tr("New folder…")));
  pick.value = e.folder ?? "";
  pick.onchange = act(async () => {
    if (pick.value === "new") {
      pick.value = e.folder ?? "";
      const fresh = newFolderFields();
      fresh.name.required = true;
      return dialog(tr("New folder"), fresh.el, tr("Create and move"), async () => { const id = await fresh.create(); await moveTo([e.id], id); await load(); });
    }
    await moveTo([e.id], pick.value ? +pick.value : null);
    await load();
    toast(pick.value ? tr("{name} is now in this folder: {folder}.", { name: e.name, folder: folderName(+pick.value) }) : tr("{name} is no longer in a folder.", { name: e.name }));
  });
  return field(tr("Folder"), pick);
}

function entityDialog(e) {
  const name = h("input", { value: e?.name || "", required: true, maxLength: 200 });
  const kind = h("select", {}, typeOptions());
  kind.value = e ? typeKey(e) : "npc";
  const alignment = h("input", { value: e?.alignment || "" });
  const folder = h("select", {}, folderOptions(tr("No folder")));
  folder.value = e?.folder ?? "";
  const description = h("textarea", { value: e?.description || "" }), notes = h("textarea", { value: e?.gm_notes || "" });
  const picture = h("input", { type: "file", accept: "image/*", hidden: true }), chosen = h("span", { className: "soft grow" }, tr("No picture chosen"));
  picture.onchange = () => { chosen.textContent = picture.files[0]?.name ?? tr("No picture chosen"); };
  const pictureRow = h("div", { className: "row file" }, h("button", { type: "button", className: "quiet", onclick: () => picture.click() }, tr("Choose a picture…")), chosen, picture);
  const [revealed, revealedRow] = check(tr("Players can see this entry"), e?.revealed || false);
  dialog(e ? tr("Edit {name}", { name: e.name }) : tr("Add an asset"), [field(tr("Name"), name), field(tr("Category"), kind), field(tr("Alignment"), alignment), field(tr("Folder"), folder),
    h("p", { className: "soft" }, tr("Picture")), pictureRow, field(tr("Description"), description), field(tr("GM notes, never shown to players"), notes), revealedRow], e ? tr("Save") : tr("Add"), async () => {
    const body = { name: name.value, ...typeFields(kind.value, e?.kind || "npc"), alignment: alignment.value.trim() || null, folder: folder.value ? +folder.value : null,
      description: description.value, gm_notes: notes.value, revealed: revealed.checked };
    const base = `/campaigns/${campaign}/entities`;
    const id = e ? e.id : (await api("POST", base, body)).id;
    if (e) await api("PUT", `${base}/${id}`, body);
    // The entry exists now, so a rejected picture must not lead to a second one.
    if (picture.files[0]) await api("PUT", `${base}/${id}/image`, picture.files[0]).catch((err) => toast(tr("Saved without the picture: {reason}", { reason: err.message })));
    await load();
    select(id);
  });
}

const entries = (count) => trn(count, "{n} entry", "{n} entries");
const relations = (count) => trn(count, "{n} relation", "{n} relations");

function removeFolderDialog(f) {
  const folders = new Set([f.id]);
  for (let size = 0; size !== folders.size;) { size = folders.size; for (const x of graph.folders) if (folders.has(x.parent)) folders.add(x.id); }
  // Counted from the whole campaign, not only from what the filters show.
  const inside = graph.entities.filter((e) => folders.has(e.folder)), ids = new Set(inside.map((e) => e.id));
  const ties = graph.relations.filter((r) => ids.has(r.from) || ids.has(r.to)).length;
  dialog(tr("Delete the folder {name}?", { name: f.name }), [
    h("p", {}, tr("This deletes: {list}. It cannot be undone.", { list: listed([entries(inside.length), trn(folders.size - 1, "{n} subfolder", "{n} subfolders"), relations(ties)]) })),
    h("p", { className: "soft" }, tr("Nothing changes in Foundry, and the next import leaves these entries unticked. To only take the folder off the map, use its switch instead."))], tr("Delete"), async () => {
    await api("DELETE", `/campaigns/${campaign}/folders/${f.id}`);
    await load();
    toast(tr("{name} was deleted.", { name: f.name }));
  });
}

function removeManyDialog(list) {
  dialog(trn(list.length, "Delete {n} entry?", "Delete {n} entries?"), [
    h("p", {}, tr("This deletes these entries with all their relations: {list}. It cannot be undone.", { list: listed([...list.slice(0, 8).map((e) => e.name), ...(list.length > 8 ? [trn(list.length - 8, "{n} more", "{n} more")] : [])]) })),
    h("p", { className: "soft" }, tr("Nothing changes in Foundry, and the next import leaves these entries unticked."))], trn(list.length, "Delete {n} entry", "Delete {n} entries"), async () => {
    try { for (const e of list) await api("DELETE", `/campaigns/${campaign}/entities/${e.id}`); } finally { select(null); await load(); }
    toast(trn(list.length, "{n} entry was deleted.", "{n} entries were deleted."));
  });
}

function removeDialog(e) {
  dialog(tr("Delete {name}?", { name: e.name }), h("p", {}, tr("This also deletes all of its relations. It cannot be undone. Nothing changes in Foundry, and the next import leaves this entry unticked.")), tr("Delete"), async () => {
    await api("DELETE", `/campaigns/${campaign}/entities/${e.id}`);
    select(null);
    await load();
  });
}

/** A slider from hatred to devotion with the matching word. */
function feeling(value) {
  const word = h("b", {}), slider = h("input", { type: "range", min: -3, max: 3, step: 1, value });
  const show = () => { word.textContent = tr(FEELINGS[slider.value]); word.style.color = COLORS[slider.value]; };
  slider.oninput = show;
  show();
  return { slider, row: field(h("span", {}, tr("As:"), " ", word), slider) };
}

/** A player decides how one of their own characters sees someone. */
function stanceDialog(from, to) {
  const find = (a, b) => graph.relations.find((r) => r.from === a && r.to === b), others = (own) => graph.entities.filter((e) => e.id !== own);
  // Without a target, start with someone this character has no relation with yet.
  to ??= (others(from).find((e) => !find(from, e.id)) || others(from)[0]).id;
  const editing = !!find(from, to), option = (e) => h("option", { value: e.id }, `${e.name} (${typeName(e)})`);
  const who = h("select", { disabled: editing }, ownCharacters().map((id) => option(entity(id)))), whom = h("select", { disabled: editing });
  const { slider, row } = feeling(0);
  const label = h("input", { placeholder: tr("owes a life debt"), maxLength: 120 });
  const [open, openRow] = check(tr("Other players can see this"), false);
  const fill = () => {
    const now = find(+who.value, +whom.value);
    slider.value = now?.attitude ?? 0;
    slider.oninput();
    label.value = now?.label || "";
    open.checked = now?.revealed || false;
  };
  const targets = (chosen) => {
    whom.replaceChildren(...others(+who.value).map(option));
    if (chosen !== +who.value) whom.value = chosen;
    fill();
  };
  who.value = from;
  targets(to);
  who.onchange = () => targets(+whom.value);
  whom.onchange = fill;
  dialog(editing ? tr("Edit relation") : tr("Add a relation"), [field(tr("Who"), who), field(tr("Sees"), whom), row, field(tr("In a few words"), label), openRow, h("p", { className: "soft" }, tr("Your GM can always see this.")),
    editing && h("div", { className: "row" }, h("button", { type: "button", className: "danger", onclick: () => removeStanceDialog(from, to) }, tr("Delete relation")))], tr("Save"), async () => {
    const a = +who.value, b = +whom.value;
    await api("POST", `/campaigns/${campaign}/stance`, { from: a, to: b, attitude: +slider.value, label: label.value, revealed: open.checked });
    await load();
    select(selected === a ? a : b);
  });
}

/** A player writes about an entry, for themselves and the GM or for everyone. */
function noteDialog(e, note) {
  const text = h("textarea", { value: note?.text || "", required: true, maxLength: 4000, rows: 6 });
  const [open, openRow] = check(tr("Other players can see this"), note?.public || false);
  dialog(note ? tr("Edit note") : tr("Add note"), [field(tr("Note on {name}", { name: e.name }), text), openRow, h("p", { className: "soft" }, tr("Your GM can always see this."))], tr("Save"), async () => {
    const body = { text: text.value, public: open.checked };
    if (note) await api("PUT", `/campaigns/${campaign}/notes/${note.id}`, body);
    else await api("POST", `/campaigns/${campaign}/entities/${e.id}/notes`, body);
    await load();
  });
}

function removeNoteDialog(note) {
  dialog(tr("Delete note"), h("p", { className: "words" }, note.text), tr("Delete"), async () => {
    await api("DELETE", `/campaigns/${campaign}/notes/${note.id}`);
    await load();
  });
}

function notesSection(e) {
  const list = (graph.notes || []).filter((n) => n.entity === e.id), writes = !local && !shared && !me.gm;
  if (!list.length && !writes) return [];
  const button = (text, className, onclick) => h("button", { type: "button", className, onclick }, text);
  return [h("h3", {}, tr("Player notes")), ...list.map((n) => h("div", { className: "note" },
    h("div", { className: "row" }, h("span", { className: "badge gold" }, n.author), !n.public && h("span", { className: "badge" }, tr("Private"))),
    h("p", { className: "words" }, n.text),
    (n.mine || me.gm) && h("div", { className: "row" }, n.mine && button(tr("Edit"), "quiet", () => noteDialog(e, n)), button(tr("Delete…"), "quiet", () => removeNoteDialog(n))))),
    writes && h("div", { className: "row" }, button(tr("Add note"), "green", () => noteDialog(e)))];
}

/** A player takes back how their character sees someone. */
function removeStanceDialog(from, to) {
  const names = { name: entity(from).name, other: entity(to).name };
  dialog(tr("Delete relation"), [h("p", {}, h("b", {}, tr("How {name} sees {other}", names))), h("p", {}, tr("You can decide again later. How {other} feels about {name} may be hidden until then. If nothing else connects you, {other} can disappear from your map until your GM shows it again.", names))], tr("Delete"), async () => {
    await api("DELETE", `/campaigns/${campaign}/stance/${from}/${to}`);
    await load();
  });
}

/** Who may see these entries, and whether they show up before there is a relation. */
function visibilityDialog(list) {
  const all = (test) => list.every(test), one = list.length === 1 ? list[0] : null;
  const [revealed, revealedRow] = check(tr("Show to players"), all((e) => e.revealed));
  const [introduced, introducedRow] = check(tr("Also show it before there is a relation"), all((e) => e.introduced));
  const who = h("select", {}, h("option", { value: "" }, tr("Everyone")), h("option", { value: "some" }, tr("Only these characters")));
  const chosen = new Set(list[0].audience);
  const boxes = graph.entities.filter(isPlayer).map((e) => ({ e, box: h("input", { type: "checkbox", checked: chosen.has(e.id) }) }));
  const picks = h("div", { className: "pick short" }, boxes.map(({ e, box }) => h("label", { className: "leaf" }, box, h("span", { className: "grow" }, e.name))));
  who.value = list.some((e) => e.audience) ? "some" : "";
  const note = h("p", { className: "soft" }, boxes.length ? tr("The view of the whole party and players without a linked character then do not show it.") : tr("There are no player characters yet. Add an asset of the type Player first."));
  const more = h("div", {}, introducedRow, h("p", { className: "soft" }, tr("Players then decide how their character feels about it. Only after that do they see how it feels about them, if you switched that relation on for players.")), field(tr("Visible to"), who), picks, note);
  const show = () => { more.hidden = !revealed.checked; picks.hidden = !who.value || !boxes.length; note.hidden = !who.value; };
  revealed.onchange = who.onchange = show;
  show();
  dialog(one ? tr("Who can see {name}?", { name: one.name }) : trn(list.length, "Who can see {n} entry?", "Who can see {n} entries?"), [revealedRow, more], tr("Save"), async () => {
    const audience = who.value ? boxes.filter((b) => b.box.checked).map((b) => b.e.id) : null;
    if (revealed.checked && audience && !audience.length) throw new Error(tr("Tick at least one character."));
    await api("PUT", `/campaigns/${campaign}/visibility`, { ids: list.map((e) => e.id), revealed: revealed.checked, introduced: introduced.checked, audience });
    await load();
  });
}

function relationDialog(r) {
  const options = () => graph.entities.map((e) => h("option", { value: e.id }, `${e.name} (${typeName(e)})`));
  const from = h("select", { disabled: !!r.id }, options()), to = h("select", { disabled: !!r.id }, options());
  from.value = r.from;
  to.value = r.to ?? graph.entities.find((e) => e.id !== r.from)?.id ?? "";
  const { slider, row } = feeling(r.attitude ?? 0);
  const label = h("input", { value: r.label || "", placeholder: tr("owes a life debt"), maxLength: 120 });
  const notes = h("textarea", { value: r.gm_notes || "" });
  const [revealed, revealedRow] = check(tr("Players can see this relation"), r.revealed || false);
  const also = h("p", { className: "soft" });
  const explain = () => {
    const hidden = revealed.checked ? [from, to].map((x) => entity(+x.value)).filter((e) => e && !e.revealed) : [];
    also.hidden = !hidden.length;
    also.textContent = tr("Saving also shows all players the name, category, picture and description of: {names}.", { names: hiddenNames(hidden) });
  };
  revealed.onchange = from.onchange = to.onchange = explain;
  explain();
  dialog(r.id ? tr("Edit relation") : tr("Add a relation"), [field(tr("Who"), from), field(tr("Sees"), to), row,
    field(tr("In a few words"), label), field(tr("GM notes, never shown to players"), notes), revealedRow, also,
    r.id && h("div", { className: "row" }, h("button", { type: "button", className: "danger", onclick: act(async () => {
      await api("DELETE", `/campaigns/${campaign}/relations/${r.id}`); $("#dialog").close(); await load();
    }) }, tr("Delete relation")))], tr("Save"), async () => {
    await api("POST", `/campaigns/${campaign}/relations`, { from: +from.value, to: +to.value, attitude: +slider.value, label: label.value, gm_notes: notes.value, revealed: revealed.checked, reveal_entries: revealed.checked });
    await load();
  });
}

/* ---------- campaigns, import, players ---------- */
function playerViewDialog(id) {
  if (!campaign) return toast(tr("Create a campaign first."));
  const who = h("select", {}, h("option", { value: "" }, tr("The whole party")),
    graph.entities.filter(isPlayer).map((e) => h("option", { value: e.id }, e.name)));
  who.value = id ?? "";
  const info = h("p", { className: "soft" });
  const reveal = h("button", { type: "button", className: "quiet" });
  const count = async () => {
    const own = +who.value;
    const seen = await api("GET", `/campaigns/${campaign}/graph?player=true${own ? "&character=" + own : ""}`);
    if (own !== +who.value) return;
    const all = graph.relations.filter((r) => !own || r.from === own || r.to === own);
    const waiting = (r) => blockers(r).filter((e) => e.id !== own);
    const open = seen.relations;
    const hidden = [...new Set(all.filter((r) => r.revealed).flatMap(waiting))];
    info.textContent = tr("Visible relations: {n} of {total}.", { n: open.length, total: all.length }) +
      (hidden.length ? " " + tr("Some are switched on for players, but these are still hidden: {names}.", { names: hiddenNames(hidden) }) : open.length < all.length ? " " + tr("The others are switched off for players, limited to certain characters, or wait for a player to decide.") : "");
    reveal.hidden = !hidden.length;
    reveal.textContent = tr("Reveal {names}", { names: hiddenNames(hidden) });
    reveal.onclick = act(async () => {
      reveal.disabled = true;
      try {
        for (const e of hidden) await api("PUT", `/campaigns/${campaign}/entities/${e.id}`, { ...e, revealed: true });
        await load();
      } finally { reveal.disabled = false; }
      await count();
    });
  };
  who.onchange = act(count);
  act(count)();
  dialog(tr("Player view"), [h("p", {}, (local ? tr("Opens a separate window that is safe to share.") : tr("Opens a separate tab that is safe to share.")) + " " + tr("It never contains GM notes or anything hidden, and it follows your changes.")),
    field(tr("Seen by"), who), info, reveal], tr("Open"), async () => {
    const url = `/?view=player&campaign=${campaign}${who.value && "&character=" + who.value}`;
    // The desktop app catches this and opens a window; the current page stays.
    if (local) location.href = url; else window.open(url, "_blank");
  });
}

function campaignDialog() {
  const name = h("input", { required: true, maxLength: 200 });
  dialog(tr("New campaign"), field(tr("Campaign name"), name), tr("Create"), async () => {
    campaign = (await api("POST", "/campaigns", { name: name.value })).id;
    await loadCampaigns();
  });
}

async function settingsDialog() {
  const accounts = !local && (me.gm || me.admin) && h("section", {}, h("h3", {}, tr("Player accounts")), h("p", { className: "soft" }, tr("Players log in with their own name and password and see only what you reveal.")),
    h("div", { className: "row" }, h("button", { type: "button", className: "quiet", onclick: act(playersDialog) }, tr("Manage player accounts"))));
  if (!me.gm) return dialog(tr("Settings"), [h("section", {}, h("h3", {}, tr("Language")), languagePicker()), accountSection(), accounts, await aboutSection()], null, null, true);
  const list = await api("GET", "/campaigns");
  const row = (c) => {
    const name = h("input", { value: c.name, maxLength: 200 });
    name.setAttribute("aria-label", tr("Campaign name"));
    const save = h("button", { type: "button", className: "quiet", disabled: true }, tr("Rename"));
    name.oninput = () => { save.disabled = !name.value.trim() || name.value.trim() === c.name; };
    save.onclick = act(async () => {
      await api("PUT", `/campaigns/${c.id}`, { name: name.value });
      await settingsDialog();
      for (const o of $("#campaign").options) if (+o.value === c.id) o.textContent = name.value.trim();
      toast(tr("Campaign renamed."));
    });
    name.onkeydown = (ev) => { if (ev.key === "Enter") { ev.preventDefault(); if (!save.disabled) save.click(); } };
    return h("div", { className: "row campaign" }, name, save, h("button", { type: "button", className: "danger", onclick: act(() => removeCampaignDialog(c)) }, tr("Delete")));
  };

  const file = h("input", { type: "file", hidden: true });
  const pick = h("button", { type: "button", className: "quiet box", onclick: () => file.click() }, h("i"), tr("Import campaign"));
  file.onchange = act(async () => {
    if (!file.files[0]) return;
    pick.disabled = true;
    toast(tr("Importing the campaign…"));
    let ids;
    try { ({ ids } = await api("POST", "/campaigns/import-file", file.files[0])); campaign = ids[0]; } finally { pick.disabled = false; file.value = ""; }
    await loadCampaigns();
    $("#dialog").close();
    toast(trn(ids.length, "Imported {n} campaign.", "Imported {n} campaigns."));
  });
  dialog(tr("Settings"), [
    h("section", {}, h("h3", {}, tr("Language")), languagePicker()),
    h("section", {}, h("h3", {}, tr("Campaigns")), list.length ? list.map(row) : h("p", { className: "soft" }, tr("No campaigns yet. Use the green + to create one."))),
    h("section", {}, h("h3", {}, tr("Export & import")),
      h("p", { className: "soft" }, tr("Export saves the campaigns you choose as one .cognicon file, with pictures, folders, relations and GM notes. Import adds everything in such a file as new campaigns.")),
      h("div", { className: "row halves" }, list.length > 0 && h("button", { type: "button", className: "save", onclick: () => exportDialog(list) }, h("i"), tr("Export campaigns")), pick, file)),
    !local && accountSection(),
    accounts,
    await aboutSection()], null, null, true);
}

function exportDialog(list) {
  const tick = (text, checked) => { const box = h("input", { type: "checkbox", checked }); return { box, el: h("label", { className: "leaf" }, box, h("span", { className: "grow" }, text)) }; };
  const all = tick(tr("All campaigns"), false), rows = list.map((c) => ({ c, ...tick(c.name, c.id === campaign) }));
  all.el.classList.add("all");
  const refresh = () => {
    const on = rows.filter((r) => r.box.checked).length, go = $("#dialog button[type=submit]");
    all.box.checked = on === rows.length;
    all.box.indeterminate = on > 0 && on < rows.length;
    go.disabled = !on;
    go.textContent = trn(on, "Export {n} campaign", "Export {n} campaigns");
  };
  all.box.onchange = () => { for (const r of rows) r.box.checked = all.box.checked; refresh(); };
  for (const r of rows) r.box.onchange = refresh;
  dialog(tr("Export campaigns"), [h("p", { className: "soft" }, tr("Everything you tick goes into one file. It contains your GM notes, so do not give it to players.")),
    h("div", { className: "pick short" }, all.el, rows.map((r) => r.el))], tr("Export"), async () => {
    const ids = rows.filter((r) => r.box.checked).map((r) => r.c.id);
    h("a", { href: "/api/campaigns/export?ids=" + ids.join(), download: "" }).click();
  });
  refresh();
}

async function removeCampaignDialog(c) {
  const g = await api("GET", `/campaigns/${c.id}/graph`);
  dialog(tr("Delete the campaign {name}?", { name: c.name }), [
    h("p", {}, tr("This deletes everything in it, with all notes and pictures: {list}. It cannot be undone.", { list: listed([entries(g.entities.length), trn(g.folders.length, "{n} folder", "{n} folders"), relations(g.relations.length)]) })),
    h("p", { className: "soft" }, tr("Nothing changes in Foundry. If you might need it again, export it first.")),
    h("a", { className: "button save", href: `/api/campaigns/${c.id}/export`, download: "" }, h("i"), tr("Export first"))], tr("Delete campaign"), async () => {
    await api("DELETE", `/campaigns/${c.id}`);
    for (const key of Object.keys(localStorage)) if (key.startsWith(`view:${c.id}:`)) localStorage.removeItem(key);
    await loadCampaigns();
    await settingsDialog();
    toast(tr("{name} was deleted.", { name: c.name }));
    return KEEP_OPEN;
  });
}

const STATUS = { new: msg("new"), present: msg("in your campaign"), skipped: msg("left out before") };

/** Tick-list of everything found in Foundry. Folder boxes act on the entries currently shown. */
function chooseDialog(found, run) {
  const picked = new Set(found.entities.filter((e) => e.status !== "skipped").map((e) => e.id));
  const search = h("input", { type: "search", placeholder: tr("Search names") });
  search.setAttribute("aria-label", tr("Search names"));
  search.onkeydown = (ev) => { if (ev.key === "Enter") ev.preventDefault(); };
  const kind = h("select", {}, h("option", { value: "" }, tr("All categories")), Object.entries(GROUPS).map(([k, v]) => h("option", { value: k }, tr(v))));
  const status = h("select", {}, h("option", { value: "" }, tr("Any status")), Object.entries(STATUS).map(([k, v]) => h("option", { value: k }, tr("Only: {status}", { status: tr(v) }))));
  kind.setAttribute("aria-label", tr("Category"));
  status.setAttribute("aria-label", tr("Status"));
  const rows = [], groups = [];
  const tickbox = (label) => { const b = h("input", { type: "checkbox" }); b.setAttribute("aria-label", label); return b; };

  const leaf = (e) => {
    const box = tickbox(e.name), el = h("label", { className: "leaf " + e.kind }, box, h("span", { className: "dot" }), h("span", { className: "grow" }, e.name), h("small", {}, tr(STATUS[e.status])));
    box.onchange = () => { box.checked ? picked.add(e.id) : picked.delete(e.id); refresh(); };
    const row = { e, box, el, shown: true };
    rows.push(row);
    return row;
  };
  const group = (name, folder, entries, item) => {
    const inner = entries.filter((e) => e.folder === folder).map(leaf);
    const subs = found.folders.filter((f) => f.parent === folder && f.document_type === (item ? "Item" : "Actor")).map((f) => group(f.name, f.id, entries, item)).filter(Boolean);
    const all = [...inner, ...subs.flatMap((s) => s.all)];
    if (!all.length) return null;
    const box = tickbox(name), count = h("small", {});
    const el = h("details", { open: folder === null }, h("summary", {}, box, h("span", { className: "grow" }, name), count), subs.map((s) => s.el), inner.map((x) => x.el));
    box.onchange = () => { for (const x of all) if (x.shown) box.checked ? picked.add(x.e.id) : picked.delete(x.e.id); refresh(); };
    const node = { all, box, el, count };
    groups.push(node);
    return node;
  };
  // Entries whose folder is missing belong at the top.
  const known = new Set(found.folders.map((f) => f.id));
  const entries = found.entities.map((e) => ({ ...e, folder: known.has(e.folder) ? e.folder : null })).sort((a, b) => a.name.localeCompare(b.name));
  const tops = [group(tr("Characters"), null, entries.filter((e) => !e.item), false), group(tr("Items"), null, entries.filter((e) => e.item), true)].filter(Boolean);

  const none = h("p", { className: "soft" }, tr("Nothing matches your search."));
  const refresh = () => {
    for (const x of rows) x.box.checked = picked.has(x.e.id);
    for (const g of groups) {
      const seen = g.all.filter((x) => x.shown), on = seen.filter((x) => picked.has(x.e.id)).length;
      g.el.hidden = !seen.length;
      g.box.checked = on > 0 && on === seen.length;
      g.box.indeterminate = on > 0 && on < seen.length;
      g.count.textContent = tr("{n} of {total}", { n: on, total: seen.length });
    }
    none.hidden = rows.some((x) => x.shown);
    const go = $("#dialog button[type=submit]");
    if (go) {
      go.textContent = trn(picked.size, "Import {n} entry", "Import {n} entries");
      go.disabled = !picked.size;
    }
  };
  const filter = () => {
    const text = search.value.trim().toLowerCase();
    for (const x of rows) {
      x.shown = x.e.name.toLowerCase().includes(text) && (!kind.value || x.e.kind === kind.value) && (!status.value || x.e.status === status.value);
      x.el.hidden = !x.shown;
    }
    if (text) for (const g of groups) g.el.open = true;
    refresh();
  };
  search.oninput = kind.onchange = status.onchange = filter;
  const all = (on) => h("button", { type: "button", className: "quiet", onclick: () => { for (const x of rows) if (x.shown) on ? picked.add(x.e.id) : picked.delete(x.e.id); refresh(); } }, on ? tr("Tick all shown") : tr("Untick all shown"));
  dialog(tr("Choose what to import"), [
    h("p", { className: "soft" }, tr("Ticked entries are added, or updated if you already have them. Unticking an entry you already have only skips the update; it stays in your campaign.")),
    search, h("div", { className: "row pickbar" }, kind, status, all(true), all(false)),
    h("div", { className: "pick" }, tops.map((t) => t.el), none)], tr("Import"), () => run([...picked]), true);
  refresh();
}

function importDialog() {
  if (!campaign) return toast(tr("Create a campaign first."));
  const path = h("input", { value: localStorage.getItem("foundry") || "", placeholder: "/path/to/FoundryVTT" });
  const world = h("select");
  const [live, liveRow] = check(tr("Log in to a running Foundry server instead"), false);
  const url = h("input", { value: localStorage.getItem("foundry-url") || "", placeholder: "https://foundry.example.com" });
  const user = h("input", { autocomplete: "off" }), password = h("input", { type: "password", autocomplete: "off" });
  const query = () => (local ? "?path=" + encodeURIComponent(path.value.trim()) : "");
  const find = async () => {
    const found = await api("GET", "/foundry/worlds" + query());
    world.replaceChildren(...found.map((w) => h("option", { value: w.id }, `${w.title} (${w.system}, Foundry ${w.core_version})`)));
    if (local) localStorage.setItem("foundry", path.value.trim());
    if (!found.length) toast(tr("There are no worlds in that folder."));
  };
  const folderPart = h("div", {}, local && field(tr("Foundry data folder"), path), local && h("div", { className: "row" }, h("button", { type: "button", className: "quiet", onclick: act(find) }, tr("Find worlds"))), field(tr("World"), world));
  const livePart = h("div", { hidden: true }, h("p", { className: "soft" }, tr("This imports the world that is running now. Use a Gamemaster account to get everything. The password is not saved.")),
    local && field(tr("Address"), url), field(tr("Foundry user"), user), field(tr("Foundry password"), password));
  live.onchange = () => { folderPart.hidden = live.checked; livePart.hidden = !live.checked; };
  dialog(tr("Import from Foundry"), [
    h("p", { className: "soft" }, tr("Your Foundry data is only read, never changed. Importing again updates names and folders and keeps your notes and relations.")),
    !me.gm && h("p", {}, tr("Careful: the next list shows the names of everything in this Foundry world, including things players should not know.")),
    liveRow, folderPart, livePart], tr("Choose what to import"), async () => {
    let route = "import", source;
    if (live.checked) {
      if (local) localStorage.setItem("foundry-url", url.value.trim());
      route = "import-live";
      source = { url: local ? url.value.trim() : null, user: user.value, password: password.value };
    } else {
      if (!world.value) throw new Error(tr("Choose a world first."));
      source = { world: world.value, path: local ? path.value.trim() : null };
    }
    const target = campaign;
    chooseDialog(await api("POST", `/campaigns/${target}/${route}/preview`, source), async (only) => {
      const r = await api("POST", `/campaigns/${target}/${route}`, { ...source, only });
      await load(true);
      toast(tr("Imported: {list}.", { list: listed([entries(r.entities), trn(r.images, "{n} picture", "{n} pictures")]) }));
    });
    return KEEP_OPEN;
  });
  if (!local) act(find)();
}

async function loadCampaigns() {
  const list = await api("GET", "/campaigns");
  const saved = +localStorage.getItem("campaign");
  campaign = [campaign, saved].find((id) => list.some((c) => c.id === id)) ?? list[0]?.id;
  $("#campaign").replaceChildren(...list.map((c) => h("option", { value: c.id }, c.name)));
  $("#campaign").hidden = !list.length;
  if (campaign) $("#campaign").value = campaign;
  select(null);
  await load(true);
}

const graphPath = () => `/campaigns/${campaign}/graph` + (shared ? "?player=true" + (shared.character ? "&character=" + shared.character : "") : "");

let last = "";
async function load(refit) {
  if (campaign) {
    if (!shared) localStorage.setItem("campaign", campaign);
    graph = await api("GET", graphPath());
  } else graph = { categories: [], folders: [], entities: [], relations: [] };
  readMine();
  drawKinds();
  last = JSON.stringify(graph);
  drawMap(refit);
  if (selected) select(entity(selected) ? selected : null);
}

function setTheme(name) {
  document.documentElement.dataset.theme = name;
  $("#theme").setAttribute("aria-checked", name === "tavern");
  localStorage.setItem("theme", name);
  cy?.style(mapStyle());
}

async function start() {
  const state = await api("GET", "/state");
  ({ user: me, local, limited } = state);
  if (state.needs_setup) return setupGate();
  if (!me) return loginGate();
  if (me.must_change) return ownPasswordGate();
  if ((me.gm || me.admin) && !me.two_factor) return twoFactorGate();
  if (shared) {
    me = { ...me, gm: false, admin: false };
    campaign = shared.campaign;
    document.body.classList.add("shared");
  }
  $("#gate").hidden = true;
  $("#table").hidden = false;
  document.querySelectorAll(".gm").forEach((b) => (b.hidden = !me.gm || (local && b.classList.contains("hosted"))));
  // The admin keeps the import without the GM role.
  $("#import").hidden = !me.gm && !me.admin;
  marked.clear();
  $("#logout").hidden = local || !!shared;
  $("#settings").hidden = !!shared;
  document.body.classList.toggle("hosted-mode", !local);
  await document.fonts.load("700 15px Nunito");
  if (shared) {
    $("#campaign").hidden = true;
    await load(true);
    const name = shared.character && entity(shared.character)?.name;
    $("#who").textContent = name ? tr("How things stand for {name}", { name }) : tr("What the party knows");
    $("#who").hidden = false;
    document.title = `Cognicon: ${name || tr("the party")}`;
    return;
  }
  await loadCampaigns();
}

setTheme(localStorage.getItem("theme") || "tavern");
$("#theme").onclick = () => setTheme(document.documentElement.dataset.theme === "tavern" ? "parchment" : "tavern");
$("#search").oninput = applyFilter;
$("#connected").onchange = () => { applyFilter(); fit(); };
$("#campaign").onchange = act(async (e) => { campaign = +e.target.value; select(null); await load(true); });
$("#new-campaign").onclick = campaignDialog;
$("#settings").onclick = act(settingsDialog);
$("#player-view").onclick = () => playerViewDialog();
menuButton($("#add"), ({ left, top }, opener) => {
  if (!campaign) return toast(tr("Create a campaign first."));
  showMenu({ x: left, y: top - 8 }, [[tr("Asset…"), () => entityDialog()], [tr("Category…"), () => categoryDialog()]], { opener, above: true });
});
menuButton($("#hidden"), ({ left, bottom }, opener) => hiddenMenu({ x: left, y: bottom + 8 }, { opener }));
$("#reset").onclick = () => { mine.places = {}; saveMine(); drawMap(true); if (selected) select(selected); };
$("#import").onclick = importDialog;
$("#logout").onclick = act(async () => { await api("POST", "/logout", {}); location.reload(); });
$("#about").onclick = act(aboutDialog);
$("#fit").onclick = fit;
$("#arrange").onclick = act(async () => {
  const eles = cy.elements(":visible");
  eles.layout({ name: "cose", animate: false, nodeRepulsion: () => 90000, idealEdgeLength: () => 190, nodeOverlap: 30, padding: 70 }).run();
  // Leave room for the words on each line.
  const gaps = cy.edges(":visible").map((e) => Math.hypot(e.source().position("x") - e.target().position("x"), e.source().position("y") - e.target().position("y"))).sort((a, b) => a - b);
  const short = gaps[Math.floor(gaps.length / 10)];
  if (short && short < 260) cy.nodes(":visible").forEach((n) => { const { x, y } = n.position(); n.position({ x: x * 260 / short, y: y * 260 / short }); });
  // Keep an arranged selection clear of the entries that are filtered out.
  const rest = cy.nodes().filter((n) => !n.visible()).map((n) => n.position());
  if (rest.length) {
    const box = cy.nodes(":visible").boundingBox();
    const dx = Math.min(...rest.map((p) => p.x)) - 200 - box.x2, dy = Math.min(...rest.map((p) => p.y)) - box.y1;
    cy.nodes(":visible").forEach((n) => { const { x, y } = n.position(); n.position({ x: x + dx, y: y + dy }); });
  }
  fit();
  if (me.gm) for (const n of cy.nodes(":visible").toArray()) await savePlace(n);
  else rememberPlaces();
});
// Players see new reveals without reloading.
setInterval(async () => {
  if (!me || $("#dialog").open || document.hidden || holding || !$("#gate").hidden) return;
  if (me.gm) {
    if (!campaign || drag || marked.size > 1 || $("#menu").matches(":popover-open")) return;
    const asked = campaign, news = await api("GET", graphPath()).catch(() => null);
    if (news && !news.gm) return start().catch(() => {});
    if (news && asked === campaign && !$("#dialog").open && !holding && !drag && JSON.stringify([news.relations, news.notes]) !== JSON.stringify([graph.relations, graph.notes])) await load().catch(() => {});
    return;
  }
  if (!campaign) return start().catch(() => {});
  const next = await api("GET", graphPath()).catch(() => null);
  if (!next || holding || JSON.stringify(next) === last) return;
  if (!shared && next.gm) return start().catch(() => {});
  // The GM linked or unlinked a character, so the list of campaigns can differ too.
  if (JSON.stringify(next.own) !== JSON.stringify(graph.own)) return start().catch(() => {});
  load(ownCharacters().length > 0 && !Object.keys(mine.places).length);
}, shared ? 2000 : 8000);
// Another window, such as a player view, follows the chosen language.
addEventListener("storage", (ev) => { if (ev.key === "language") location.reload(); });

loadLanguage().then(() => {
  $("#legend").append(...Object.keys(FEELINGS).sort((a, b) => b - a).map((k) => { const i = h("i"); i.style.setProperty("--c", COLORS[k]); return h("li", {}, i, tr(FEELINGS[k])); }));
  return start();
}).catch((e) => toast(e.message));
