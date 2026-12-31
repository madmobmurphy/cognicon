# Cognicon

A map of who your players, NPCs, enemies and important items are, and how each one sees the others.

On the GM's map, a pale ring or a dashed line means it is hidden from players. Enemies have a double ring, items a rounded square.

## Player view

**Player view** opens a separate window (a tab in the hosted version) for the whole party or one player character. The server only sends it what is revealed, so it is safe to share on screen. A character's own entry is always shown there, their relations only when revealed. Revealing a relation also reveals both entries; hiding an entry later hides its relations again.

**Show to players…**, in an entry's details or right-click menu, also for several entries at once, sets who sees it: everyone or only certain characters. The view of the whole party only shows what everyone may see. **Also show it before there is a relation** puts an entry in a character's view without any relation. What it feels about that character then stays back until the player has decided how their character feels about it, and is only shown if that relation is switched on for players.

Players decide how their own characters see everyone they can see, and whether other players may know. The GM always sees it, marked as chosen by the player. In the hosted version this needs a linked character; in the desktop app, use the player view of a character. A player's choice replaces what the GM had set; a hidden setting is kept in the GM notes. Players can also delete how their own characters see someone and are then undecided again. If that relation has GM notes, it stays for the GM, hidden from players.

In the hosted version players can write **notes** on everything they can see. A private note is only for them and the GM; a public one also shows everyone else who can see the entry, with the name of its author. Only the author can change a note, and the GM can delete it. Campaign files include notes, but only with the author's name, as accounts stay on their server.

Players can drag things around to read crowded lines, and right-click (or hold a finger on) an entry to hide it on their own map. **Hidden** brings entries back and **Reset layout** returns to the GM's arrangement. This is remembered in that browser only and never changes the GM's map or anyone else's.

## Folders and categories

The switch beside a folder takes it and its subfolders off the GM's map. It does not change what players see. Changing an entry's category, for example from enemy to NPC, is kept when Foundry is imported again.

**Add new +** adds an asset or your own category, such as gods or factions, with its own colour. Right-click a category above the list to rename, recolour or delete it; its entries then go back to what they were before. Players only see categories used by something you revealed.

Drag entries and folders in the list to arrange them: onto a folder to put them inside, between others to change the order, or onto the line below the list to take them out. Ctrl or Shift and click picks several entries. The Folder box in an entry's details does the same without dragging. Your arrangement is kept when Foundry is imported again.

Right-click a folder or entry to delete it, hide an entry on your own map, create a folder or sort by name. Deleting a folder also deletes its subfolders, entries and their relations.

A folder you rename keeps your name when Foundry is imported again.

## Languages

**Settings** holds the language: English, German, Dutch, French, Spanish, Italian, Swedish, Danish, Norwegian, Finnish, Russian, Ukrainian, Chinese or Japanese. In the hosted version players have it too, and it is also on the login page. It starts in the language of the system or browser. Names and texts you enter yourself, licence texts and the server log are not translated.

Translations are in `crates/server/web/lang`. `cargo test` fails if a text is missing in any of them.

## Campaign files

The green + creates a campaign. **Settings** renames and deletes campaigns, and exports one, several or all campaigns to one `.cognicon` file, with pictures and GM notes, so do not hand it to players. Importing always adds new campaigns. The desktop app saves exports in your Downloads folder.

When a new version has to change how older data is stored, it first saves a copy beside it, such as `campaigns-before-0.7.sqlite`.

## Desktop

Packages are in `target/release/bundle` after:

    cd crates/desktop && NO_STRIP=1 npx @tauri-apps/cli@2 build

Windows, macOS and Linux packages are also built by `.github/workflows/build.yml` when the project is pushed to GitHub. The packages are not code-signed, so Windows and macOS will warn on first start.

## Hosted

    docker compose up -d --build
    docker compose logs relations      # shows the setup code on first start

Open `https://<server>:8443`, enter the setup code and scan the QR code with an authenticator app. 

**Accounts.** The first account is the admin and starts as GM. The admin adds players under Settings, Player accounts, with a temporary password, and can reset passwords, switch off two-factor login for a lost phone, or delete accounts there. Players choose their own password at the first login. Everyone can change their password and use two-factor login under Settings, My account; GM and admin accounts require it.

**Handing over the GM role.** In the same list the admin can make other players GM, also several at once. A new GM sees and edits everything and can import from Foundry, but only the admin manages accounts; other GMs can only link characters there. The role counts once the new GM has two-factor login. The admin can give up their own GM role and then sees only what players see, while keeping accounts and the Foundry import. Its list shows the names of everything in the Foundry world. The admin can take the role back at any time.

**Link characters**, in the same list, limits a player to their own characters: they see those, their revealed relations and whoever is at the other end, and only campaigns they have a character in. A player can have several, such as a second form. Without a link they see everything you revealed. If their characters are deleted they see nothing until you link another. Links belong to the server and are not part of campaign files.

| Setting | Meaning |
|---|---|
| `HOSTNAMES` | Names in the self-made certificate. Set before the first start. |
| `TLS_CERT`, `TLS_KEY` | Your own certificate, which avoids the browser warning |
| `FOUNDRY_DATA` | Foundry data folder inside the container, mounted read-only |
| `FOUNDRY_URL` | Address for the login import |
| `SOURCE_URL` | Where users can get the source code, shown under About. Defaults to this project's GitHub page. The AGPL requires this if you host a changed version for others. |
| `ALLOW_CLASSICAL_TLS=1` | Also accept browsers without post-quantum support |

Publish port 8443 directly. Behind a reverse proxy, the proxy decides the encryption towards the browser, and login throttling sees every visitor as one address.

Back up the `data` volume. It holds the campaigns, accounts and images.

## Foundry import

- **Folder:** lists every world and reads a copy of its database (Foundry v11 or newer). Foundry may keep running, but the last few changes can be missing.
- **Login:** reads the world that is running now. Use a Gamemaster account.

Importing again adds new entries and updates names, folders, alignment and pictures. Your categories, notes, positions, visibility and relations are kept.
After picking a world you tick what to import. Entries you delete in Cognicon or leave unticked are remembered and start unticked next time.
Entries deleted in Foundry stay on the map. Foundry's built-in icons are only available through the login import.

## Security

- TLS 1.3 with the X25519MLKEM768 hybrid key exchange. Certificates still use classical signatures, as browsers do not accept post-quantum ones yet.
- Passwords are stored only as salted Argon2id hashes and session tokens only as SHA-256 hashes. Two-factor login is required for GMs and the admin and optional for players. Logins are throttled.
- The keys for two-factor login are stored readable, because the server needs them to check codes. Protect the `data` volume and its backups.
- The server removes hidden entries, hidden relations, GM notes, folders and alignment before anything is sent to a player.
- Data on disk is not encrypted. Use disk encryption on the server if you need that.

## Tests

    cargo test
    node tools/mock-foundry/index.mjs                                # in a second terminal
    cargo test -p cognicon-server --test live -- --ignored

Set `FOUNDRY_TEST_URL`, `FOUNDRY_TEST_USER` and `FOUNDRY_TEST_PASSWORD` to run the last one against a real server.

## Licence

Cognicon was created by Ultima Nobis. Copyright (C) 2027 Ultima Nobis.
Open source under the GNU Affero General Public License, version 3 or later. See `LICENSE`.

After changing dependencies, run `python3 tools/licenses.py` to refresh the notices shown in the app.
