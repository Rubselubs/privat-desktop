# Artex (tidligere Privat Desktop)

En liten app som starter med Windows og legger paneler oppå skjermen, også over
spill i **fullskjerm (borderless/vindusmodus)**. Panelene er **musikk** og
**AI-chat**. I tillegg kan den vise **animert bakgrunn** (video, GIF eller bilde)
bak skrivebordsikonene, omtrent som Lively Wallpaper.

**Ferdig installer:** `PrivatDesktop_0.14.14_x64-setup.exe` ligger ved siden av denne
filen. Den er ikke signert, så Windows SmartScreen spør først: trykk
**Mer info** og så **Kjør likevel**. Da trenger du ikke verktøyene under.

**Utseende:** standard er et rødt HUD-tema (mørke glasspaneler, røde lyskanter,
Bahnschrift-skrift). I chatten kan du bytte til mørk lilla, svart eller lys under ⚙ > Utseende.

## Hva musikkpanelet kan

- Spill/pause, forrige, neste, volum, tittel, artist og albumbilde.
- **Automatisk**: styrer det samme som medietastene på tastaturet. Det betyr
  YouTube i Chrome/Edge/Firefox, YouTube Music Desktop, Spotify osv.
- **YouTube Music Desktop (YTMD)**: kan kobles direkte til appens API.
- Volum: for nettleseren endres bare volumet til nettleseren (som i Windows sin
  volummikser), så spillet ditt blir ikke påvirket. Etiketten ved siden av
  volumet viser hva som styres: `App`, `YTMD` eller `PC` (hele PC-en).
- Scroll med musehjulet over panelet for å endre volum.
- Innstillinger (⚙): synlighet 10–100 %, alltid øverst, størrelse, auto-skjul,
  start med Windows. Alt lagres automatisk.
- **Ctrl + Alt + M** viser og skjuler panelet, også midt i et spill.
- Ikonet nede ved klokka: venstreklikk viser/skjuler panelet, høyreklikk gir meny
  (Vis/skjul musikk, Vis/skjul AI-chat, Bakgrunner, Neste bakgrunn,
  Pause/fortsett bakgrunn, Animert bakgrunn på, Start med Windows, Avslutt).

## Hva AI-chatten kan

- Eget vindu som du kan flytte og endre størrelse på uavhengig av musikkpanelet.
- **Ctrl + Alt + C** viser og skjuler chatten, også midt i et spill.
- Snakk med **Groq** (veldig rask) eller **Google Gemini**. Begge er gratis med en egen nøkkel (se punkt 6).
  Claude-abonnementet ditt bruker du i Claude.ai-vinduet (Ctrl + Alt + A).
- **Nettsøk (0.7.4):** AI-en søker alltid på nettet før den svarer, og viser **Kilder** under svaret
  (klikk for å åpne i nettleseren). Groq bruker innebygd nettsøk i gpt-oss-modellene (bare de vises i lista).
  Gemini prøver Google-søk, men det er ofte ikke med i gratisnivået; da svarer den uten nettet og sier fra.
  Gratisgrenser hos Groq (gpt-oss): ca. 30 spørsmål i minuttet og 1000 per dag, men nettsøk bruker mye tekst,
  så du kan treffe minuttgrensen (8000 tokens) ved mange raske spørsmål. Da står det under svaret, og du venter et minutt.
- **Tale (0.7.3):** trykk 🎤 ved meldingsfeltet, eller **hold inne Ctrl + Alt + V** (også i spill) og slipp
  når du er ferdig. Teksten sendes med en gang (kan slås av under ⚙). Bruker den gratis Groq-nøkkelen
  (Whisper) og forstår både norsk og engelsk. `Esc` avbryter opptaket.
- Svaret dukker opp mens det skrives (streaming). **Stopp**-knappen eller `Esc` avbryter.
- **Faner**: flere samtaler samtidig, hver med sin egen AI og modell.
  `Ctrl + T` ny fane, `Ctrl + W` lukk, `Ctrl + Tab` neste. Dobbeltklikk på en fane for å gi den nytt navn.
- Alle samtaler lagres på PC-en din og er der neste gang du starter.
- Innstillinger (⚙): synlighet 10–100 %, skriftstørrelse, størrelse, alltid øverst,
  tema (rød HUD som standard, mørk lilla, svart, lys), auto-skjul, fast instruks til AI-en, hvor mye Claude skal tenke.
- Kodeblokker får en **Kopier**-knapp, og hvert svar kan kopieres.

## Nytt i 0.4: Jarvis-bakgrunn og app-dokk

- **Jarvis rød** (innebygd bakgrunn): et rødt, animert HUD med reaktor-ringer, radar, klokke og dato.
  Laget fra bunnen av i appen (ingen filer trengs). Velg den i *Bakgrunner* under kategorien **Innebygd**.
  Den tegner maks 30 bilder i sekundet og fryser når et spill er i fullskjerm, akkurat som videoene.
- **Jarvis-ramme rundt din egen bakgrunn**: velger du en video eller et bilde, vises den i en boks i
  midten, tilpasset automatisk, med rød glød og HUD rundt. Under *Innstillinger* → **Rammestørrelse**
  bestemmer du hvor mye plass rammen tar (0 % = bakgrunnen over hele skjermen). Slå av med
  **Jarvis-ramme rundt bakgrunnen**.
- **Dokken erstatter oppgavelinja** (0.7):
  - **Start-knapp** til venstre (åpner Start med søk; høyreklikk = søk direkte).
  - Appene som er **festet på Windows-oppgavelinja** hentes inn. Åpne programmer som ikke er festet,
    vises til høyre for en strek med prikk under (høyreklikk → *Fest til dokken*).
  - **Klikk** starter appen, eller henter vinduet fram hvis den er åpen (prikk under).
  - Ikonene **forstørres** litt ved hover. Dokken vokser med antall apper (opptil ca. 2/3 av skjermen),
    så krymper ikonene litt, og så kan du **rulle sidelengs** med musehjulet.
  - **Dra** for å flytte, **høyreklikk** for flere valg, **+** eller slipp en snarvei for å legge til.
  - Høyre del: **Musikk**, **AI-chat**, **Claude.ai**, **lyd** (rull for volum, klikk = demp,
    høyreklikk = Windows hurtiginnstillinger), **klokke og dato** (klikk = varsler/kalender) og **⚙**.
  - **^ (skjulte ikoner)** ved siden av lyden viser systemstatusfeltet, der programmer som er minimert
    dit ligger (f.eks. Black Desert). Klikk ikonet ditt der som vanlig. (0.7.2)
  - Hvert **Brave-vindu og hver Brave-app (PWA)**, f.eks. YouTube Music, vises som egen app, slik som
    på Windows-oppgavelinja. Store-apper kommer også med. (0.7.2)
  - **Windows-oppgavelinja skjules** helt, og dokken holder av plassen nederst, så maksimerte vinduer
    stopper over dokken. Kan slås av under ⚙ → *Skjul Windows-oppgavelinja*.
  - ⚙ har også *Bakgrunner*, *Røde vinduskanter*, *Skjul ikonene på skrivebordet* og *Avslutt*.
  - Dokken skjules mens et spill er i fullskjerm.
  - Når du avslutter, kommer oppgavelinja tilbake. **Krasjer appen** og linja er borte: start appen igjen,
    eller trykk Ctrl+Shift+Esc → Kjør ny oppgave → skriv `explorer`.
- **Røde vinduskanter** (Windows 11): andre programmer (Brave, Discord …) får rød kant i Jarvis-stil,
  klar rød på vinduet du bruker og mørkere rød på de andre. Spill i fullskjerm/borderless og Black Desert
  røres aldri. Av/på i tray-menyen eller under ⚙ i dokken. Vanlige farger kommer tilbake når du slår det av.
- **Ollama raskere** (0.6): qwen3 og lignende modeller hopper nå over den lange «tenke»-fasen.
  Vil du at den skal tenke (bedre på vanskelige spørsmål), slå på *La modellen tenke først* under ⚙ i chatten.
  Tankene vises da dempet over svaret. Tips for RTX 5080 (16 GB): `ollama pull qwen3:14b`.
- **Claude.ai-vindu** (0.6): ditt eget Claude-abonnement i et lite vindu som ligger øverst, litt som AI-chatten.
  Åpne med **Ctrl + Alt + A**, knappen ✳ i dokken eller ikonet ved klokka. Logg inn én gang (enklest med
  *Fortsett med e-post*); innloggingen huskes. Lukk med X, så skjules vinduet bare. Appen leser ikke innloggingen din.
- **Hold inne Ctrl = klikk gjennom** (0.6): mens du holder Ctrl, går musklikk rett gjennom musikk, AI-chat,
  Claude-vinduet og dokken til det som ligger under (f.eks. spillet). Panelene blir svakere så du ser det.
- **Pause**: standard er nå bare når et spill/program er i **fullskjerm** (ikke når f.eks. Discord er maksimert),
  og bare på skjermen der programmet er.

## Nytt i 0.14.14

- Dokken skriver en linje i loggen for hvert klikk (for å finne ut hvorfor Steam/Discord
  ikke minimeres). Ingen andre endringer.

## Nytt i 0.14.13

- **Minimer ved klikk virker nå også for Discord og Steam** (i dokken og boblen).
  Discord-snarveien starter Update.exe, og Steam-vinduene tilhører steamwebhelper.exe,
  så dokken kjente ikke igjen det aktive vinduet før.

## Nytt i 0.14.12

- **Klikk i dokken som på oppgavelinja:** er appen allerede fremst, minimeres den.
  Klikk igjen for å hente den fram. Gjelder også åpne apper til høyre i dokken og boblen.

## Nytt i 0.14.11

- **Steam fra dokken igjen:** er Steam helt lukket, startes den som før (steam.exe).
  Kjører den i bakgrunnen, vises hovedvinduet og hentes fram foran andre vinduer.

## Nytt i 0.14.10

- **Steam i dokken:** et åpent Steam-vindu hentes nå fram (vinduene til Steam hører til
  steamwebhelper.exe, så dokken kjente dem ikke igjen før). Steam vises også som åpen.

## Nytt i 0.14.9

- **Dokken:** åpne programmer bytter ikke lenger plass når du klikker på dem.
  Henting av vinduer virker oftere (Windows nektet av og til), og Steam åpnes alltid
  (via steam://open/main i stedet for å starte steam.exe på nytt).

## Nytt i 0.14.7

- **Mindre arbeid i bakgrunnen:** dokken slutter å spørre etter åpne apper, volum og
  språk mens den er skjult (f.eks. i spill), og oppdaterer med en gang den vises igjen.
  Musikkpanelet tegner ikke tidslinja når det er skjult. Lydanalysen hoppes over mens
  bakgrunnen står på pause, og fargesjekken hvert 4. sekund gjøres bare for video.

## Nytt i 0.14.5

- **Minne:** alle vinduene deler nå én renderer-prosess. Bilder og levende bakgrunner
  holdes i skjermstørrelse, ikke i full filstørrelse (et 8K-bilde tok før 130 MB).
  Skjulte paneler og bakgrunn på pause ber WebView2 om å frigjøre minne.
- **Tips:** 4K-videoer bruker mest minne (videodekoding). En 1440p- eller 1080p-video ser
  nesten lik ut som bakgrunn og bruker langt mindre.

## Nytt i 0.14.1

- **Mindre minne og færre prosesser:** alle vinduene deler nå én innebygd nettleser
  i stedet for tre (Claude-panelet har fortsatt sin egen). Musikk-, system-, bakgrunns-
  og Claude-panelet lukkes helt når de har vært skjult i 5 minutter. Lyddata til
  bakgrunnen stopper mens bakgrunnen står på pause (f.eks. når du spiller).

## Nytt i 0.13.11

- **Apper som ikke startet fra boblen/dokken** (Discord, Brave, Medal): virker ikke den
  lagrede stien, startes appen via Start-menyen/nyeste versjon i stedet, og stien repareres ved oppstart.

## Nytt i 0.13.10

- **Ikoner for Discord, Brave, Medal o.l.:** finner ikonet via det åpne vinduet,
  nyeste versjonsmappe (Discord/Medal) eller Start-menyen når den lagrede stien ikke gir noe.

## Nytt i 0.13.9

- **Tale og Jarvis med bare Gemini-nøkkel:** har du ingen Groq-nøkkel, bruker
  mikrofonknappen og Jarvis Gemini i stedet. Groq brukes fortsatt når den finnes (raskere).
- **App-ikoner i boblen/dokken:** ikoner som er funnet én gang lagres, så de ikke
  forsvinner etter omstart. Brave-apper festet fra åpne vinduer finner nå ikonet sitt.

## Nytt i 0.13.8

- **Claude-vinduet (og de andre panelene):** ligger det bak andre vinduer, henter
  dokk-knappen/hurtigtasten det fram i stedet for å skjule det. Trykk igjen for å skjule.
  "Alltid øverst" settes på nytt hver gang det vises.

## Nytt i 0.13.7

- **Flere skjermer / stor TV:** bakgrunnen ble koblet på igjen hvert 3. sekund når
  du har mer enn én skjerm (det så ut som glitching). Fikset. Jarvis-bakgrunnen tegnes
  maks 2560 piksler bredt på 4K, så den går jevnere.
- **TV som går i dvale:** når en skjerm forsvinner, venter appen 20 sekunder før den
  flytter noe. Da slutter løkka der TV-en våkner igjen fordi appen flytter seg.

## Nytt i 0.13.6

- **Fikset krasjet ved oppstart** (Jarvis-tilstanden ble brukt før den fantes).

## Nytt i 0.13.5

- **Sikker modus:** hvis appen ikke fikk lastet vinduene sine forrige gang, starter
  den neste gang uten GPU (og uten boble, Jarvis og skjermsparer). Hvis det heller
  ikke går, hoppes også bakgrunnen over. Start appen på nytt én–to ganger hvis den krasjer.
- **Bakgrunnen kommer tilbake** av seg selv når du bytter Windows-bakgrunn
  (f.eks. til ensfarget svart) eller Explorer starter på nytt.

## Nytt i 0.13.4

- Fikset krasj ved oppstart i 0.13.2/0.13.3 (boblen delte nettleser-mappe med bakgrunnen).
- **Sikker modus:** krasjer appen ved oppstart, starter den neste gang uten boble, Jarvis-stemme, skjermsparer og
  lydvisualisering, til neste versjon kommer. Da kan den alltid oppdatere seg selv.

## Nytt i 0.13.3

- Brave-apper (YouTube Music, Google Dokumenter …) viser sitt eget ikon i boblen og dokken, ikke Brave-ikonet.
  Appen leter nå i alle Brave/Chrome/Edge-profiler, og bruker også ikonet nettleseren lagde til snarveien.

## Nytt i 0.13.2

- **Boblen:** fikset at app-ikonene kunne bli grå og ikke klikkbare (Windows trodde boblen var dekket til og
  stoppet den). Snarveier som pekte til gamle stier (f.eks. etter ny Windows) finnes igjen automatisk, også i dokken.
  Apper som ikke finnes lenger vises grå med stiplet kant: høyreklikk → *Fjern fra boblen*.

## Nytt i 0.13.1: Låseskjerm i Jarvis-stil og alltid autostart

- **Låseskjermen** viser bakgrunnen du har nå, med Jarvis-hjørner, linjer og reaktor-ringer i din Jarvis-farge
  (Jarvis-scenen vises som den er). Den oppdateres når bakgrunnen eller fargen bytter.
- **PIN-/innloggingsskjermen** bruker det samme bildet bak PIN-feltet (Windows gjør det uskarpt). Selve PIN-feltet,
  klokka og knappene kan ikke endres av apper. Står låseskjermen på *Windows Spotlight*, tar appen over med bildet.
- Av/på: ⚙ i dokken → *Låseskjerm i Jarvis-stil*.
- **Start med Windows** slås nå alltid på når appen installeres eller oppdateres (også hvis den var slått av i
  Oppgavebehandling → Oppstartsapper).

## Nytt i 0.12.3

- Har du Jarvis-temaet for **Steam** (Millennium), følger Steam nå Jarvis-fargen med en gang du bytter den
  (også «Følg bakgrunnen»). Det samme gjelder Jarvis-temaet for **Discord** (Vencord eller BetterDiscord).
  Uten temaene skjer ingenting.

## Nytt i 0.12.2: Systemstatusfeltet (^) som på oppgavelinja

- **^** i dokken åpner en liten boks med **ikonene** til programmene ved klokka (Black Desert, Discord, Steam …),
  akkurat som «Vis skjulte ikoner» på oppgavelinja.
- **Klikk** et ikon = åpne programmet. **Høyreklikk** = programmets egen meny (f.eks. *Avslutt*/*Quit*).
- Slik virker det: appen viser Windows-oppgavelinja et øyeblikk og klikker på det ekte ikonet for deg,
  så alt oppfører seg som før. Linja forsvinner igjen etterpå (blir stående mens menyen er åpen).
- Ikonene er bildene Windows selv lagrer av tray-ikonene. Mangler et bilde, vises programmets eget ikon.

## Nytt i 0.12.1

- **Originale app-ikoner:** nettleser-apper (f.eks. Google Dokumenter sitt blå ark og YouTube Music) vises nå med
  appens eget ikon i full oppløsning (hentet fra Brave/Chrome/Edge), både i boblen og i dokken. Andre programmer
  bruker ikonet sitt fra Windows som før.

## Nytt i 0.12.0: Såpeboble med apper på skrivebordet

- En liten, roterende **såpeboble** til venstre på skrivebordet. Den ligger bare på skrivebordet:
  alle åpne vinduer og spill dekker den.
- **Hold musa over boblen**, så vokser en loddrett linje ut nedover med appene dine. Klikk for å starte.
- Første gang hentes nettleser-appene dine automatisk (f.eks. **YouTube Music** og **Google Dokumenter**
  installert som apper i Brave). Mangler noen: installer siden som app i Brave
  (meny → *Lagre og del* → *Installer side som app*), og høyreklikk boblen → *Legg til app …*.
- **Legg til flere:** høyreklikk en app i dokken → *Legg i boblen på skrivebordet*, slipp en snarvei på boblen,
  eller høyreklikk boblen → *Legg til app …*. Høyreklikk en app i boblen for å flytte eller fjerne den.
- **Av/på:** ⚙ i dokken → *Boble med apper på skrivebordet*.

## Nytt i 0.11.0: Lag bakgrunner med Gemini («✦ Lag ny»)

Åpne **Bakgrunner** (Ctrl + Alt + B) → fanen **✦ Lag ny**. Fire steg, ingenting lagres før du sier ifra:

1. **Bilde:** skriv hva du vil ha. Gemini lager bildet, og du ser det med en gang. Skriv en ny melding
   for å endre det («gjør himmelen lilla», «fjern båten»). Alle versjoner ligger i stripa under bildet;
   klikk en eldre for å gå tilbake og endre derfra. Eller start med et bilde du har (✦ på et bilde i biblioteket).
2. **4K:** skalerer opp til 3840 px bredde på ditt eget skjermkort med Real-ESRGAN (gratis). Første gang
   lastes verktøyet ned (45 MB).
3. **Animer:** velg en effekt (vann, foss, skyer/røyk, vind, lys som pulserer) og mal over de delene som
   skal bevege seg. Resten står stille. Valgfritt: partikler (støv, snø, regn, gnister) og rolig kamerabevegelse.
4. **Lagre:** navn og kategori, og eventuelt bruk som bakgrunn med en gang. Bildet lagres som vanlig JPG,
   animasjonen som en liten `.live.json` ved siden av (vises som «LEVENDE» i biblioteket).

**Pris:** Gemini sine bildemodeller er ikke gratis i API-et. Du må slå på fakturering for Gemini-nøkkelen
(aistudio.google.com). Hvert bilde eller endring koster ca. 5 cent (ca. 50 øre). 4K og animasjon er gratis.

## Nytt i 0.10.1

- **«Følg bakgrunnen» i takt:** Jarvis-fargen finnes i det nye bildet idet det er lastet, rett før det tones inn,
  og fargen glir over på samme tid som bildet (under 1 sekund). Før kunne det ta opptil 4 sekunder.

## Nytt i 0.10.0: «Artex»-stemmekommandoer (tidligere «Jarvis»; begge vekkeordene virker)

- Si **«Jarvis»** og hva du vil, gjerne i samme slengen:
  «Jarvis, åpne Arena Breakout», «Jarvis, jeg vil se på CaseOh», «Jarvis, neste sang»,
  «Jarvis, søk etter patch notes for Tarkov», «Jarvis, hvor mye er klokka i Tokyo?».
  Du kan også si «Jarvis», vente til feltet **Lytter …** dukker opp øverst på skjermen, og så si kommandoen.
- Jarvis kan: starte **Steam-spill** (finner alle installerte spill selv), programmer i **Start-menyen** og i **dokken**,
  åpne en **YouTube-kanal** eller et YouTube-søk, åpne **nettsider**, **Google-søk**, styre **musikken**
  (spill/pause, neste, forrige) og sende spørsmål til **AI-chatten**.
- **Personvern:** ordet «Jarvis» høres **lokalt** av Windows sin egen talegjenkjenning. Ingenting sendes
  før du har sagt «Jarvis». Da sendes bare den korte kommandoen til Groq (samme gratis nøkkel som chatten).
  Mikrofonen holdes i et kort minne på ca. 12 sekunder i RAM, aldri på disk, så kommandoen etter «Jarvis» kommer med.
  Windows viser mikrofon-ikonet ved klokka så lenge Jarvis er på.
- **Discord** virker som før: Windows deler mikrofonen. Bruker du headset, hører ikke Jarvis det vennene dine sier.
- **Av/på:** ⚙ i dokken → *«Jarvis»-stemmekommandoer*, eller ⚙ i AI-chatten.
- **Krever** engelsk talegjenkjenning i Windows (følger med de fleste PC-er). Mangler den, sier feltet fra:
  Innstillinger → Tid og språk → Språk og område → legg til *English (United States)* med *Talegjenkjenning*.

## Nytt i 0.9.5: Jarvis-farge som følger bakgrunnen

- **⚙ i dokken → Jarvis-farge → Følg bakgrunnen** (eller avkrysningen i panelenes ⚙).
- Appen finner fargen som dekker mest av bakgrunnen din (bilde eller video), og hele Jarvis
  glir mykt over til den. Når bakgrunnen byttes, følger fargen etter.
- Grå/svart-hvite bakgrunner beholder fargen du hadde. Velger du en fast farge, slås «Følg bakgrunnen» av.
- Fargebytter skjer nå med en myk overgang, uten at bakgrunnen lastes på nytt.

## Nytt i 0.9.4

- **Hopp i sangen:** dra (eller klikk) i tidslinja i musikkpanelet. Tiden vises mens du holder musa over.
- Bølgelinja i bakgrunnen er roligere (følger bass/mellomtone/diskant i myke bølger),
  og stolpene til høyre spretter mer i takt med musikken.

## Nytt i 0.9.3: Bakgrunnen danser til musikken

- Bølgelinja og stolpene nederst i Jarvis-bakgrunnen følger nå lyden fra PC-en din
  (det som spilles i høyttalerne/headsettet: musikk, YouTube, spill …).
- Når det er stille, blir de rolige og lave igjen.
- Appen hører bare på lyden som går ut. Den bruker aldri mikrofonen og lagrer ingenting.
- Bytter du til headset eller andre høyttalere, følger den med etter noen sekunder.

## Nytt i 0.9.2: Oppgavelinja helt borte

- **^ i dokken** viser nå ikonene fra systemstatusfeltet (f.eks. Black Desert, Discord, Steam) i dokkens egen meny.
  Klikk = samme som å klikke på ikonet. Trenger du høyreklikk-menyen til et ikon, velg
  *Vis Windows sitt felt* nederst i menyen.
  Ser du ikke et ikon? Gå til Windows-innstillinger → Personalisering → Oppgavelinje →
  *Andre ikoner i systemstatusfeltet* og slå det på.
- **Språk** (NOR/ENG) står ved klokka. Klikk for å bytte (samme som Win + mellomrom).
- Windows-oppgavelinja holdes skjult hele tiden (sjekkes to ganger i sekundet).

## Nytt i 0.9.1: Automatiske oppdateringer

- Appen sjekker selv etter nye versjoner (ved oppstart og hvert 30. minutt) på
  github.com/Rubselubs/privat-desktop (grenen «updates»). Ny versjon lastes ned, installeres stille,
  og appen starter på nytt av seg selv. Du trenger ikke laste ned zip-filer lenger.
- Oppdateringene er signert, så appen godtar bare versjoner laget for dette prosjektet.
- Loggen (`%APPDATA%\com.privatdesktop.app\privat-desktop.log`) viser «Oppdatering: …» hvis noe går galt.

## Nytt i 0.9: Velg Jarvis-farge

- Bytt fargen på hele Jarvis-utseendet: dokken, alle panelene, chatten, systemmåleren,
  den animerte bakgrunnen og kantene på vinduene.
- **⚙ i dokken → Jarvis-farge**: Rød, Oransje, Gull, Grønn, Cyan, Blå, Lilla, Rosa eller Sølv.
- Eller **⚙ i et panel** (musikk, chat, system) → *Jarvis-farge*: samme farger, pluss en fargevelger for helt egen farge.
- Fargen huskes og gjelder alt med en gang.

## Nytt i 0.8: Systemmåler

- Lite panel i rød Jarvis-stil med **CPU**, **GPU** (bruk, temperatur og watt), **VRAM** og **RAM**,
  med en liten graf for det siste minuttet. Oppdateres hvert sekund.
- Åpne med **Ctrl + Alt + S**, knappen med pulslinje i dokken, eller tray-menyen.
- Samme innstillinger som de andre panelene (⚙): synlighet, alltid øverst, auto-skjul. Hold **Ctrl** for å klikke gjennom.
- Tallene kommer fra Windows og NVIDIA-driveren (samme som Oppgavebehandling), aldri fra spill.
  CPU-temperatur er ikke med, fordi Windows bare gir den med administrator-rettigheter.

## Hva den animerte bakgrunnen kan

- Ligger **bak skrivebordsikonene**, akkurat som en vanlig bakgrunn. Ikonene virker som før.
- Viser **MP4, WebM, GIF og bilder** (JPG, PNG, WebP, BMP, AVIF).
- **Bibliotek**: alt i `C:\Users\<deg>\Documents\Egen desktop app\WallpaperLibrary` (eller mappene du velger) dukker opp av seg selv.
  **Undermapper blir kategorier**, f.eks. `Dokumenter\Egen desktop app\WallpaperLibrary\Natur`. Nye filer kommer med innen 20 sekunder.
- **Bakgrunner-vinduet** (ikonet ved klokka → *Bakgrunner*, eller **Ctrl + Alt + B**):
  miniatyrbilder, kategorier, søk, ★ favoritter, og videoen spilles av når du holder musa over et kort.
  Klikk på et kort for å bruke det.
- **Innstillinger** (fanen *Innstillinger* i Bakgrunner-vinduet):
  - **Spill av animasjon** av/på. Av = bare første bilde av videoen/GIF-en vises, som et vanlig stillbilde.
  - **Tilpasning**: fyll skjermen, tilpass (svarte kanter), strekk eller midtstill.
  - **Hastighet** for video (0,25× til 2×) og **myk overgang** når den bytter.
  - **Lyd**: dempet som standard. Skrur du på lyd, spilles den bare på hovedskjermen.
  - **Pause for å spare grafikkort** når et spill/program er i fullskjerm (også borderless, f.eks. Black Desert),
    (standard), når noe er maksimert, eller når hvilket som helst program er i bruk. Kan gjelde alle skjermer eller bare den skjermen spillet er på.
  - **Pause på batteri / strømsparing** (for bærbar PC).
  - **Automatisk bytte** hvert X minutt, tilfeldig eller i rekkefølge, fra hele biblioteket, bare favoritter eller én kategori.
  - **Flere skjermer**: samme bakgrunn på alle, ulik på hver skjerm, eller bare hovedskjermen.
  - **Flere mapper**: legg til så mange bibliotek-mapper du vil.
- Når den er pauset, tas et stillbilde av det som vises, og videoen **lastes helt ut**. Da bruker den nesten
  ikke grafikkortet. Den fortsetter der den slapp når du er tilbake på skrivebordet.
- Når du avslutter appen, kommer den vanlige Windows-bakgrunnen din tilbake.

> Om spill: appen ser bare på størrelsen og tittelen på vinduer (det samme oppgavelinja ser) for å vite
> når den skal pause. Den rører ikke spillet.

> **Om AI-chatten (0.7.3):** chatten bruker bare **Groq** og **Gemini**, som er gratis.
> Claude, ChatGPT og Ollama er fjernet fra chatten (betalte API-er eller for tregt).
> Claude-abonnementet ditt bruker du i **Claude.ai-vinduet** (Ctrl + Alt + A).

> Om spill: appen ser bare på størrelsen og tittelen på vinduer (det samme oppgavelinja ser) for å vite
> når den skal pause. Den rører ikke spillet.

> **Om Claude:** Claude-appen på PC-en (Claude Desktop) har ikke noe API som andre
> programmer kan bruke. Derfor bruker chatten **Claude API** i stedet. Det er samme
> Claude, men du trenger en egen API-nøkkel og betaler per bruk (se punkt 6).
> Det samme gjelder ChatGPT: ChatGPT Plus-abonnementet virker ikke her, du trenger
> en API-nøkkel fra OpenAI. Ollama er gratis og trenger ingen nøkkel.

> Om spill: panelene er helt vanlige vinduer. Det leser ikke spillets minne og
> legger ikke noe inn i spillet. Det vises over spill som kjører i
> **Borderless / Windowed fullscreen**. I ekte "exclusive fullscreen" kan ikke
> noe vindu vises over spillet, så velg borderless i spillets grafikkinnstillinger.

---

## 1. Installer verktøyene (bare én gang)

Åpne **PowerShell** (trykk Windows-tasten, skriv `powershell`, trykk Enter) og
kjør disse tre linjene én om gangen. Trykk `Y` / godkjenn hvis du blir spurt.

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install OpenJS.NodeJS.LTS
```

- Den første er Microsoft sine C++-byggeverktøy (Rust trenger dem). Den tar en stund.
- Den andre er **Rust** (backend-språket).
- Den tredje er **Node.js** (brukes til å starte og bygge appen).

**Lukk PowerShell og åpne den på nytt** etterpå, så Windows finner de nye programmene.
Sjekk at alt virker:

```powershell
rustc --version
node --version
```

Begge skal skrive ut et versjonsnummer. (WebView2 følger allerede med Windows 11.)

## 2. Hent prosjektet

Pakk ut `privat-desktop.zip` et sted, for eksempel `C:\Prosjekter\privat-desktop`.
Gå dit i PowerShell:

```powershell
cd C:\Prosjekter\privat-desktop
npm install
```

## 3. Kjør appen mens du tester

```powershell
npm run dev
```

Første gang tar dette **flere minutter** (Rust bygger alt fra bunnen av). Senere
går det mye raskere. Musikkpanelet dukker opp midt på skjermen og et ikon kommer
nede ved klokka. Trykk **Ctrl + Alt + C** for å åpne AI-chatten. Stopp med `Ctrl + C` i PowerShell.

Endrer du noe i `src`-mappa (HTML/CSS/JS), trykk `Ctrl + R` i panelet for å laste
på nytt. Endrer du noe i `src-tauri` (Rust), starter `npm run dev` appen på nytt selv.

## 4. Lag en ferdig app (installer)

(Den ferdige installeren ble bygd på Linux med MinGW: `rustup target add
x86_64-pc-windows-gnu`, pakken `mingw-w64` og `nsis`, så
`npx tauri build --target x86_64-pc-windows-gnu`. På Windows holder det med kommandoen under.)

```powershell
npm run build
```

Installeren havner her:

```
src-tauri\target\release\bundle\nsis\Privat Desktop_0.3.3_x64-setup.exe
```

Dobbeltklikk den for å installere. Appen slår på **Start når Windows starter**
selv første gang. Du kan slå det av i ⚙ eller i menyen på tray-ikonet.

## 5. Koble til YouTube Music Desktop (valgfritt)

Uten dette virker YTMD likevel via **Automatisk** (som medietastene). Med
tilkobling får du volumkontroll rett i YTMD.

1. Åpne YouTube Music Desktop → **Settings → Integrations**.
2. Slå på **Companion server** og **Enable companion authorization**.
3. I musikkpanelet: trykk ⚙ → **Koble til** under YouTube Music Desktop.
4. Et vindu dukker opp i YTMD med en kode. Sjekk at den er lik koden i panelet
   og trykk **Allow** innen 30 sekunder.
5. Det står **Tilkoblet ✓**. Ferdig. "Enable companion authorization" kan slås av
   igjen etterpå om du vil.

## 6. Sett opp AI-chatten

Trykk **Ctrl + Alt + C**, så ⚙ øverst i chatten. Begge er gratis; du trenger bare én.

**Groq (standard, raskest)**
1. Gå til **console.groq.com** og logg inn (f.eks. med Google). Ikke noe kort trengs.
2. Velg **API Keys** → **Create API Key**, og kopier nøkkelen (starter med `gsk_`).
3. Lim den inn under **Groq** i chatten og trykk **Lagre**. Det står **Lagret ✓**.
   Standardmodell: `openai/gpt-oss-120b` (smart og rask, søker på nettet). `openai/gpt-oss-20b` er enda raskere.

**Gemini (Google)**
1. Gå til **aistudio.google.com** og logg inn med Google-kontoen.
2. Trykk **Get API key** → **Create API key**, og kopier nøkkelen (starter med `AIza`).
3. Lim den inn under **Gemini** og trykk **Lagre**.
   Standardmodell: `gemini-3.5-flash-lite` (rask, romslig gratisnivå). `gemini-3.8-flash` er smartere,
   men gratisnivået har bare rundt 20 spørsmål per dag.

Velg AI og modell i de to listene øverst i hver fane. Trykk ↻ for å hente
alle modellene nøkkelen din har tilgang til. Gratisnivåene har tak per minutt og per dag;
får du «For mange forespørsler», vent litt eller bytt til den andre.

**Hvor ligger nøklene?** I Windows sin **Legitimasjonsbehandling** (Credential Manager),
kryptert for din Windows-bruker, ikke i noen vanlig fil. Du ser dem under
*Kontrollpanel → Legitimasjonsbehandling → Windows-legitimasjon* som `privat-desktop`.
Nøkkelen sendes aldri inn i chatvinduet, bare direkte fra appen til Groq/Gemini.

## 7. Sett opp animert bakgrunn

1. Trykk **Ctrl + Alt + B** (eller høyreklikk ikonet ved klokka → **Bakgrunner**).
2. Finnes ikke `Documents\Egen desktop app\WallpaperLibrary` ennå, trykk **Lag mappa**. Da lages den med kategoriene
   `Natur`, `Anime`, `Spill` og `Rolig`. (Har du ikke D:-disk, velg en annen mappe under
   **Innstillinger → Bibliotek-mapper → Legg til mappe**, og fjern D:-mappa.)
3. Legg videoer, GIF-er og bilder i undermappene. Lag gjerne flere undermapper, hver blir en kategori.
4. Klikk på en bakgrunn for å bruke den. Trykk ☆ for å gjøre den til favoritt.
5. Under **Innstillinger** kan du slå av animasjon, slå på automatisk bytte osv. Alt lagres med en gang.

**Hvor finner jeg animerte bakgrunner?** Videoer i **MP4** eller **WebM** virker best. Gratis kilder er
f.eks. **pexels.com/videos** og **pixabay.com/videos** (søk "loop" eller "background").
Bruk filer i samme oppløsning som skjermen din (f.eks. 2560×1440) for best kvalitet uten å bruke ekstra grafikkort.

## 8. Jarvis-skjermsparer

Går du fra PC-en, starter skjermspareren etter 2 minutter (standard) og blar gjennom
bildene, de levende bildene og videoene i bakgrunnsbiblioteket, med klokke og Jarvis-HUD
i Jarvis-fargen. Rør musa, trykk en tast eller bruk håndkontrollen, så forsvinner den.

* Innstillinger: dokkens ⚙ → **Skjermsparer** (på/av, «Starter etter», «Slå av skjermen etter», «Vis nå»).
* Den starter ikke når et spill/program er i fullskjerm, når en video spilles (noe holder skjermen på), eller når PC-en er låst.
* «Slå av skjermen etter» er Windows sin egen innstilling. Første gang løftes den til 20 min hvis den var kortere enn skjermsparer-tida.
* Windows sin egen skjermsparer slås av mens denne er på (og på igjen hvis du slår denne av).
* Starter den ikke? Se `privat-desktop.log` (linjer med «skjermsparer: venter: …» sier hvorfor).

## Hvis noe ikke virker

**Loggfil:** appen skriver hva den gjør, og eventuelle krasj eller heng, til
`%APPDATA%\com.privatdesktop.app\privat-desktop.log`. Lim inn den stien i adresselinja i Utforsker
for å finne den, og send fila hvis noe er galt.

| Problem | Løsning |
| --- | --- |
| `npm` eller `cargo` finnes ikke | Lukk og åpne PowerShell på nytt etter installasjon. |
| Feil om `link.exe` eller MSVC | C++-byggeverktøyene mangler. Kjør den første `winget`-linja igjen. |
| "Ingenting spilles" selv om YouTube spiller | Trykk ⚙ og velg nettleseren i **Musikkilde** i stedet for Automatisk. |
| Panelet vises ikke over spillet | Sett spillet til **Borderless / Windowed fullscreen**. |
| Ctrl+Alt+M virker ikke | Et annet program bruker kanskje samme hurtigtast. |
| YTMD: "tillater ikke nye tilkoblinger" | Slå på *Enable companion authorization* i YTMD. |
| Chat: "API-nøkkelen ble ikke godtatt" | Lag en ny nøkkel og lim den inn under ⚙ → API-nøkler. |
| Chat: "tom for kreditt" / 429 | Legg inn kreditt under Billing på platform.claude.com eller platform.openai.com. |
| Chat: "Fant ikke modellen" | Trykk ↻ ved modell-lista og velg en annen modell. |
| Chat: Groq svarer 413 (payload too large) | Fikset i 0.8.1: bare de siste meldingene sendes, og appen prøver automatisk igjen med kortere samtale eller uten nettsøk. Kommer det fortsatt, start en ny fane (Ctrl + T). |
| Chat: «For mange forespørsler» (429) | Gratisnivået er brukt opp for nå. Vent litt, velg en annen modell, eller bytt mellom Groq og Gemini. |
| Ctrl+Alt+C virker ikke | Et annet program bruker kanskje samme hurtigtast. |
| Bakgrunn: ingenting vises, eller den legger seg OVER ikonene | Høyreklikk ikonet ved klokka → slå *Animert bakgrunn på* av og på igjen. Hjelper ikke det, si fra hvilken Windows-versjon du har (Innstillinger → System → Om). |
| Bakgrunn: "Kan ikke spille av …" | Filen er i et format som ikke støttes (f.eks. MKV eller HEVC/H.265). Gjør den om til MP4 (H.264) eller WebM, f.eks. med HandBrake. |
| Bakgrunn: står "Pauset" hele tiden | Se hva som står etter "Pauset:" øverst i Bakgrunner-vinduet. Det er navnet på programmet som dekker skjermen. Velg en annen innstilling under *Pause når*. |
| Bakgrunn: biblioteket er tomt | Sjekk at mappa under *Bibliotek-mapper* finnes og har filer med riktig filtype, og trykk *Skann på nytt*. |
| Gammel bakgrunn henger igjen etter at appen er lukket | Høyreklikk skrivebordet → Tilpass → velg bakgrunnen din på nytt. |

Innstillingene ligger i `%APPDATA%\com.privatdesktop.app\settings.json`.
Slett fila for å starte med standardinnstillinger. Chat-samtalene ligger i
`chat_history.json` i samme mappe (eller bruk ⚙ → **Slett alle** i chatten).
Miniatyrbildene i bakgrunnsbiblioteket ligger i `%LOCALAPPDATA%\com.privatdesktop.app\thumbs`
og kan slettes trygt (de lages på nytt).

---

## Hvordan prosjektet er bygd opp

```
privat-desktop/
├─ src/                      ← det du ser (HTML, CSS, JavaScript)
│  ├─ shared/                ← felles for alle paneler: topplinje, ⚙, ✕, synlighet, auto-skjul
│  ├─ music/                 ← musikkpanelet
│  ├─ chat/                  ← AI-chatten (faner, meldinger, innstillinger)
│  ├─ dock/                  ← app-dokken nederst (med musikk/AI-knapper)
│  └─ wallpaper/
│     ├─ wallpaper.html/js   ← selve bakgrunnen (ett vindu per skjerm, bak ikonene)
│     ├─ builtin/jarvis.js   ← den innebygde Jarvis-bakgrunnen og rammen (canvas)
│     └─ library.html/js     ← Bakgrunner-vinduet (bibliotek og innstillinger)
└─ src-tauri/                ← Rust-backend
   ├─ tauri.conf.json        ← app-navn, ikon, installer
   ├─ capabilities/          ← hva panelene har lov til
   └─ src/
      ├─ lib.rs              ← starter alt: tray, hurtigtaster, paneler
      ├─ settings.rs         ← lagring i settings.json (ett oppsett per panel)
      ├─ panels.rs           ← lager/viser/skjuler panelvinduer (liste over paneler)
      ├─ tray.rs             ← ikonet ved klokka og menyen
      └─ modules/
         ├─ music/
         │  ├─ smtc.rs       ← Windows medie-kontroller (som medietastene)
         │  ├─ volume.rs     ← volum per app via Windows sin volummikser
         │  └─ ytmd.rs       ← YouTube Music Desktop sitt API
         └─ chat/
            ├─ providers.rs  ← snakker med Groq og Gemini (streaming)
            ├─ keys.rs       ← API-nøkler i Windows Legitimasjonsbehandling
            └─ history.rs    ← lagrer samtalene
         └─ wallpaper/
            ├─ mod.rs        ← bytte, automatisk bytte, pause, innstillinger
            ├─ library.rs    ← leter etter bakgrunner i mappene (undermapper = kategorier)
            └─ desktop.rs    ← Windows: legger vinduet bak ikonene, finner skjermer, fullskjerm og batteri
         └─ dock/
            ├─ mod.rs        ← dokk-vinduet, apper, innstillinger
            └─ win.rs        ← Windows: app-ikoner, start/fokus apper, oppgavelinja, fullskjerm
         └─ borders/mod.rs   ← røde vinduskanter på andre programmer (Windows 11)
```

**Nytt panel senere**: legg det til i `PANELS` i `panels.rs`,
lag en HTML-fil i `src/` som bruker `shared/panel.js`, og legg et menyvalg i
`tray.rs`. AI-chatten er laget akkurat slik, så den kan brukes som eksempel. Da får det automatisk egen synlighet, størrelse, alltid øverst,
auto-skjul og lagring.
