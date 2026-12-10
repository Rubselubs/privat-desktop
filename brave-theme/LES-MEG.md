# Jarvis-tema for Brave, YouTube Music og Google Docs

Gir Brave, YouTube Music og Google Docs samme røde Jarvis-HUD som Privat Desktop, og følger Jarvis-fargen du velger i appen.

- **Tema**: farger på faner, adressefelt og verktøylinje i Brave (vanlig nettlesertema).
- **Stil**: en liten utvidelse som gir YouTube Music og rammen rundt Google Docs Jarvis-utseende. Gjelder også app-vinduene (PWA) for YT Music og Docs, og tittellinja deres blir mørk rød.
- Selve dokumentsiden i Docs er som før (hvit side, vanlig tekst). Menyer og dialoger i Docs er også som før.
- YouTube Music bygger på **Catppuccin for YouTube Music** (MIT-lisens), med Jarvis-farger og HUD-linjer oppå.
- Bare utseende. Utvidelsen leser ingenting fra sidene og sender ingenting noe sted.

## Installer
Høyreklikk `Installer-Brave-Jarvis.ps1` → *Kjør med PowerShell*. Filene legges i `%LOCALAPPDATA%\PrivatDesktop\Brave-Jarvis`.

Brave lar ikke skript legge inn utvidelser selv, så du gjør to klikk i `brave://extensions` (skriptet åpner siden og viser stegene):
1. Skru på *Utviklermodus* oppe til høyre.
2. *Last inn upakket* → velg mappa `Tema`. Gjenta for mappa `Stil`.

## Farger
- Privat Desktop skriver `Stil\accent.json` når Jarvis-fargen endres. YT Music og Docs bytter farge innen 3 sekunder.
- Fanefargene (`Tema\manifest.json`) skrives også, men Brave bruker dem først neste gang Brave startes.

## Tilbake til vanlig
`brave://extensions` → fjern begge Jarvis-utvidelsene. Brave → Innstillinger → Utseende → *Tilbakestill til standard* for temaet.
