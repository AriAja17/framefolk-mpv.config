import { invoke } from "@tauri-apps/api/core";
import idStrings from "../locales/id.json";
import enStrings from "../locales/en.json";
import "./styles.css";

type Lang = "id" | "en";

const strings: Record<Lang, Record<string, string>> = {
  id: idStrings as Record<string, string>,
  en: enStrings as Record<string, string>,
};

let lang: Lang = "id";
let step = 0;
let hw: any = null;
let config: any = null;
let message = "";
let messageError = false;
let busy = false;

const answers: any = {
  screen: "sdr",
  audio_device: "headphones",
  subtitle_language: "eng,ind",
  priority: "quality",
  subtitle_file: null,
  make_default: false,
};

const app = document.getElementById("app")!;

function t(key: string): string {
  return strings[lang][key] ?? key;
}

function esc(value: unknown): string {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function topbar(): string {
  return `
    <div class="topbar">
      <div>
        <div class="brand">Framefolk</div>
        <div class="subbrand">${esc(t("app.description"))}</div>
      </div>
      <div class="lang">
        <button data-lang="id" class="${lang === "id" ? "active" : ""}">ID</button>
        <button data-lang="en" class="${lang === "en" ? "active" : ""}">EN</button>
      </div>
    </div>`;
}

function steps(): string {
  return `<div class="steps">${[0, 1, 2, 3].map((i) => `<div class="step-dot ${i <= step ? "done" : ""}"></div>`).join("")}</div>`;
}

function messageBlock(): string {
  if (!message) return "";
  return `<div class="message ${messageError ? "error" : ""}">${esc(message)}</div>`;
}

function detectionSummary(): string {
  if (!hw) return "";
  const screen = hw.display?.hdr_capable ? "HDR" : "SDR";
  return `
    <div class="summary">
      <strong>${esc(lang === "id" ? "Hasil deteksi" : "What we found")}</strong><br />
      ${esc(lang === "id" ? "Kartu grafis" : "Graphics")}: ${esc(hw.gpu?.model)}<br />
      ${esc(lang === "id" ? "Layar" : "Screen")}: ${esc(hw.display?.width)}×${esc(hw.display?.height)}, ${screen}<br />
      ${esc(lang === "id" ? "Panel" : "Panel")}: ${esc(hw.display?.edid || "-")}<br />
      ${esc(lang === "id" ? "mpv" : "mpv")}: ${esc(hw.mpv?.version)}
    </div>
    ${hw.confident ? "" : `<div class="note">${esc(t("error.detection"))}</div>`}`;
}

function stepWelcome(): string {
  return `
    ${topbar()}${steps()}
    <h1>Framefolk</h1>
    <p class="lead">${esc(t("wizard.welcome"))}</p>
    <div class="summary">${esc(t("app.tagline"))}</div>
    <div class="actions">
      <button id="start" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("wizard.start"))}</button>
    </div>
    ${messageBlock()}`;
}

function stepQuestions(): string {
  return `
    ${topbar()}${steps()}
    <h1>${esc(lang === "id" ? "Beberapa pertanyaan" : "A few questions")}</h1>
    <p class="lead">${esc(lang === "id" ? "Jawabanmu lebih penting dari hasil deteksi." : "Your answers matter more than the detection.")}</p>
    ${detectionSummary()}

    <label class="field" for="screen">${esc(t("wizard.screen.title"))}</label>
    <select id="screen">
      <option value="sdr" ${answers.screen === "sdr" ? "selected" : ""}>${esc(t("wizard.screen.sdr"))}</option>
      <option value="hdr" ${answers.screen === "hdr" ? "selected" : ""}>${esc(t("wizard.screen.hdr"))}</option>
    </select>

    <label class="field" for="audio">${esc(t("wizard.audio.title"))}</label>
    <select id="audio">
      <option value="headphones" ${answers.audio_device === "headphones" ? "selected" : ""}>${esc(t("wizard.audio.headphones"))}</option>
      <option value="speakers" ${answers.audio_device === "speakers" ? "selected" : ""}>${esc(t("wizard.audio.speakers"))}</option>
    </select>

    <label class="field" for="langs">${esc(t("wizard.language.title"))}</label>
    <input id="langs" type="text" value="${esc(answers.subtitle_language)}" style="width:100%;padding:10px 12px;border-radius:10px;border:1px solid #d7deea" />

    <label class="field" for="priority">${esc(t("wizard.priority.title"))}</label>
    <select id="priority">
      <option value="quality" ${answers.priority === "quality" ? "selected" : ""}>${esc(t("wizard.priority.quality"))}</option>
      <option value="battery" ${answers.priority === "battery" ? "selected" : ""}>${esc(t("wizard.priority.battery"))}</option>
    </select>

    <label class="field" for="subfile">${esc(t("wizard.subtitle.title"))}</label>
    <input id="subfile" type="text" value="${esc(answers.subtitle_file ?? "")}" placeholder="C:/path/subtitle.ass" style="width:100%;padding:10px 12px;border-radius:10px;border:1px solid #d7deea" />

    <label style="display:flex;gap:8px;align-items:center;margin-top:16px">
      <input id="default" type="checkbox" ${answers.make_default ? "checked" : ""} />
      <span>${esc(t("wizard.default.title"))}</span>
    </label>

    <div class="actions">
      <button id="back" class="secondary">${esc(t("wizard.back"))}</button>
      <button id="next" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("wizard.next"))}</button>
    </div>
    ${messageBlock()}`;
}

function stepPreview(): string {
  const profiles = (config?.profiles ?? []).map((p: any) => `<li>${esc(p.id)} — ${esc(Object.keys(p.options ?? {}).length)} ${esc(lang === "id" ? "opsi" : "options")}</li>`).join("");
  return `
    ${topbar()}${steps()}
    <h1>${esc(t("preview.title"))}</h1>
    <div class="summary"><ul>${profiles}</ul></div>
    <details>
      <summary>${esc(t("preview.details"))}</summary>
      <pre>${esc(config?.mpv_conf ?? "")}</pre>
      <pre>${esc(config?.input_conf ?? "")}</pre>
    </details>
    <div class="actions">
      <button id="back" class="secondary">${esc(t("wizard.back"))}</button>
      <button id="apply" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("apply.button"))}</button>
    </div>
    ${messageBlock()}`;
}

function stepDone(): string {
  return `
    ${topbar()}${steps()}
    <h1>${esc(t("apply.success"))}</h1>
    <p class="lead">${esc(lang === "id" ? "Pengaturan sudah disimpan dengan backup." : "Settings were saved with a backup.")}</p>
    <div class="actions">
      <button id="restore" class="secondary">${esc(t("restore.button"))}</button>
    </div>
    ${messageBlock()}`;
}

function render(): void {
  const views = [stepWelcome, stepQuestions, stepPreview, stepDone];
  app.innerHTML = `<div class="card">${views[step]()}</div>`;

  app.querySelectorAll<HTMLButtonElement>("[data-lang]").forEach((b) => {
    b.onclick = () => {
      lang = b.dataset.lang as Lang;
      render();
    };
  });

  const start = document.getElementById("start");
  if (start) start.onclick = async () => {
    busy = true; render();
    try { hw = await invoke("detect_hardware"); step = 1; }
    catch (e) { message = String(e); messageError = true; }
    busy = false; render();
  };

  const back = document.getElementById("back");
  if (back) back.onclick = () => { step -= 1; message = ""; render(); };

  const next = document.getElementById("next");
  if (next) next.onclick = async () => {
    answers.screen = (document.getElementById("screen") as HTMLSelectElement).value;
    answers.audio_device = (document.getElementById("audio") as HTMLSelectElement).value;
    answers.subtitle_language = (document.getElementById("langs") as HTMLInputElement).value;
    answers.priority = (document.getElementById("priority") as HTMLSelectElement).value;
    const sub = (document.getElementById("subfile") as HTMLInputElement).value.trim();
    answers.subtitle_file = sub || null;
    answers.make_default = (document.getElementById("default") as HTMLInputElement).checked;
    busy = true; render();
    try { config = await invoke("preview_config", { answers }); step = 2; }
    catch (e) { message = String(e); messageError = true; }
    busy = false; render();
  };

  const apply = document.getElementById("apply");
  if (apply) apply.onclick = async () => {
    busy = true; render();
    try {
      const report: any = await invoke("apply_config", { config });
      message = (report.messages ?? []).join("\n");
      messageError = !report.ok;
      step = 3;
    } catch (e) { message = String(e); messageError = true; }
    busy = false; render();
  };

  const restore = document.getElementById("restore");
  if (restore) restore.onclick = async () => {
    try {
      const lines: string[] = await invoke("rollback");
      message = lines.join("\n") || (lang === "id" ? "Tidak ada backup." : "No backup found.");
      messageError = false;
    } catch (e) { message = String(e); messageError = true; }
    render();
  };
}

render();
