# Jarvis-tema for Steam

Gir Steam-appen samme røde Jarvis-HUD som Privat Desktop, og følger Jarvis-fargen du velger i appen.

- Bruker **Millennium** (gratis, uoffisielt tillegg for Steam) for å laste temaet.
- Grunnlaget er **SpaceTheme** (MIT-lisens, av SpaceEnergy). Skriptet henter siste versjon, og legger Jarvis-laget oppå.
- Rører ikke spillene, så ingen fare for VAC-ban. En Steam-oppdatering kan av og til ødelegge utseendet til Millennium/SpaceTheme er oppdatert; kjør skriptet på nytt da.

## Installer
Høyreklikk `Installer-Steam-Jarvis.ps1` → *Kjør med PowerShell*.

## Filer
- `jarvis/accent.css` – fargene. Skrives av skriptet og av Privat Desktop når Jarvis-fargen endres. `jarvis.js` henter den hvert 3. sekund, så Steam bytter farge uten omstart.
- `jarvis/jarvis.css` – rullefelt, fokus, knappekanter (alle Steam-vinduer).
- `jarvis/hud.css` – HUD-ramme, hjørner og myke røde gradienter (hovedvinduet).
- `jarvis/webkit.css` – butikk/fellesskap: SpaceTheme + Jarvis-fargene.

Temaet ligger i `Steam\millennium\themes\Jarvis`. Tilbake til vanlig Steam: Steam → Millennium → Themes → Default.
