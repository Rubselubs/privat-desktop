// Bossportretter (spillets egne ikoner, fra Black Desert-wikien). Lastes av WebView2
// og ligger i nettleserens hurtigbuffer etterpå. Mangler et bilde, vises bokstaver.
const W = "https://static.wikia.nocookie.net/blackdesert/images/";
const BOSS_IMG = {
  Garmoth: W + "6/67/Ic_05154.png/revision/latest/scale-to-width-down/96",
  Kzarka: W + "4/47/Ic_04082.png/revision/latest/scale-to-width-down/96",
  Karanda: W + "2/2d/%C3%8Dndice.jpg/revision/latest/scale-to-width-down/96",
  Muraka: W + "b/bc/Ic_05057.png/revision/latest/scale-to-width-down/96",
  Quint: W + "f/fc/Ic_05056.png/revision/latest/scale-to-width-down/96",
  Nouver: W + "8/86/Ic_04920.png/revision/latest/scale-to-width-down/96",
  Sangoon: W + "2/2b/Ic_011768.png/revision/latest/scale-to-width-down/96",
  "Golden Pig King": W + "8/8c/Ic_011763.png/revision/latest/scale-to-width-down/96",
};

// Fyller `el` med ett portrett per boss (to overlappende ved doble spawns).
function bossSigil(el, names) {
  el.innerHTML = "";
  el.classList.toggle("duo", names.length > 1);
  for (const n of names.slice(0, 2)) {
    const d = document.createElement("span");
    d.className = "face";
    const txt = n.replace(/[^A-Za-z]/g, "").slice(0, 2).toUpperCase();
    if (BOSS_IMG[n]) {
      const img = document.createElement("img");
      img.src = BOSS_IMG[n];
      img.alt = "";
      img.referrerPolicy = "no-referrer";
      img.onerror = () => { img.remove(); d.textContent = txt; };
      d.append(img);
    } else d.textContent = txt;
    el.append(d);
  }
}
