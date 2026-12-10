# Jarvis-tema for Discord

Gir Discord samme røde Jarvis-HUD som Privat Desktop: HUD-hjørner på panelene og rundt vinduet, myke røde gradienter, røde knapper og lenker. Følger Jarvis-fargen du velger i appen.

- Bruker **Vencord** (gratis tillegg for Discord) for å laste temaet. Har du **BetterDiscord** fra før, legger skriptet temaet der i stedet. Du kan bare ha ett av dem.
- Grunnlaget er **midnight** (MIT-lisens, av refact0r). Det hentes på nytt hver gang Discord starter, så det holder seg oppdatert når Discord endrer seg.
- Uoffisielt: Discord sine vilkår tillater ikke endrede klienter. Temaet er bare utseende (ingen automatisering). Utestengelse for tema er svært sjelden, men risikoen finnes.

## Installer
Høyreklikk `Installer-Discord-Jarvis.ps1` → *Kjør med PowerShell*. Discord lukkes og startes igjen av seg selv.

Vil du heller bruke BetterDiscord: installer det fra betterdiscord.app, og kjør skriptet etterpå (eller med `-BetterDiscord`).

## Filer
- `Jarvis.theme.css` – temaet (samme fil virker i både Vencord og BetterDiscord). Linjene `--jh` og `--js` øverst er Jarvis-fargen; Privat Desktop skriver over dem når du bytter farge, og Discord laster temaet på nytt av seg selv.

Temaet ligger i `%APPDATA%\Vencord\themes` (eller `%APPDATA%\BetterDiscord\themes`).
Forsvinner det etter en Discord-oppdatering: kjør skriptet på nytt.

## Discord henger på «Starter...»
Dobbeltklikk `Reparer-Discord.bat`. Den tar ut Vencord og tømmer cache. Hjelper ikke det (eller du kjører den igjen innen 30 min), installerer den Discord helt på nytt. Til slutt legges Jarvis-temaet inn igjen, og henger Discord da, tas Vencord ut så du har vanlig Discord. Kan kjøres på nytt så ofte du vil.
Tilbake til vanlig Discord: Innstillinger → Vencord → Themes → skru av Jarvis.
