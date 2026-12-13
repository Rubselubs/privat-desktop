// Systemmåleren: spør Rust om CPU, GPU og RAM én gang i sekundet.

const $ = (id) => document.getElementById(id);
const GB = 1024 ** 3;
const hist = { cpu: [], gpu: [] };

function bar(id, pct, hot = 85) {
  $(id + "Bar").style.width = Math.max(0, Math.min(100, pct)) + "%";
  $("m-" + id).classList.toggle("hot", pct >= hot);
}

function spark(id, v) {
  const h = hist[id];
  h.push(v);
  if (h.length > 60) h.shift();
  const pts = h.map((x, i) => `${(i + 60 - h.length).toFixed(0)},${(20 - (x / 100) * 19).toFixed(1)}`).join(" ");
  $(id + "Spark").setAttribute("points", pts);
}

const gb = (b) => (b / GB).toFixed(1);

async function tick() {
  let s;
  try {
    s = await invoke("sysmon_read");
  } catch {
    return;
  }
  last = s;
  bubble();
  if (s.cpu != null) {
    $("cpuVal").textContent = Math.round(s.cpu) + " %";
    bar("cpu", s.cpu);
    spark("cpu", s.cpu);
  }
  const temp = s.cpu_temp != null ? Math.round(s.cpu_temp) + " °C" : "temp n/a";
  $("cpuSub").textContent = (s.cpu_cores ? `${s.cpu_cores} threads · ` : "") + temp;
  $("cpuSub").title = s.cpu_temp != null ? "CPU temperature from HWiNFO" : "CPU temperature needs HWiNFO running (see the CPU-temp installer)";
  $("m-cpu").classList.toggle("hot", (s.cpu ?? 0) >= 90 || (s.cpu_temp ?? 0) >= 85);

  const hasGpu = s.gpu != null;
  $("m-gpu").classList.toggle("off", !hasGpu);
  $("m-vram").classList.toggle("off", s.vram_total == null);
  $("noGpu").classList.toggle("hidden", hasGpu);
  if (hasGpu) {
    $("gpuVal").textContent = s.gpu + " %";
    bar("gpu", s.gpu);
    spark("gpu", s.gpu);
    const parts = [];
    if (s.gpu_temp != null) parts.push(s.gpu_temp + " °C");
    if (s.gpu_watt != null) parts.push(Math.round(s.gpu_watt) + " W");
    $("gpuSub").textContent = parts.join(" · ");
    $("gpuSub").title = s.gpu_name || "";
    $("m-gpu").classList.toggle("hot", s.gpu >= 85 || (s.gpu_temp ?? 0) >= 80);
  }
  if (s.vram_total) {
    const p = (100 * s.vram_used) / s.vram_total;
    $("vramVal").textContent = Math.round(p) + " %";
    $("vramSub").textContent = `${gb(s.vram_used)} / ${gb(s.vram_total)} GB`;
    bar("vram", p, 90);
  }
  if (s.ram_total) {
    const p = (100 * s.ram_used) / s.ram_total;
    $("ramVal").textContent = Math.round(p) + " %";
    $("ramSub").textContent = `${gb(s.ram_used)} / ${gb(s.ram_total)} GB`;
    bar("ram", p, 90);
  }
}

let panel = null;
let last = null;
const SHOW = [["cpu_temp", "CPU temperature"], ["gpu_temp", "GPU temperature"], ["cpu", "CPU load"], ["gpu", "GPU load"], ["ram", "RAM use"], ["icon", "Just the icon"]];
function bubble() {
  if (!panel || !last) return;
  const s = last;
  const k = panel.bubbleShow();
  const v = {
    cpu_temp: s.cpu_temp != null ? [Math.round(s.cpu_temp) + "°", "CPU"] : ["n/a", "CPU °C"],
    gpu_temp: s.gpu_temp != null ? [Math.round(s.gpu_temp) + "°", "GPU"] : ["n/a", "GPU °C"],
    cpu: s.cpu != null ? [Math.round(s.cpu) + "%", "CPU"] : null,
    gpu: s.gpu != null ? [Math.round(s.gpu) + "%", "GPU"] : null,
    ram: s.ram_total ? [Math.round((100 * s.ram_used) / s.ram_total) + "%", "RAM"] : null,
  }[k];
  panel.setBubble(v ? `${v[0]}<small>${v[1]}</small>` : null);
}

(async () => {
  panel = await Panel.init("sysmon", {
    title: "System",
    bubble: { defaultMode: "click", show: { options: SHOW, default: "cpu_temp" }, onShowChange: bubble },
  });
  tick();
  setInterval(tick, 1000);
})();
