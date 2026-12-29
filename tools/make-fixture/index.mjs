// Writes a Foundry v13-style world with the same LevelDB library Foundry uses.
import { ClassicLevel } from "classic-level";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
const root = new URL("../../crates/core/tests/fixtures/foundry/", import.meta.url).pathname;
rmSync(root, { recursive: true, force: true });
const world = root + "Data/worlds/emberfall/";
mkdirSync(world + "data", { recursive: true });
mkdirSync(world + "art", { recursive: true });
writeFileSync(root + "secret.txt", "must not be readable");
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
for (const f of ["voss portrait.png", "voss-token.png"]) writeFileSync(world + "art/" + f, png);
writeFileSync(world + "world.json", JSON.stringify({ id: "emberfall", title: "Shadows over Emberfall", system: "dnd5e", coreVersion: "13.351" }));
const id = (s) => s.padEnd(16, "0");
async function db(name, rows, compact) {
  const d = new ClassicLevel(world + "data/" + name, { keyEncoding: "utf8", valueEncoding: "json" });
  await d.open();
  await d.batch(rows.map(([key, value]) => ({ type: "put", key, value })));
  if (compact) await d.compactRange("!", "~");
  await d.close();
}
const F = (i, name, type, folder = null) => [`!folders!${id(i)}`, { _id: id(i), name, type, folder, sorting: "a", sort: 0 }];
const A = (i, name, type, disposition, folder, extra = {}) => [`!actors!${id(i)}`, {
  _id: id(i), name, type, folder, img: "icons/svg/mystery-man.svg", items: [],
  prototypeToken: { disposition, texture: { src: "icons/svg/mystery-man.svg" } },
  system: { details: { alignment: "" } }, ...extra }];
await db("folders", [F("fTown", "Townsfolk", "Actor"), F("fGuild", "Thieves Guild", "Actor", id("fTown")), F("fRelic", "Relics", "Item")], false);
await db("actors", [
  A("aMira", "Mira", "character", 1, null, { items: [id("iDagger")] }),
  [`!actors.items!${id("aMira")}.${id("iDagger")}`, { _id: id("iDagger"), name: "Mira's Dagger", type: "weapon" }],
  A("aVoss", "Voss", "npc", 0, id("fGuild"), {
    img: "worlds/emberfall/art/voss%20portrait.png",
    prototypeToken: { disposition: 0, texture: { src: "worlds/emberfall/art/voss-token.png" } },
    system: { details: { alignment: "Lawful Evil" } } }),
  A("aGob", "Goblin Boss", "npc", -1, null),
  ...Array.from({ length: 500 }, (_, n) => A("v" + String(n).padStart(3, "0"), "Villager " + n, "npc", 0, id("fTown"), { bio: "A quiet villager. ".repeat(40) })),
], true);
await db("items", [[`!items!${id("iCrown")}`, { _id: id("iCrown"), name: "Crown of Ash", type: "equipment", folder: id("fRelic"), img: "icons/svg/item-bag.svg", system: {} }]], false);
console.log("fixture written");
