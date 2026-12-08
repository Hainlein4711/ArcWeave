# ArcWeave Studio — VPS Deployment Guide

`ArcWeave Studio` (`ui/`) ist eine reine Client-Side-Webanwendung (`Rust WASM + Three.js`). Alle Werkzeugbahn-Berechnungen, Profil-Importe (`.gcode` / `.gcode.3mf`) und Exporte laufen **100 % lokal im Browser** des Nutzers – auf der VPS muss kein Rust- oder Node-Server im Betrieb laufen.

---

## Option A — Mit Docker Compose (empfohlen)

1. Repository auf der VPS klonen und ins Verzeichnis wechseln:
   ```sh
   git clone https://github.com/Hainlein4711/ArcWeave.git
   cd ArcWeave/deploy/vps
   docker compose up -d --build
   ```
2. Der Container lauscht lokal auf `127.0.0.1:8080`.
3. Per **Caddy** oder **Nginx** per HTTPS nach außen durchreichen (siehe [`Caddyfile`](Caddyfile)):
   - Subdomain (z. B. `arcweave.deinedomain.de`) oder Unterpfad (`/arcweave/` — `ui/vite.config.ts` nutzt bereits `base: "./"`).

## Option B — Rein statische Dateien ohne Docker

1. Lokal oder auf einem Build-Host bauen:
   ```sh
   cargo run -p arcweave-xtask -- build-wasm
   cd ui && npm ci && npm run build
   ```
2. Den fertigen Ordner `ui/dist/` auf die VPS kopieren (z. B. `/var/www/arcweave/`) und mit [`nginx.conf`](nginx.conf) ausliefern (wichtig: `application/wasm` MIME-Type für `.wasm`).

---

## „Weiteres Projekt“-Hinweis (z. B. Rasur App) aktivieren

Sobald dein anderes Projekt (z. B. die Rasur App) seine endgültige URL hat:

1. Öffne [`ui/src/projects.ts`](../../ui/src/projects.ts).
2. Entkommentiere den Eintrag unter `RELATED_PROJECTS` und trage Titel, Kurzbeschreibung und URL ein:
   ```ts
   {
     title: "Rasur App",
     subtitle: "Mein weiteres Projekt auf dieser VPS",
     url: "https://rasur.deinedomain.de",
     badge: "Weiteres Projekt",
   },
   ```
3. Neu bauen bzw. `docker compose up -d --build` ausführen.
