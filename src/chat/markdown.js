// Liten og trygg Markdown-visning for svarene.
// All tekst escapes først, så AI-en kan aldri legge inn egen HTML/JavaScript.
// Støtter: kodeblokker ```, `kode`, **fet**, *kursiv*, overskrifter, lister,
// sitater og lenker (åpnes ikke i appen, vises bare som tekst med adresse).

const Markdown = (() => {
  const esc = (s) =>
    s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

  function inline(s) {
    // s er allerede escapet
    const codes = [];
    s = s.replace(/`([^`\n]+)`/g, (_, c) => {
      codes.push(c);
      return `\u0000${codes.length - 1}\u0000`;
    });
    s = s
      .replace(/\*\*([^*\n]+)\*\*/g, "<b>$1</b>")
      .replace(/(^|[^*\w])\*([^*\n]+)\*(?!\w)/g, "$1<i>$2</i>")
      .replace(/~~([^~\n]+)~~/g, "<s>$1</s>")
      .replace(/\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g, '<span class="link" title="$2">$1</span>');
    return s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`);
  }

  function render(src) {
    const out = [];
    const lines = esc(src || "").split("\n");
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];

      // Kodeblokk
      const fence = line.match(/^\s*```\s*([\w+#.-]*)/);
      if (fence) {
        const lang = fence[1] || "";
        const code = [];
        i++;
        while (i < lines.length && !/^\s*```/.test(lines[i])) code.push(lines[i++]);
        i++; // hopp over avsluttende ```
        out.push(
          `<div class="codeblock"><div class="code-head"><span>${lang}</span><button class="copy-code" title="Kopier">Kopier</button></div><pre><code>${code.join("\n")}</code></pre></div>`
        );
        continue;
      }

      // Overskrift
      const h = line.match(/^(#{1,4})\s+(.*)$/);
      if (h) {
        out.push(`<div class="h h${h[1].length}">${inline(h[2])}</div>`);
        i++;
        continue;
      }

      // Lister
      if (/^\s*([-*+]|\d+[.)])\s+/.test(line)) {
        const ordered = /^\s*\d+[.)]\s+/.test(line);
        const items = [];
        while (i < lines.length && /^\s*([-*+]|\d+[.)])\s+/.test(lines[i])) {
          items.push(`<li>${inline(lines[i].replace(/^\s*([-*+]|\d+[.)])\s+/, ""))}</li>`);
          i++;
        }
        out.push(ordered ? `<ol>${items.join("")}</ol>` : `<ul>${items.join("")}</ul>`);
        continue;
      }

      // Sitat
      if (/^&gt;\s?/.test(line)) {
        const q = [];
        while (i < lines.length && /^&gt;\s?/.test(lines[i])) q.push(inline(lines[i++].replace(/^&gt;\s?/, "")));
        out.push(`<blockquote>${q.join("<br>")}</blockquote>`);
        continue;
      }

      // Tom linje
      if (!line.trim()) {
        i++;
        continue;
      }

      // Vanlig avsnitt
      const p = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !/^\s*```/.test(lines[i]) &&
        !/^#{1,4}\s/.test(lines[i]) &&
        !/^\s*([-*+]|\d+[.)])\s+/.test(lines[i]) &&
        !/^&gt;/.test(lines[i])
      ) {
        p.push(inline(lines[i++]));
      }
      out.push(`<p>${p.join("<br>")}</p>`);
    }
    return out.join("");
  }

  return { render, escape: esc };
})();

window.Markdown = Markdown;
